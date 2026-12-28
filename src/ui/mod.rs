mod art;
mod deck;
mod motion;
mod pages;
mod shell;
mod style;
use crate::tray::Tray;
use eframe::egui::*;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};
use style::*;
use twinkey::{
    config::{self, Mode, Settings},
    engine::{Engine, Rules},
    runtime::{Runtime, Status},
};

const PAGES: [&str; 5] = ["Обзор", "Ввод", "Словарь", "Программы", "Система"];
pub struct App {
    rt: Runtime,
    tray: Tray,
    dir: PathBuf,
    rules: Arc<Rules>,
    preview: Engine,
    mark: TextureHandle,
    surface: TextureHandle,
    transition: motion::View,
    keyboard: deck::Keyboard,
    pub(crate) page: usize,
    last_saved: u64,
    exiting: bool,
    hide_after_start: bool,
    notice: String,
    save_error: String,
    sample: String,
    copied: Option<Instant>,
    word: String,
    replacement: String,
    editing: Option<String>,
    filter: String,
    program: String,
    mode: Mode,
    update_result: Option<Receiver<Result<Arc<Rules>, String>>>,
    retry_at: Instant,
    update_message: String,
    release: Option<Receiver<Result<Option<String>, String>>>,
    release_status: String,
    next_check: Option<Instant>,
}

impl App {
    pub fn new(
        ctx: Context,
        rt: Runtime,
        rules: Arc<Rules>,
        dir: PathBuf,
        tray: Tray,
        background: bool,
    ) -> Self {
        fonts(&ctx);
        let mark = ctx.load_texture(
            "TwinKey",
            ColorImage::from_rgba_unmultiplied([128, 128], crate::ICON),
            TextureOptions::LINEAR,
        );
        tray.sync(&rt.settings().0);
        Self {
            rt,
            dir,
            tray,
            preview: Engine::new(rules.clone()),
            rules,
            mark,
            surface: shell::backdrop(&ctx),
            transition: Default::default(),
            keyboard: deck::Keyboard::demo(),
            page: 0,
            last_saved: 0,
            exiting: false,
            hide_after_start: background,
            notice: String::new(),
            save_error: String::new(),
            sample: "Ghbdtn".into(),
            copied: None,
            word: String::new(),
            replacement: String::new(),
            editing: None,
            filter: String::new(),
            program: String::new(),
            mode: Mode::Manual,
            update_result: None,
            retry_at: Instant::now(),
            update_message: String::new(),
            release: None,
            release_status: String::new(),
            next_check: Some(Instant::now() + Duration::from_secs(15)),
        }
    }
    fn flush(&mut self) {
        if self.last_saved != self.rt.status().revision {
            let (settings, revision) = self.rt.settings();
            self.tray.sync(&settings);
            match config::save(&self.dir, &settings) {
                Ok(()) => {
                    self.last_saved = revision;
                    self.save_error.clear();
                }
                Err(e) => self.save_error = format!("Не удалось сохранить настройки. {e}"),
            }
        }
    }

    fn fetch(&mut self, ctx: &Context) {
        if self.update_result.is_some() {
            return;
        }
        self.retry_at = Instant::now() + Duration::from_secs(3600);
        let (tx, rx) = mpsc::channel();
        self.update_result = Some(rx);
        self.update_message = "Загружаем словари…".into();
        let dir = self.dir.clone();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Rules::refresh(&dir).map_err(|e| e.to_string()));
            wake.request_repaint();
        });
    }

    fn releases(&mut self, ctx: &Context, enabled: bool) {
        if let Some(rx) = &self.release {
            self.release_status = match rx.try_recv() {
                Ok(Ok(Some(tag))) => {
                    self.next_check = None;
                    format!("Установлена {tag}. Перезапустите TwinKey.")
                }
                Ok(Ok(None)) => "Новых стабильных версий нет".into(),
                Ok(Err(err)) => format!("Не удалось обновить TwinKey. {err}"),
                Err(mpsc::TryRecvError::Disconnected) => "Проверка прервалась".into(),
                Err(mpsc::TryRecvError::Empty) => return,
            };
            self.release = None;
        }
        if !enabled || cfg!(debug_assertions) || env!("CARGO_CRATE_NAME") != "TwinKey" {
            return;
        }
        if let Some(next) = self.next_check {
            if Instant::now() >= next {
                self.next_check = Some(Instant::now() + Duration::from_secs(86400));
                let (tx, rx) = mpsc::channel();
                self.release = Some(rx);
                self.release_status = "Проверяем версию на GitHub…".into();
                let rt = self.rt.clone();
                let wake = ctx.clone();
                std::thread::spawn(move || {
                    let result = twinkey::updater::check(|| rt.settings().0.app_updates);
                    let _ = tx.send(result.map_err(|e| e.to_string()));
                    wake.request_repaint();
                });
            }
            ctx.request_repaint_after(
                self.next_check
                    .unwrap()
                    .saturating_duration_since(Instant::now()),
            );
        }
    }

    fn maintenance(&mut self, ctx: &Context, settings: &Settings) {
        self.releases(ctx, settings.app_updates);
        if let Some(rx) = &self.update_result {
            match rx.try_recv() {
                Ok(Ok(new)) => {
                    self.rt.rules(new.clone());
                    self.preview = Engine::new(new.clone());
                    self.rules = new;
                    self.update_message = "Словари обновлены".into();
                    self.update_result = None;
                }
                Ok(Err(err)) => {
                    self.update_message = format!("Оставлены прежние словари. {err}");
                    self.update_result = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.update_message = "Загрузка прервалась. Остались прежние словари.".into();
                    self.update_result = None;
                }
                _ => {}
            }
        } else if settings.updates && self.rules.due() && Instant::now() >= self.retry_at {
            self.fetch(ctx);
        }
        if settings.updates {
            ctx.request_repaint_after(Duration::from_secs(3600));
        }
    }

    fn commands(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        while let Ok(command) = self.tray.commands.try_recv() {
            match command.as_str() {
                "open" | "words" => {
                    self.hide_after_start = false;
                    self.page = if command == "words" { 2 } else { 0 };
                    crate::tray::show(ctx);
                }
                "power" => self.rt.update(|s| s.enabled = !s.enabled),
                "auto" => self.rt.update(|s| s.automatic = !s.automatic),
                "quit" => self.exiting = true,
                _ => {}
            }
        }
        if self.hide_after_start {
            if ctx.cumulative_frame_nr() > 0 {
                self.hide_after_start = false;
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            } else {
                ctx.request_repaint();
            }
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.commands(ctx);
        let (old, _) = self.rt.settings();
        let mut cfg = old.clone();
        let status = self.rt.status();
        self.maintenance(ctx, &cfg);
        motion::preference(ctx, cfg.reduce_motion);
        CentralPanel::default()
            .frame(Frame::new().fill(PAPER))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let p = ui.painter();
                p.image(
                    self.surface.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                p.rect_stroke(
                    rect,
                    0,
                    Stroke::new(1., Color32::from_white_alpha(27)),
                    StrokeKind::Inside,
                );
                self.bar(ui, rect, &mut cfg, &status);
                self.dock(ui, rect, &status);
                let mut viewport = rect.shrink2(vec2(20., 0.));
                viewport.min.x += 210.;
                viewport.min.y += 72.;
                viewport.max.y -= 22.;
                let (dx, alpha) = self.transition.transition(ctx, self.page);
                if self.page == 0 {
                    viewport = viewport.shrink2(vec2(
                        ((viewport.width() - 1000.) / 2.).max(0.),
                        ((viewport.height() - 560.) / 2.).max(0.),
                    ));
                } else {
                    viewport =
                        viewport.shrink2(vec2(((viewport.width() - 780.) / 2.).max(20.), 0.));
                    viewport.min.y += 18.;
                }
                let mut body = ui.new_child(
                    UiBuilder::new()
                        .id_salt(self.page)
                        .max_rect(viewport.translate(vec2(dx, 0.))),
                );
                body.set_clip_rect(rect.intersect(viewport.expand2(vec2(12., 2.))));
                body.set_opacity(alpha);
                let warning = if !self.save_error.is_empty() {
                    Some(&self.save_error)
                } else if cfg.enabled && !status.message.is_empty() {
                    Some(&status.message)
                } else {
                    None
                };
                if let Some(msg) = warning {
                    body.colored_label(WARN, msg);
                    #[cfg(target_os = "macos")]
                    if button(&mut body, "Запросить доступ", false) {
                        twinkey::platform::request_access();
                    }
                }
                if self.page == 0 {
                    self.home(&mut body, &mut cfg, &status);
                } else {
                    ScrollArea::vertical()
                        .id_salt(self.page)
                        .auto_shrink([false, false])
                        .show(&mut body, |ui| {
                            ui.set_width(ui.available_width());
                            match self.page {
                                1 => self.typing(ui, &mut cfg),
                                2 => self.words(ui, &mut cfg),
                                3 => self.programs(ui, &mut cfg),
                                _ => self.settings(ui, &mut cfg),
                            }
                            if !self.notice.is_empty() {
                                ui.colored_label(WARN, &self.notice);
                            }
                        });
                }
                shell::window_edges(ui, rect);
            });
        if cfg.startup != old.startup
            && let Err(e) = config::startup(cfg.startup)
        {
            cfg.startup = old.startup;
            self.notice = format!("Не удалось изменить автозапуск. {e}");
        }
        if cfg != old {
            self.rt.update(|current| {
                // An edit can finish on the worker while this frame is drawn.
                for key in current.words.difference(&old.words) {
                    cfg.replacements.remove(key);
                    cfg.words.insert(key.clone());
                }
                for (key, value) in &current.replacements {
                    if !old.replacements.contains_key(key) && !cfg.words.contains(key) {
                        cfg.replacements
                            .entry(key.clone())
                            .or_insert_with(|| value.clone());
                    }
                }
                if old.automatic == cfg.automatic {
                    cfg.automatic = current.automatic;
                }
                *current = cfg;
            });
        }
        self.flush();
        if self.exiting {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
