use crate::config::{Settings, Sound};
use crate::engine::{Engine, Rules};
use crate::platform::{Action, Change, Layout, Snapshot, Trigger};
use std::collections::{HashSet, hash_map::RandomState};
use std::hash::BuildHasher;
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default, Clone, Copy)]
pub struct Counters {
    pub layout: usize,
    pub spelling: usize,
    pub manual: usize,
}

#[derive(Clone, Default)]
pub struct Status {
    #[cfg(target_os = "macos")]
    pub editor_status: &'static str,
    pub ready: bool,
    pub message: String,
    pub counts: Counters,
    pub revision: u64,
}

struct Session {
    config: Settings,
    engine: Engine,
    status: Status,
    russian: Option<Layout>,
    pending: HashSet<u64>,
    salt: RandomState,
}

impl Session {
    fn record_conversion(&mut self, rule: &(String, String)) {
        let (key, value) = rule;
        if !self.config.learning
            || self.config.words.contains(key)
            || self.config.replacements.contains_key(key)
        {
            return;
        }
        // One-off conversions stay in memory as session-specific fingerprints.
        // Count only completed edits and keep the two directions independent.
        let id = self.salt.hash_one(rule);
        if self.pending.remove(&id) {
            self.config.replacements.insert(key.clone(), value.clone());
            self.status.revision += 1;
        } else {
            if self.pending.len() >= 4096 {
                self.pending.clear();
            }
            self.pending.insert(id);
        }
    }
}

struct Shared {
    enabled: AtomicBool,
    session: Mutex<Session>,
    wake: Box<dyn Fn() + Send + Sync>,
}

#[derive(Clone)]
pub struct Runtime(Arc<Shared>);

impl Runtime {
    pub fn new(
        config: Settings,
        rules: Arc<Rules>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Shared {
            enabled: AtomicBool::new(config.enabled),
            session: Mutex::new(Session {
                config,
                engine: Engine::new(rules),
                status: Status::default(),
                russian: None,
                pending: HashSet::new(),
                salt: RandomState::new(),
            }),
            wake: Box::new(wake),
        }))
    }
    fn lock(&self) -> MutexGuard<'_, Session> {
        self.0.session.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn wake(&self) {
        (self.0.wake)();
    }
    pub fn status(&self) -> Status {
        self.lock().status.clone()
    }
    pub fn settings(&self) -> (Settings, u64) {
        let session = self.lock();
        (session.config.clone(), session.status.revision)
    }
    pub fn update(&self, edit: impl FnOnce(&mut Settings)) {
        let mut session = self.lock();
        edit(&mut session.config);
        if session.config.learning {
            session.engine.reset();
        } else {
            session.engine.forget();
            session.pending.clear();
        }
        session.status.revision += 1;
        self.0
            .enabled
            .store(session.config.enabled, Ordering::Release);
        drop(session);
        self.wake();
    }
    pub fn rules(&self, rules: Arc<Rules>) {
        self.lock().engine = Engine::new(rules);
    }
    pub fn enabled(&self) -> bool {
        self.0.enabled.load(Ordering::Acquire)
    }
    pub fn allowed(&self, app: &str, trigger: Trigger) -> bool {
        self.enabled() && self.lock().config.allows(app, trigger)
    }
    pub fn plain_paste(&self, app: &str) -> bool {
        let session = self.lock();
        session.config.enabled
            && session.config.plain_paste
            && session.config.mode(app) != crate::config::Mode::Off
    }
    pub fn russian_layout(&self, layout: Layout) {
        self.lock().russian = match layout {
            Layout::Ru | Layout::RuMac => Some(layout),
            _ => None,
        };
    }
    pub fn plan(&self, snapshot: Snapshot<'_>) -> Action {
        let mut session = self.lock();
        if !session.config.allows(snapshot.app, snapshot.trigger) {
            return Action::default();
        }
        if snapshot.trigger == Trigger::Toggle {
            session.config.automatic = !session.config.automatic;
            session.engine.reset();
            session.status.revision += 1;
            drop(session);
            self.wake();
            return Action::default();
        }
        let Session {
            engine,
            config,
            status,
            russian,
            ..
        } = &mut *session;
        let ru = russian.unwrap_or(if config.mac_keys {
            Layout::RuMac
        } else {
            Layout::Ru
        });
        let (action, learned) = engine.plan(snapshot, config, ru);
        if let Some(word) = learned
            && config.words.insert(word.clone())
        {
            config.replacements.remove(&word);
            status.revision += 1;
            drop(session);
            self.wake();
        }
        action
    }

    pub(crate) fn can_reject(&self, s: Snapshot<'_>) -> bool {
        let session = self.lock();
        session.config.allows(s.app, Trigger::Reject) && session.engine.can_reject(s)
    }

    pub fn applied(&self, action: &Action) {
        let mut session = self.lock();
        if !session.config.enabled {
            return;
        }
        session.engine.applied(action);
        if let Some(rule) = &action.manual_rule {
            session.record_conversion(rule);
        }
        let sound = match action.change {
            Change::None => Sound::Silent,
            Change::Reject => {
                let key = action.insert.trim_end().to_lowercase();
                if !key.is_empty() {
                    session.config.replacements.remove(&key);
                    session.config.words.insert(key);
                    session.status.revision += 1;
                }
                session.status.counts.manual += 1;
                Sound::Silent
            }
            Change::Typo => {
                session.status.counts.spelling += 1;
                session.config.typo_sound
            }
            other => {
                if other == Change::Manual || other == Change::Undo {
                    session.status.counts.manual += 1;
                } else {
                    session.status.counts.layout += 1;
                }
                session.config.switch_sound
            }
        };
        drop(session);
        crate::sound::play(sound);
        self.wake();
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn editor_status(&self, stage: &'static str) {
        let mut session = self.lock();
        if session.status.editor_status != stage {
            session.status.editor_status = stage;
            drop(session);
            self.wake();
        }
    }

    pub fn ready(&self) {
        let mut session = self.lock();
        session.status.ready = true;
        session.status.message.clear();
        drop(session);
        self.wake();
    }
    pub fn problem(&self, msg: &str) {
        let mut session = self.lock();
        session.status.ready = false;
        session.status.message = msg.to_owned();
        drop(session);
        self.wake();
    }
}
