use crate::tray::Tray;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use twinkey::{
    config::{self, Settings},
    engine::Rules,
    platform,
    runtime::{Runtime, Status},
};

pub enum Event {
    Command(String),
    Changed,
    Tick,
    Dictionary(Result<Arc<Rules>, String>),
    Release(String, bool),
}
pub struct Service {
    pub dir: PathBuf,
    pub rt: Runtime,
    pub rules: Arc<Rules>,
    pub status: Status,
    pub dict_msg: String,
    pub release_msg: String,
    pub save_error: String,
    pub loading: bool,
    pub checking: bool,
    pub preview: bool,
    sender: async_channel::Sender<Event>,
    saved: u64,
    tray: Option<Tray>,
    next_rules: Instant,
    pub next_release: Option<Instant>,
}

impl Service {
    pub fn new(
        dir: PathBuf,
        cfg: Settings,
        preview: bool,
    ) -> (Self, async_channel::Receiver<Event>) {
        let rules = Rules::load(&dir);
        let (sender, rx) = async_channel::unbounded();
        let wake = sender.clone();
        let rt = Runtime::new(cfg.clone(), rules.clone(), move || {
            let _ = wake.try_send(Event::Changed);
        });
        let mut tray = None;
        if preview {
            rt.ready();
        } else {
            match Tray::new(sender.clone()) {
                Ok(t) => {
                    t.sync(&cfg);
                    tray = Some(t);
                }
                Err(e) => {
                    rfd::MessageDialog::new()
                        .set_title("TwinKey")
                        .set_description(format!("Ошибка значка в трее. {e}"))
                        .show();
                }
            }
            if let Err(e) = platform::start(rt.clone()) {
                rt.problem(&e);
            }
            let timer = sender.clone();
            let flag = dir.join("reopen");
            std::thread::spawn(move || {
                let mut due = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(450));
                    if flag.exists() && std::fs::remove_file(&flag).is_ok() {
                        let _ = timer.try_send(Event::Command("open".into()));
                    }
                    if Instant::now() >= due {
                        if timer.try_send(Event::Tick).is_err() {
                            break;
                        }
                        due = Instant::now() + Duration::from_secs(15);
                    }
                }
            });
        }
        let status = rt.status();
        (
            Self {
                dir,
                rt,
                status,
                rules,
                tray,
                sender,
                preview,
                saved: 0,
                dict_msg: String::new(),
                release_msg: String::new(),
                save_error: String::new(),
                loading: false,
                checking: false,
                next_rules: Instant::now(),
                next_release: Some(Instant::now() + Duration::from_secs(12)),
            },
            rx,
        )
    }
    pub fn can_hide(&self) -> bool {
        self.tray.is_some()
    }
    pub fn sync(&mut self, cfg: &mut Settings) {
        self.status = self.rt.status();
        if self.saved != self.status.revision {
            let (current, rev) = self.rt.settings();
            *cfg = current;
            if let Some(t) = &self.tray {
                t.sync(cfg);
            }
            match config::save(&self.dir, cfg) {
                Ok(()) => {
                    self.saved = rev;
                    self.save_error.clear();
                }
                Err(e) => self.save_error = format!("Настройки не сохранены. {e}"),
            }
        }
    }
    pub fn commit(&mut self, old: &Settings, cfg: &mut Settings) -> Result<(), String> {
        if old.startup != cfg.startup
            && !self.preview
            && let Err(e) = config::startup(cfg.startup)
        {
            cfg.startup = old.startup;
            return Err(format!("Не удалось изменить автозапуск. {e}"));
        }
        self.rt.update(|live| {
            if old.automatic == cfg.automatic {
                cfg.automatic = live.automatic;
            }
            for k in live.words.difference(&old.words) {
                cfg.replacements.remove(k);
                cfg.words.insert(k.clone());
            }
            for (k, v) in &live.replacements {
                if !old.replacements.contains_key(k) && !cfg.words.contains(k) {
                    cfg.replacements
                        .entry(k.clone())
                        .or_insert_with(|| v.clone());
                }
            }
            *live = cfg.clone();
        });
        self.sync(cfg);
        Ok(())
    }
    pub fn refresh(&mut self) {
        if self.loading || self.preview {
            return;
        }
        self.next_rules = Instant::now() + Duration::from_secs(3600);
        self.loading = true;
        self.dict_msg = "Загружаем словари…".into();
        let send = self.sender.clone();
        let dir = self.dir.clone();
        std::thread::spawn(move || {
            let _ = send.try_send(Event::Dictionary(
                Rules::refresh(&dir).map_err(|e| e.to_string()),
            ));
        });
    }
    pub fn check(&mut self) {
        if self.checking || self.preview || self.next_release.is_none() {
            return;
        }
        self.checking = true;
        self.next_release = Some(Instant::now() + Duration::from_secs(86400));
        self.release_msg = "Проверяем версию…".into();
        let rt = self.rt.clone();
        let send = self.sender.clone();
        std::thread::spawn(move || {
            let update = twinkey::updater::check(|| rt.settings().0.app_updates);
            let installed = matches!(&update, Ok(Some(_)));
            let result = match update {
                Ok(Some(tag)) => format!("Установлена {tag}. Перезапустите TwinKey."),
                Ok(None) => "Новых версий нет".into(),
                Err(e) => format!("Ошибка обновления. {e}"),
            };
            let _ = send.try_send(Event::Release(result, installed));
        });
    }
    pub fn tick(&mut self, cfg: &Settings) {
        if cfg.updates && self.rules.due() && Instant::now() >= self.next_rules {
            self.refresh();
        }
        if cfg.app_updates && self.next_release.is_some_and(|t| Instant::now() >= t) {
            self.check();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saving_preferences_preserves_concurrent_learning_and_shortcuts() {
        let dir = tempfile::tempdir().unwrap();
        let mut original = Settings::default();
        original.words.insert("старое".into());
        original
            .replacements
            .insert("отмена".into(), "старая замена".into());
        let (mut svc, _rx) = Service::new(dir.path().into(), original.clone(), true);
        let mut edited = original.clone();
        edited.words.clear();
        edited.typos = !original.typos;
        svc.rt.update(|live| {
            live.automatic = !original.automatic;
            live.replacements.remove("отмена");
            live.words.insert("отмена".into());
            live.replacements
                .insert("шаблон".into(), "новая замена".into());
        });
        svc.commit(&original, &mut edited).unwrap();
        let saved = config::read_settings(dir.path()).unwrap();
        assert_eq!(saved, svc.rt.settings().0);
        assert_eq!(saved, edited);
        assert_ne!(saved.automatic, original.automatic);
        assert_ne!(saved.typos, original.typos);
        assert!(!saved.words.contains("старое"));
        assert!(saved.words.contains("отмена"));
        assert!(!saved.replacements.contains_key("отмена"));
        assert!(saved.replacements.contains_key("шаблон"));
    }
}
