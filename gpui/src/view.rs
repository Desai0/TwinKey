use crate::{
    icons::icon,
    motion::Spring,
    service::{Event as Signal, Service},
};
use gpui::{prelude::*, *};
use gpui_component::input::{Input, InputEvent, InputState};
use std::time::Instant;
use twinkey::{
    config::{self, Mode, Settings, Sound},
    engine::{Engine, manual},
    platform::Layout,
};

#[derive(Clone, Copy)]
struct Palette {
    base: u32,
    panel: u32,
    lift: u32,
    text: u32,
    soft: u32,
    low: u32,
    accent: u32,
    line: u32,
    active: u32,
    rail: u32,
    surface: u32,
    tint: u32,
    hover: u32,
    danger: u32,
    pressed: u32,
    hero_start: u32,
    hero_end: u32,
    copy: u32,
}
const LIGHT: Palette = Palette {
    base: 0xffffff,
    panel: 0xffffff,
    lift: 0xf0f3fa,
    text: 0x101833,
    soft: 0x404963,
    low: 0x657088,
    accent: 0x2854f5,
    line: 0xe6e9f1,
    active: 0x2854f5,
    rail: 0xd0d0d6,
    surface: 0xeff3fe,
    tint: 0xeff3ff,
    hover: 0xe5eaff,
    danger: 0xffdcd9,
    pressed: 0xcfe4ff,
    hero_start: 0xf3f6ff,
    hero_end: 0xdce6ff,
    copy: 0xffffff99,
};
const DARK: Palette = Palette {
    base: 0x101217,
    panel: 0x222631,
    lift: 0x282e3a,
    text: 0xf3f5fd,
    soft: 0xc0c9df,
    low: 0x99a5bc,
    accent: 0x86a8ff,
    line: 0x292e3a,
    active: 0x476dff,
    rail: 0x434a5c,
    surface: 0x1b202c,
    tint: 0x192644,
    hover: 0x353e54,
    danger: 0x6a2a3a,
    pressed: 0x385290,
    hero_start: 0x1b2030,
    hero_end: 0x192d61,
    copy: 0xffffff15,
};
impl Palette {
    fn at(t: f32) -> Self {
        if t <= 0. {
            return LIGHT;
        }
        if t >= 1. {
            return DARK;
        }
        // Keep the foreground readable as the background crosses middle grey.
        let ink = if t < 0.53 { LIGHT } else { DARK };
        let t = if t < 0.53 {
            t * 0.78
        } else {
            1. - (1. - t) * 0.82
        };
        let alpha = |v: u32| (v & 255) as f32;
        let copy = 0xffffff00
            | (alpha(LIGHT.copy) + t * (alpha(DARK.copy) - alpha(LIGHT.copy))).round() as u32;
        Self {
            base: blend(LIGHT.base, DARK.base, t),
            panel: blend(LIGHT.panel, DARK.panel, t),
            lift: blend(LIGHT.lift, DARK.lift, t),
            text: ink.text,
            soft: ink.soft,
            low: ink.low,
            accent: ink.accent,
            line: blend(LIGHT.line, DARK.line, t),
            active: blend(LIGHT.active, DARK.active, t),
            rail: blend(LIGHT.rail, DARK.rail, t),
            surface: blend(LIGHT.surface, DARK.surface, t),
            tint: blend(LIGHT.tint, DARK.tint, t),
            hover: blend(LIGHT.hover, DARK.hover, t),
            danger: blend(LIGHT.danger, DARK.danger, t),
            pressed: blend(LIGHT.pressed, DARK.pressed, t),
            hero_start: blend(LIGHT.hero_start, DARK.hero_start, t),
            hero_end: blend(LIGHT.hero_end, DARK.hero_end, t),
            copy,
        }
    }
}
const TABS: [&str; 5] = ["Главная", "Ввод", "Словарь", "Программы", "Система"];

fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn center() -> Div {
    row().justify_center()
}
fn fill() -> Div {
    div().flex_1()
}
fn panel(p: Palette) -> Div {
    col()
        .w_full()
        .p(px(22.))
        .gap_3()
        .bg(rgb(p.panel))
        .rounded(px(13.))
        .border_1()
        .border_color(rgb(p.line))
}
fn label(s: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(color))
        .child(s.into())
}
fn strong(s: impl Into<SharedString>, size: f32, color: u32) -> Div {
    label(s, size, color).font_weight(FontWeight::SEMIBOLD)
}
fn gradient(a: u32, b: u32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgb(a), 0.),
        linear_color_stop(rgb(b), 1.),
    )
}
fn ease(at: Option<Instant>, duration: f32, reduced: bool) -> f32 {
    if reduced {
        return 1.;
    }
    at.map_or(1., |at| {
        1. - (1. - (at.elapsed().as_secs_f32() / duration).min(1.)).powi(3)
    })
}
fn blend(a: u32, b: u32, t: f32) -> u32 {
    let c = |shift: u32| {
        let start = ((a >> shift) & 255) as f32;
        let end = ((b >> shift) & 255) as f32;
        ((start + (end - start) * t).round() as u32) << shift
    };
    c(16) | c(8) | c(0)
}
#[derive(Clone, Copy)]
struct Flag {
    read: fn(&Settings) -> bool,
    flip: fn(&mut Settings),
}
macro_rules! flag {
    ($field:ident) => {
        Flag {
            read: |s| s.$field,
            flip: |s| s.$field = !s.$field,
        }
    };
}

#[derive(Clone)]
enum Action {
    Clear,
    Tab(usize),
    Key(char),
    Toggle(Flag, &'static str),
    Apply,
    Copy,
    Deck,
    Sample(&'static str),
    NewRule,
    Delete(String),
    Edit(String),
    NextMode(Option<String>),
    AddApp,
    RemoveApp(String),
    Browse,
    Audio(bool),
    Cancel,
    Refresh,
    Check,
    Quit,
    Link(&'static str),
    Licenses,
    #[cfg(target_os = "macos")]
    Access,
}
// Pre-filter once for the monitor density. The atlas samples the image
// directly during animations rather than decoding a PNG on each frame.
fn key_art(scale: f32) -> std::sync::Arc<RenderImage> {
    use ::image::{Frame, imageops::FilterType};
    let mut keys = ::image::load_from_memory(include_bytes!("../../assets/keys.png"))
        .expect("Embedded TwinKey artwork")
        .resize_exact(
            (414. * scale).round() as u32,
            (276. * scale).round() as u32,
            FilterType::CatmullRom,
        )
        .into_rgba8();
    for pixel in keys.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    std::sync::Arc::new(RenderImage::new(vec![Frame::new(keys)]))
}
pub struct View {
    art: std::sync::Arc<RenderImage>,
    cfg: Settings,
    engine: Engine,
    service: Service,
    rule: Option<String>,
    licenses: bool,
    inputs: Vec<Entity<InputState>>,
    page: usize,
    selection: Spring,
    trailing: Spring,
    direction: f32,
    colors: Palette,
    lift: Spring,
    glint: Instant,
    transition: Instant,
    ru: bool,
    shift: bool,
    flip: Option<Instant>,
    mode: Mode,
    notice: String,
    sample: &'static str,
    pressed: Option<(char, Instant)>,
    toggled: std::collections::HashMap<&'static str, Spring>,
    deck: bool,
    expansion: Spring,
    opened: Option<Instant>,
    replaced: Option<Instant>,
    copied: Option<Instant>,
}
impl View {
    fn palette(&self) -> Palette {
        self.colors
    }
    pub fn new(
        service: Service,
        rx: async_channel::Receiver<Signal>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let cfg = service.rt.settings().0;
        let engine = Engine::new(service.rules.clone());
        cx.spawn_in(w, async move |view, cx| {
            while let Ok(event) = rx.recv().await {
                if view
                    .update_in(cx, |v, w, cx| v.receive(event, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let inputs: Vec<_> = [
            "Ghbdtn",
            "Слово или фраза",
            "Замена",
            "Поиск",
            if cfg!(windows) {
                "Имя .exe или полный путь"
            } else {
                "Идентификатор приложения"
            },
        ]
        .into_iter()
        .map(|h| cx.new(|cx| InputState::new(w, cx).placeholder(h)))
        .collect();
        for (i, input) in inputs.iter().enumerate() {
            cx.subscribe_in(input, w, move |this, _, ev: &InputEvent, w, cx| {
                match ev {
                    InputEvent::Change => {
                        if i == 0 {
                            this.copied = None;
                            let input = this.inputs[0].read(cx);
                            let value = input.value();
                            let cursor = input.cursor().min(value.len());
                            if !value.is_empty() && !this.sample.is_empty() {
                                this.sample = "";
                                this.inputs[0].update(cx, |field, cx| {
                                    field.set_placeholder("Начните печатать", w, cx)
                                });
                            }
                            let last = value.get(..cursor).and_then(|s| s.chars().next_back());
                            if let Some(ch) = last {
                                let key = if ch == ' ' {
                                    '␣'
                                } else {
                                    ch.to_lowercase().next().unwrap_or(ch)
                                };
                                this.pressed = Some((key, Instant::now()));
                                if ch.is_ascii_alphabetic() || matches!(ch, 'А'..='я' | 'ё' | 'Ё')
                                {
                                    this.ru = !ch.is_ascii();
                                }
                            }
                        }
                        this.notice.clear();
                    }
                    InputEvent::PressEnter { .. } => match i {
                        0 => this.act(Action::Apply, w, cx),
                        1 | 2 => this.act(Action::NewRule, w, cx),
                        4 => this.act(Action::AddApp, w, cx),
                        _ => {}
                    },
                    InputEvent::Blur if i == 0 && this.page == 0 && w.is_window_active() => {
                        cx.on_next_frame(w, |view, w, cx| view.focus_preview(w, cx));
                    }
                    _ => {}
                }
                cx.notify()
            })
            .detach();
        }
        cx.on_next_frame(w, |view, w, cx| view.focus_preview(w, cx));
        cx.observe_window_activation(w, |view, w, cx| {
            if w.is_window_active() {
                view.focus_preview(w, cx);
            }
        })
        .detach();
        let art = key_art(w.scale_factor());
        Self {
            art,
            colors: if cfg.dark_theme { DARK } else { LIGHT },
            cfg,
            service,
            rule: None,
            licenses: false,
            engine,
            inputs,
            page: 0,
            selection: Spring::new(0., 0.175),
            trailing: Spring::new(0., 0.26),
            direction: 0.,
            lift: Spring::new(0., 0.26),
            glint: Instant::now(),
            transition: Instant::now(),
            ru: false,
            shift: false,
            flip: None,
            mode: Mode::Manual,
            notice: String::new(),
            sample: "Ghbdtn",
            pressed: None,
            toggled: Default::default(),
            deck: false,
            expansion: Spring::new(0., 0.19),
            opened: None,
            replaced: None,
            copied: None,
        }
    }
    fn focus_preview(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page == 0 && !self.inputs[0].read(cx).focus_handle(cx).is_focused(w) {
            self.inputs[0].update(cx, |field, cx| field.focus(w, cx));
        }
    }
    fn preview_source(&self, cx: &App) -> String {
        let typed = self.text(0, cx);
        if typed.is_empty() {
            self.sample.to_owned()
        } else {
            typed
        }
    }
    fn text(&self, i: usize, cx: &App) -> String {
        self.inputs[i].read(cx).value().to_string()
    }
    fn set(&self, i: usize, s: impl Into<SharedString>, w: &mut Window, cx: &mut Context<Self>) {
        self.inputs[i].update(cx, |v, cx| v.set_value(s, w, cx));
    }
    fn progress(&self) -> f32 {
        if self.cfg.reduce_motion {
            return 1.;
        }
        1. - (1. - (self.transition.elapsed().as_secs_f32() / 0.245).min(1.)).powi(4)
    }
    fn receive(&mut self, event: Signal, w: &mut Window, cx: &mut Context<Self>) {
        self.service.sync(&mut self.cfg);
        match event {
            Signal::Changed => {}
            Signal::Tick => {
                self.service.tick(&self.cfg);
                if self.page != 4 && self.service.save_error.is_empty() {
                    return;
                }
            }
            Signal::Command(cmd) => match cmd.as_str() {
                "open" | "words" => {
                    crate::visibility(w, cx, true);
                    self.transition = Instant::now();
                    self.glint = self.transition;
                    self.direction = 0.;
                    self.act(Action::Tab(if cmd == "words" { 2 } else { 0 }), w, cx);
                }
                "power" => self.act(Action::Toggle(flag!(enabled), "power"), w, cx),
                "auto" => self.act(Action::Toggle(flag!(automatic), "Автопереключение"), w, cx),
                "quit" => self.act(Action::Quit, w, cx),
                _ => {}
            },
            Signal::Dictionary(res) => {
                self.service.loading = false;
                match res {
                    Ok(rules) => {
                        self.service.rt.rules(rules.clone());
                        self.engine = Engine::new(rules.clone());
                        self.service.rules = rules;
                        self.service.dict_msg = "Словари обновлены".into();
                    }
                    Err(e) => self.service.dict_msg = format!("Не удалось обновить словари. {e}"),
                }
            }
            Signal::Release(msg, installed) => {
                self.service.checking = false;
                self.service.release_msg = msg;
                if installed {
                    self.service.next_release = None;
                }
            }
        }
        cx.notify();
    }
    fn act(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.service.sync(&mut self.cfg);
        let old = self.cfg.clone();
        self.notice.clear();
        self.copied = None;
        match a {
            Action::Clear => {
                self.sample = "";
                self.inputs[0].update(cx, |field, cx| {
                    field.set_placeholder("Начните печатать", w, cx);
                    field.set_value("", w, cx);
                });
            }
            Action::Tab(i) => {
                if i != self.page {
                    self.selection.aim(i as f32, self.cfg.reduce_motion);
                    self.trailing.aim(i as f32, self.cfg.reduce_motion);
                    self.direction = if i > self.page { 1. } else { -1. };
                    self.lift.aim(0., true);
                    self.page = i;
                    self.transition = Instant::now();
                    if i == 0 {
                        self.glint = self.transition;
                    } else {
                        w.blur();
                    }
                }
            }
            Action::Toggle(f, name) => {
                let start = (f.read)(&self.cfg) as u8 as f32;
                (f.flip)(&mut self.cfg);
                self.toggled
                    .entry(name)
                    .or_insert_with(|| Spring::new(start, 0.135))
                    .aim(1. - start, self.cfg.reduce_motion);
            }
            Action::Key(c) => {
                self.pressed = Some((c, Instant::now()));
                match c {
                    '⇄' => {
                        self.ru = !self.ru;
                        self.flip = Some(Instant::now());
                    }
                    '⇧' => self.shift = !self.shift,
                    '↵' => self.act(Action::Apply, w, cx),
                    _ => {
                        let mut s = self.text(0, cx);
                        if c == '⌫' {
                            s.pop();
                        } else {
                            if s.chars().count() < 320 {
                                let ch = if c == '␣' { ' ' } else { c };
                                if self.shift {
                                    s.extend(ch.to_uppercase())
                                } else {
                                    s.push(ch);
                                }
                            }
                            self.shift = false;
                        }

                        self.set(0, s, w, cx);
                    }
                }
            }
            Action::Apply => {
                let raw = self.preview_source(cx);
                let mut out = self.engine.preview(&raw, &self.cfg);
                if raw == out {
                    out = manual(
                        &raw,
                        if self.cfg.mac_keys {
                            Layout::RuMac
                        } else {
                            Layout::Ru
                        },
                        Layout::En,
                    );
                }
                self.set(0, out, w, cx);
                self.glint = Instant::now();
                self.replaced = Some(self.glint);
            }
            Action::Deck => {
                self.deck = !self.deck;
                self.expansion
                    .aim(self.deck as u8 as f32, self.cfg.reduce_motion);
                self.glint = Instant::now();
                self.opened = Some(self.glint);
            }
            Action::Copy => {
                let s = if self.cfg.automatic {
                    self.engine.preview(&self.preview_source(cx), &self.cfg)
                } else {
                    self.preview_source(cx)
                };
                if !s.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                    self.copied = Some(Instant::now());
                }
            }
            Action::Sample(s) => {
                self.sample = s;
                self.inputs[0].update(cx, |field, cx| {
                    field.set_value("", w, cx);
                    field.set_placeholder(s, w, cx);
                });
                self.glint = Instant::now();
                self.replaced = Some(self.glint);
            }
            Action::NewRule => {
                let k = self.text(1, cx).trim().to_lowercase();
                let value = self.text(2, cx).trim().to_owned();
                if k.is_empty()
                    || k.chars().count() > 128
                    || value.chars().count() > 100
                    || k.chars().chain(value.chars()).any(char::is_control)
                {
                    self.notice =
                        "Введите слово или фразу до 128 знаков и замену до 100 знаков".into();
                } else if self.rule.as_ref().is_some_and(|x| x != &k)
                    && (self.cfg.words.contains(&k) || self.cfg.replacements.contains_key(&k))
                {
                    self.notice = "Такое правило уже есть".into();
                } else {
                    if let Some(key) = self.rule.take() {
                        self.cfg.words.remove(&key);
                        self.cfg.replacements.remove(&key);
                    }
                    self.cfg.words.remove(&k);
                    self.cfg.replacements.remove(&k);
                    if value.is_empty() || value == k {
                        self.cfg.words.insert(k);
                    } else {
                        self.cfg.replacements.insert(k, value);
                    }
                    for i in 1..4 {
                        self.set(i, "", w, cx);
                    }
                }
            }
            Action::Edit(k) => {
                self.rule = Some(k.clone());
                self.set(1, k.clone(), w, cx);
                self.set(
                    2,
                    self.cfg.replacements.get(&k).cloned().unwrap_or_default(),
                    w,
                    cx,
                );
            }
            Action::Delete(k) => {
                if self.rule.as_ref() == Some(&k) {
                    self.act(Action::Cancel, w, cx);
                }
                self.cfg.words.remove(&k);
                self.cfg.replacements.remove(&k);
            }
            Action::Browse => {
                #[cfg(target_os = "macos")]
                if let Some(p) = rfd::FileDialog::new()
                    .set_directory("/Applications")
                    .add_filter("Программы", &["app"])
                    .pick_file()
                {
                    if let Some(id) = plist::Value::from_file(p.join("Contents/Info.plist"))
                        .ok()
                        .and_then(|v| {
                            Some(
                                v.as_dictionary()?
                                    .get("CFBundleIdentifier")?
                                    .as_string()?
                                    .to_string(),
                            )
                        })
                    {
                        self.set(4, id, w, cx);
                    } else {
                        self.notice = "Не удалось прочитать идентификатор приложения".into();
                    }
                }
                #[cfg(windows)]
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Программы", &["exe"])
                    .pick_file()
                {
                    self.set(4, p.to_string_lossy().to_string(), w, cx);
                }
            }
            Action::NextMode(name) => {
                let m = if let Some(name) = name {
                    let Some(m) = self.cfg.apps.get_mut(&name) else {
                        return;
                    };
                    m
                } else {
                    &mut self.mode
                };
                *m = match m {
                    Mode::Manual => Mode::Off,
                    Mode::Off => Mode::Allow,
                    Mode::Allow => Mode::Manual,
                };
            }
            Action::AddApp => {
                let k = config::normalize_app(&self.text(4, cx));
                if k.is_empty() {
                    self.notice = "Укажите программу".into();
                } else {
                    self.cfg.apps.insert(k, self.mode);
                    self.set(4, "", w, cx);
                }
            }
            Action::RemoveApp(k) => {
                self.cfg.apps.remove(&k);
            }
            Action::Audio(typo) => {
                let s = if typo {
                    &mut self.cfg.typo_sound
                } else {
                    &mut self.cfg.switch_sound
                };
                *s = match *s {
                    Sound::Silent => Sound::Click,
                    Sound::Click => Sound::Bell,
                    Sound::Bell => Sound::Alert,
                    Sound::Alert => Sound::Silent,
                };
                twinkey::sound::play(*s);
            }
            Action::Cancel => {
                self.rule = None;
                for i in 1..=2 {
                    self.set(i, "", w, cx);
                }
            }
            Action::Check => self.service.check(),
            Action::Refresh => self.service.refresh(),
            Action::Quit => {
                self.service.sync(&mut self.cfg);
                cx.quit();
                return;
            }
            Action::Link(url) => cx.open_url(url),
            Action::Licenses => self.licenses = !self.licenses,
            #[cfg(target_os = "macos")]
            Action::Access => twinkey::platform::request_access(),
        }
        if self.cfg.dark_theme != old.dark_theme {
            crate::apply_theme(self.cfg.dark_theme, Some(w), cx);
        }
        self.focus_preview(w, cx);
        if self.cfg != old
            && let Err(e) = self.service.commit(&old, &mut self.cfg)
        {
            self.notice = e;
        }
        cx.notify();
    }
    fn button(
        &self,
        id: impl Into<ElementId>,
        s: impl Into<SharedString>,
        a: Action,
        hot: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette();
        let remove = matches!(&a, Action::Delete(_) | Action::RemoveApp(_));
        let menu = matches!(&a, Action::NextMode(_) | Action::Audio(_));
        center()
            .id(id)
            .h(px(34.))
            .px_3()
            .gap_2()
            .rounded(px(9.))
            .cursor_pointer()
            .bg(rgb(if hot { p.active } else { p.lift }))
            .hover(move |d| {
                d.bg(rgb(if hot {
                    0x163bd8
                } else if remove {
                    p.danger
                } else {
                    p.hover
                }))
            })
            .active(|d| d.opacity(0.7))
            .when(!remove, |d| {
                d.child(label(s, 13., if hot { 0xffffff } else { p.text }))
            })
            .when(remove, |d| d.child(icon("close", 14., p.soft)))
            .when(menu, |d| d.child(icon("chevron", 14., p.low)))
            .on_click(cx.listener(move |v, _, w, cx| v.act(a.clone(), w, cx)))
    }
    fn fraction(&self, name: &str, on: bool) -> f32 {
        let end = if on { 1. } else { 0. };
        self.toggled
            .get(name)
            .map_or(end, |s| s.position().clamp(0., 1.))
    }
    fn rail(&self, name: &str, on: bool) -> Div {
        let p = self.palette();
        let t = self.fraction(name, on);
        row()
            .flex_none()
            .w(px(40.))
            .h(px(23.))
            .px(px(2.))
            .rounded_full()
            .bg(rgb(blend(p.rail, p.active, t)))
            .child(
                div()
                    .relative()
                    .left(px(17. * t))
                    .size(px(19.))
                    .rounded_full()
                    .bg(rgb(0xffffff))
                    .shadow_sm(),
            )
    }
    fn switch(
        &self,
        name: &'static str,
        hint: &'static str,
        f: Flag,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette();
        self.control(name, f, cx)
            .child(
                col()
                    .flex_1()
                    .gap(px(2.))
                    .child(label(name, 15., p.text))
                    .child(label(hint, 13., p.low)),
            )
            .child(self.rail(name, (f.read)(&self.cfg)))
    }
    fn shortcut(
        &self,
        name: &'static str,
        keys: &'static [&'static str],
        f: Flag,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette();
        let mut group = row().gap_1();
        for &key in keys {
            group = group.child(if matches!(key, "+" | "или") {
                label(key, 12., p.low).px_1()
            } else {
                label(key, 12., p.soft)
                    .px_2()
                    .py(px(2.))
                    .rounded_md()
                    .bg(rgb(p.lift))
                    .border_1()
                    .border_b_2()
                    .border_color(rgb(p.line))
            });
        }
        self.control(name, f, cx)
            .h(px(38.))
            .child(label(name, 15., p.text))
            .child(fill())
            .child(group)
            .child(self.rail(name, (f.read)(&self.cfg)))
    }
    fn control(&self, name: &'static str, f: Flag, cx: &Context<Self>) -> Stateful<Div> {
        row()
            .id(name)
            .w_full()
            .gap_4()
            .cursor_pointer()
            .hover(|d| d.bg(rgba(0x007aff08)))
            .rounded_md()
            .on_click(cx.listener(move |v, _, w, cx| v.act(Action::Toggle(f, name), w, cx)))
    }
    fn field(&self, i: usize) -> Div {
        let p = self.palette();
        row()
            .h(px(40.))
            .min_w_0()
            .flex_1()
            .bg(rgb(p.base))
            .rounded(px(8.))
            .px_2()
            .border_1()
            .border_color(rgb(p.line))
            .child(
                Input::new(&self.inputs[i])
                    .appearance(false)
                    .text_color(rgb(p.text)),
            )
    }

    fn keyboard(&self, w: &Window, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let reduced = self.cfg.reduce_motion;
        let time = if reduced {
            1.
        } else {
            self.flip
                .map_or(1., |at| (at.elapsed().as_secs_f32() / 0.29).min(1.))
        };
        if time < 1.
            || (!reduced
                && self
                    .pressed
                    .is_some_and(|(_, at)| at.elapsed().as_secs_f32() < 0.16))
        {
            w.request_animation_frame();
        }
        let unfold = if reduced {
            1.
        } else {
            self.opened.map_or(1., |at| at.elapsed().as_secs_f32())
        };
        if unfold < 0.36 {
            w.request_animation_frame();
        }
        let mut board = panel(p).gap_2().p(px(15.)).bg(rgb(p.surface));
        for (r, (en, ru)) in [
            ("qwertyuiop[]⌫", "йцукенгшщзхъ⌫"),
            ("⇧asdfghjkl;'↵", "⇧фывапролджэ↵"),
            ("⇄zxcvbnm,./␣", "⇄ячсмитьбю.␣"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut keys = row().w_full().gap(px(6.));
            for (i, (a, b)) in en.chars().zip(ru.chars()).enumerate() {
                let phase = ((time - 0.032 * i as f32) * 1.8).clamp(0., 1.);
                let wave = 4. * phase * (1. - phase);
                let (front, back) = if self.ru == (phase >= 0.5) {
                    (b, a)
                } else {
                    (a, b)
                };
                let c = if self.ru { b } else { a };
                let active = c == '⇧' && self.shift;
                let down = 1.
                    - ease(
                        self.pressed.filter(|(key, _)| *key == c).map(|p| p.1),
                        0.16,
                        reduced,
                    );
                let wide = match c {
                    '⌫' => 84.,
                    '⇧' => 62.,
                    '↵' => 72.,
                    '⇄' => 84.,
                    '␣' => 110.,
                    _ => 0.,
                };
                let color = if c == '↵' {
                    0xffffff
                } else if active || c == '⇄' || wave > 0.15 {
                    p.accent
                } else {
                    p.text
                };
                let face = match c {
                    '⇄' => center()
                        .gap_1()
                        .child(icon("swap", 16., color))
                        .child(strong(if self.ru { "RU" } else { "EN" }, 13., color)),
                    '⇧' | '↵' | '⌫' | '␣' => center().child(icon(
                        match c {
                            '⇧' => "up",
                            '↵' => "return",
                            '⌫' => "erase",
                            _ => "space",
                        },
                        18.,
                        color,
                    )),
                    _ => center()
                        .gap_1()
                        .child(strong(front.to_uppercase().to_string(), 15., color))
                        .child(label(back.to_uppercase().to_string(), 10., p.low)),
                };
                let lag = 0.04 * r as f32 + 0.009 * (i as f32 - 6.).abs();
                let rise = (1. - ((unfold - lag) / 0.22).clamp(0., 1.)).powi(3);
                keys = keys.child(
                    center()
                        .id(("key", r * 16 + i))
                        .relative()
                        .top(px(down * 3. - wave * 3. + rise * 20.))
                        .opacity(1. - rise)
                        .when(wide > 0., |d| d.w(px(wide)))
                        .when(wide == 0., |d| d.flex_1())
                        .h(px(43.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .bg(rgb(if c == '↵' {
                            p.active
                        } else {
                            blend(p.panel, p.pressed, down)
                        }))
                        .hover(move |d| d.bg(rgb(if c == '↵' { 0x006ce0 } else { p.hover })))
                        .active(|d| d.opacity(0.7))
                        .shadow_sm()
                        .child(face)
                        .on_click(cx.listener(move |v, _, w, cx| v.act(Action::Key(c), w, cx))),
                );
            }
            board = board.child(keys);
        }
        board.child(
            row()
                .pt_2()
                .gap_2()
                .child(icon("keyboard", 16., p.low))
                .child(label("Печатайте на своей клавиатуре", 13., p.low))
                .child(fill())
                .child(self.button("collapse", "Готово", Action::Deck, false, cx)),
        )
    }

    fn home(&self, w: &Window, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let compact = w.viewport_size().height < px(675.);
        let deck = self.expansion.position();
        let height = if compact {
            242. - 36. * deck
        } else {
            300. - 72. * deck
        };
        let art_h = height - 24.;
        let reduced = self.cfg.reduce_motion;
        let elapsed = if reduced {
            2.
        } else {
            self.transition.elapsed().as_secs_f32()
        };
        let shine = if reduced {
            2.
        } else {
            self.glint.elapsed().as_secs_f32()
        };
        let arrival = ease(Some(self.transition), 0.5, reduced);
        let lift = self.lift.position();
        let art_scale = 0.9 + 0.1 * arrival + 0.035 * lift;
        let zoom = art_h * (art_scale - 1.);
        if shine < 1.14 || elapsed < 0.5 {
            w.request_animation_frame();
        }
        let raw = self.preview_source(cx);
        let out = if self.cfg.automatic {
            self.engine.preview(&raw, &self.cfg)
        } else {
            raw.clone()
        };
        let open = ease(self.opened, 0.26, self.cfg.reduce_motion);
        let swap = ease(self.replaced, 0.26, self.cfg.reduce_motion);
        let check = ease(self.copied, 0.18, self.cfg.reduce_motion);
        if swap < 1. || open < 1. || check < 1. {
            w.request_animation_frame();
        }
        let copied = self.copied.is_some();
        let size = match out.chars().count() {
            0..=8 => {
                if compact {
                    50.
                } else {
                    62. - 8. * deck
                }
            }
            9..=12 => 46.,
            13..=19 => 32.,
            _ => 22.,
        };
        let typed = !self.inputs[0].read(cx).value().is_empty();
        let edit = row()
            .w(px(380.))
            .h(px(46.))
            .gap_2()
            .child(
                Input::new(&self.inputs[0])
                    .appearance(false)
                    .px_0()
                    .text_size(px(25.))
                    .text_color(rgb(p.soft)),
            )
            .when(typed, |d| {
                d.child(
                    center()
                        .id("clear-input")
                        .size(px(28.))
                        .cursor_pointer()
                        .rounded_full()
                        .bg(rgb(p.lift))
                        .hover(|d| d.opacity(0.75))
                        .child(icon("close", 16., p.soft))
                        .on_click(cx.listener(|v, _, w, cx| v.act(Action::Clear, w, cx))),
                )
            });
        // Only roll the built-in examples. Keep real input as one shaped run,
        // including composed characters, ligatures and longer dictionary rules.
        let example_age = if reduced {
            2.
        } else {
            self.replaced
                .map_or(elapsed, |at| at.elapsed().as_secs_f32().min(elapsed))
        };
        let roll = !typed && !self.sample.is_empty() && out.chars().count() <= 7 && !out.is_empty();
        let word = if roll {
            if example_age < 0.5 {
                w.request_animation_frame();
            }
            row()
                .max_w(px(360.))
                .overflow_hidden()
                .children(out.chars().enumerate().map(|(i, ch)| {
                    let phase = ((example_age - 0.035 * i as f32) / 0.26).clamp(0., 1.);
                    let remaining = (1. - phase).powi(3);
                    label(ch.to_string(), size, p.text)
                        .font_weight(FontWeight::BOLD)
                        .line_height(px(size * 1.14))
                        .relative()
                        .top(px(size * 0.72 * remaining))
                        .opacity(1. - remaining)
                }))
        } else {
            label(if out.is_empty() { "…".into() } else { out }, size, p.text)
                .font_weight(FontWeight::BOLD)
                .line_height(px(size * 1.14))
                .max_w(px(360.))
                .truncate()
        };
        let result = row()
            .gap_4()
            .id("copy")
            .cursor_pointer()
            .child(word)
            .child(
                center()
                    .size(px(34.))
                    .rounded_full()
                    .bg(rgba(p.copy))
                    .opacity(0.5 + 0.5 * check)
                    .child(icon(
                        if copied { "check" } else { "copy" },
                        17.,
                        if copied { p.accent } else { p.soft },
                    )),
            )
            .hover(|d| d.opacity(0.8))
            .on_click(cx.listener(|v, _, w, cx| v.act(Action::Copy, w, cx)));
        let samples = ["Ghbdtn", "Z nen", "ВОт", "привте", "Ш фь"];
        let next = samples
            .iter()
            .position(|&s| s == raw)
            .map_or(0, |i| (i + 1) % samples.len());
        let actions = row()
            .gap_5()
            .child(
                row()
                    .h(px(44.))
                    .gap_2()
                    .child(icon(if typed { "return" } else { "keyboard" }, 19., p.soft))
                    .child(label(
                        if typed {
                            "Enter для замены"
                        } else {
                            "Начните печатать"
                        },
                        14.,
                        p.soft,
                    )),
            )
            .child(
                row()
                    .id("sample")
                    .cursor_pointer()
                    .gap_2()
                    .h(px(42.))
                    .hover(|d| d.opacity(0.65))
                    .child(icon("refresh", 16., p.soft))
                    .child(label("Другой пример", 14., p.soft))
                    .on_click(
                        cx.listener(move |v, _, w, cx| v.act(Action::Sample(samples[next]), w, cx)),
                    ),
            );
        let panel = row()
            .relative()
            .w_full()
            .h(px(height))
            .rounded(px(28.))
            .overflow_hidden()
            .bg(linear_gradient(
                118.,
                linear_color_stop(rgb(p.hero_start), 0.),
                linear_color_stop(rgb(p.hero_end), 1.),
            ))
            .child(
                div()
                    .absolute()
                    .right(px(24. + (276. - art_h) * 0.75))
                    .top(px(12.))
                    .w(px(art_h * 1.5))
                    .h(px(art_h))
                    .id("keys")
                    .cursor_pointer()
                    .active(|d| d.opacity(0.85))
                    .on_hover(cx.listener(|view, over: &bool, _, cx| {
                        if !view.cfg.reduce_motion {
                            view.lift.aim(*over as u8 as f32, false);
                            if *over && view.glint.elapsed().as_secs_f32() > 1.14 {
                                view.glint = Instant::now();
                            }
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .absolute()
                            .right(px(-zoom * 0.75 - 55. * (1. - arrival)))
                            .top(px(-zoom * 0.5 - lift * 5. + 22. * (1. - arrival)))
                            .w(px(art_h * 1.5 * art_scale))
                            .h(px(art_h * art_scale))
                            .opacity(arrival)
                            .child(img(self.art.clone()).size_full())
                            .when(shine < 1.14, |d| d.child(crate::motion::reflection(shine))),
                    )
                    .on_click(cx.listener(|v, _, w, cx| v.act(Action::Deck, w, cx))),
            )
            .child(
                col()
                    .pl(px(42.))
                    .gap(px(2.))
                    .child(row().h(px(48.)).child(edit))
                    .child(
                        row()
                            .h(px(if compact { 62. } else { 80. - 10. * deck }))
                            .child(result)
                            .relative()
                            .when(!roll, |d| {
                                d.top(px(18. * (1. - swap))).opacity(0.12 + 0.88 * swap)
                            }),
                    )
                    .child(actions.mt(px(if compact { 10. } else { 24. - 12. * deck }))),
            );
        let quick = |name, hint, glyph, f: Flag, delay: f32| {
            let appear = 1. - (1. - ((elapsed - delay) / 0.26).clamp(0., 1.)).powi(3);
            let on = (f.read)(&self.cfg);
            let state = self.fraction(name, on);
            self.control(name, f, cx)
                .relative()
                .top(px(18. * (1. - appear)))
                .opacity(appear)
                .h(px(if compact { 64. } else { 74. }))
                .gap_4()
                .child(
                    center()
                        .size(px(42.))
                        .bg(rgb(blend(p.lift, p.tint, state)))
                        .rounded(px(14.))
                        .child(icon(glyph, 22., blend(p.low, p.accent, state))),
                )
                .child(
                    col()
                        .flex_1()
                        .gap(px(2.))
                        .child(strong(name, 16., p.text))
                        .child(label(hint, 13., p.low)),
                )
                .child(self.rail(name, on))
        };
        let group = || col().flex_1().gap(px(2.));
        let controls = row()
            .gap(px(66.))
            .w_full()
            .child(
                group()
                    .child(quick(
                        "Автопереключение",
                        "Определять язык при наборе",
                        "swap",
                        flag!(automatic),
                        0.05,
                    ))
                    .child(quick(
                        "Регистр",
                        "Исправлять лишние заглавные",
                        "type",
                        flag!(capitals),
                        0.12,
                    )),
            )
            .child(
                group()
                    .child(quick(
                        "Опечатки",
                        "Исправлять ошибки и перестановки",
                        "spell",
                        flag!(typos),
                        0.09,
                    ))
                    .child(quick(
                        "Буква «ё»",
                        "Восстанавливать «ё» в словах",
                        "dots",
                        flag!(yo),
                        0.15,
                    )),
            );
        let tools = row()
            .w_full()
            .justify_between()
            .child(strong(
                if self.deck {
                    "Клавиатура"
                } else {
                    "Автоисправление"
                },
                22.,
                p.text,
            ))
            .child(
                row()
                    .id("deck")
                    .cursor_pointer()
                    .rounded_lg()
                    .gap_2()
                    .h(px(36.))
                    .px_2()
                    .hover(|d| d.bg(rgb(p.lift)))
                    .child(icon(
                        if self.deck { "tune" } else { "keyboard" },
                        18.,
                        p.accent,
                    ))
                    .child(label(
                        if self.deck {
                            "К настройкам"
                        } else {
                            "Клавиатура"
                        },
                        14.,
                        p.accent,
                    ))
                    .on_click(cx.listener(|v, _, w, cx| v.act(Action::Deck, w, cx))),
            );
        col()
            .w_full()
            .gap(px(if compact { 13. } else { 25. }))
            .child(panel)
            .child(
                col().w_full().gap(px(9.)).child(tools).child(
                    (if self.deck {
                        self.keyboard(w, cx)
                    } else {
                        controls
                    })
                    .relative()
                    .top(px(18. * (1. - open)))
                    .opacity(open),
                ),
            )
    }
    fn settings(&self, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let mode = |m| match m {
            Mode::Allow => "Обычный",
            Mode::Manual => "Вручную",
            Mode::Off => "Отключено",
        };
        let heading = |name: &'static str| strong(name, 19., p.text);
        let form = || {
            col()
                .flex_none()
                .w(px(332.))
                .bg(rgb(p.surface))
                .rounded(px(18.))
                .p_6()
                .gap_4()
        };
        let mut a = col().flex_none().w(px(472.)).gap_4();
        let mut b = col().min_w_0().flex_1();
        match self.page {
            1 => {
                let shortcut = |name, keys: &'static [&'static str], flag| {
                    self.shortcut(name, keys, flag, cx)
                        .h(px(59.))
                        .border_b_1()
                        .border_color(rgb(p.line))
                        .rounded_none()
                };
                a = a
                    .gap_0()
                    .child(heading("Горячие клавиши").mb_3())
                    .child(shortcut("Сменить раскладку", &["Shift"], flag!(single)))
                    .child(shortcut(
                        "Исправить слово",
                        if cfg!(windows) {
                            &["Shift × 2", "или", "Pause"]
                        } else {
                            &["Shift × 2", "или", "F15"]
                        },
                        flag!(double),
                    ))
                    .child(shortcut("Отменить и запомнить", &["Esc"], flag!(escape)))
                    .child(shortcut(
                        "Авторежим",
                        &["Левый Shift", "+", "Правый Shift"],
                        flag!(chord),
                    ))
                    .child(
                        label(
                            "Двойной Shift также меняет раскладку выделенного текста.",
                            13.,
                            p.low,
                        )
                        .max_w(px(455.))
                        .mt_4(),
                    );
                let option = |name, hint, flag| {
                    self.switch(name, hint, flag, cx)
                        .py_4()
                        .border_b_1()
                        .border_color(rgb(p.line))
                        .rounded_none()
                };
                b = b
                    .child(heading("При наборе").mb_3())
                    .child(option(
                        "До пробела",
                        "Сразу менять раскладку",
                        flag!(instant),
                    ))
                    .child(option(
                        "Обучение",
                        "Запоминать повторные правки",
                        flag!(learning),
                    ))
                    .child(option(
                        "Типографика",
                        "Длинное тире и кавычки «ёлочки»",
                        flag!(typography),
                    ));
                #[cfg(target_os = "macos")]
                {
                    b = b
                        .child(option("Вставка без оформления", "⌘V", flag!(plain_paste)))
                        .child(option("Раскладка Mac", "Русская", flag!(mac_keys)));
                }
            }
            2 => {
                a = form()
                    .child(heading(if self.rule.is_some() {
                        "Изменить правило"
                    } else {
                        "Новое правило"
                    }))
                    .child(row().child(self.field(1)))
                    .child(row().child(self.field(2)))
                    .child(
                        label(
                            "Оставьте замену пустой, чтобы добавить слово в исключения.",
                            14.,
                            p.soft,
                        )
                        .max_w(px(275.)),
                    )
                    .child(
                        row()
                            .gap_2()
                            .when(self.rule.is_some(), |d| {
                                d.child(self.button("cancel", "Отмена", Action::Cancel, false, cx))
                            })
                            .child(fill())
                            .child(self.button("save", "Сохранить", Action::NewRule, true, cx)),
                    );
                b = b.child(
                    row()
                        .gap_3()
                        .child(heading("Правила"))
                        .child(label(
                            (self.cfg.words.len() + self.cfg.replacements.len()).to_string(),
                            15.,
                            p.low,
                        ))
                        .child(fill())
                        .child(row().w(px(218.)).child(self.field(3)))
                        .pb_4()
                        .border_b_1()
                        .border_color(rgb(p.line)),
                );
                let q = self.text(3, cx).to_lowercase();
                let mut count = 0usize;
                for (k, v) in self
                    .cfg
                    .words
                    .iter()
                    .map(|k| (k, "Не менять"))
                    .chain(self.cfg.replacements.iter().map(|(k, v)| (k, v.as_str())))
                {
                    if !k.contains(&q) && !v.to_lowercase().contains(&q) {
                        continue;
                    }
                    count += 1;
                    b = b.child(
                        row()
                            .h(px(64.))
                            .border_b_1()
                            .border_color(rgb(p.line))
                            .gap_2()
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(label(k.clone(), 15., p.text).truncate())
                                    .child(
                                        label(
                                            v.to_owned(),
                                            13.,
                                            if self.cfg.words.contains(k) {
                                                p.low
                                            } else {
                                                p.accent
                                            },
                                        )
                                        .truncate(),
                                    ),
                            )
                            .child(self.button(
                                ("rule", count),
                                "Изменить",
                                Action::Edit(k.clone()),
                                false,
                                cx,
                            ))
                            .child(self.button(
                                ("remove", count),
                                "×",
                                Action::Delete(k.clone()),
                                false,
                                cx,
                            )),
                    );
                }

                if count == 0 {
                    let tip = if !q.is_empty() {
                        "Попробуйте другое слово или часть фразы."
                    } else if self.cfg.escape {
                        "Нажмите Esc после автоправки, чтобы отменить её и добавить слово в исключения."
                    } else if self.cfg.learning {
                        "Дважды исправьте одно слово двойным Shift, и здесь появится правило замены."
                    } else {
                        "Добавьте первое правило в форме слева."
                    };
                    b = b.child(
                        col()
                            .items_center()
                            .pt(px(48.))
                            .gap_3()
                            .child(icon("book", 32., p.accent))
                            .child(strong(
                                if q.is_empty() {
                                    "Словарь пока пуст"
                                } else {
                                    "Правил не найдено"
                                },
                                16.,
                                p.text,
                            ))
                            .child(label(tip, 14., p.low).max_w(px(346.)).text_center()),
                    );
                }
            }
            3 => {
                a = form()
                    .child(heading("Добавить программу"))
                    .child(row().child(self.field(4)))
                    .child(
                        row()
                            .justify_between()
                            .child(self.button("browse", "Выбрать…", Action::Browse, false, cx))
                            .child(self.button(
                                "mode",
                                mode(self.mode),
                                Action::NextMode(None),
                                false,
                                cx,
                            )),
                    )
                    .child(
                        label(
                            match self.mode {
                                Mode::Manual => "Работают только горячие клавиши.",
                                Mode::Allow => "Действуют общие настройки ввода.",
                                Mode::Off => "TwinKey не будет менять ввод в этой программе.",
                            },
                            14.,
                            p.soft,
                        )
                        .max_w(px(272.)),
                    )
                    .child(row().justify_end().child(self.button(
                        "add",
                        "Добавить",
                        Action::AddApp,
                        true,
                        cx,
                    )));
                b = b.child(heading("Отдельные настройки").mb_3()).child(
                    self.switch(
                        "Игры и редакторы кода",
                        "Использовать только горячие клавиши",
                        flag!(skip_games),
                        cx,
                    )
                    .py_4()
                    .border_b_1()
                    .border_color(rgb(p.line))
                    .rounded_none(),
                );
                for (i, (k, m)) in self.cfg.apps.iter().enumerate() {
                    b = b.child(
                        row()
                            .h(px(60.))
                            .border_b_1()
                            .border_color(rgb(p.line))
                            .gap_2()
                            .child(
                                label(k.rsplit('/').next().unwrap_or(k).to_string(), 14., p.text)
                                    .flex_1()
                                    .truncate(),
                            )
                            .child(self.button(
                                ("app", i),
                                mode(*m),
                                Action::NextMode(Some(k.clone())),
                                false,
                                cx,
                            ))
                            .child(self.button(
                                ("del", i),
                                "×",
                                Action::RemoveApp(k.clone()),
                                false,
                                cx,
                            )),
                    );
                }
            }

            _ => return self.system(cx),
        }
        row().items_start().w_full().gap(px(44.)).child(a).child(b)
    }
    fn system(&self, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let section = |name: &'static str| col().w_full().gap_4().child(strong(name, 19., p.text));
        let behavior = section("Основные")
            .child(self.switch("Тёмная тема", "Оформление окна", flag!(dark_theme), cx))
            .child(self.switch(
                "Запускать при входе",
                "Запускать TwinKey в фоне",
                flag!(startup),
                cx,
            ))
            .child(self.switch(
                "Уменьшить движение",
                "Отключить анимации",
                flag!(reduce_motion),
                cx,
            ));
        #[cfg(target_os = "macos")]
        let behavior = behavior.child(
            row()
                .gap_2()
                .child(label(self.service.status.editor_status, 13., p.low).max_w(px(210.)))
                .child(self.button("access", "Запросить доступ", Action::Access, false, cx)),
        );
        let mut sounds = section("Звуки");
        for (i, (name, sound)) in [
            ("Смена раскладки", self.cfg.switch_sound),
            ("Исправление текста", self.cfg.typo_sound),
        ]
        .into_iter()
        .enumerate()
        {
            let sound = match sound {
                Sound::Silent => "Выключен",
                Sound::Click => "Щелчок",
                Sound::Bell => "Колокольчик",
                Sound::Alert => "Сигнал",
            };
            sounds = sounds.child(
                row()
                    .justify_between()
                    .child(label(name, 15., p.text))
                    .child(self.button(("audio", i), sound, Action::Audio(i == 1), false, cx)),
            );
        }
        let (typos, yo) = self.service.rules.lengths();
        let age = if self.service.rules.checked == 0 {
            "Встроенные словари".to_string()
        } else {
            format!("Дней с обновления — {}", self.service.rules.age_days())
        };
        let rules = section("Словари")
            .child(self.switch(
                "Обновлять словари",
                "Проверять раз в неделю",
                flag!(updates),
                cx,
            ))
            .child(col().gap_1().child(label(age, 14., p.text)).child(label(
                format!("Опечаток {typos}  ·  Форм с «ё» {yo}"),
                13.,
                p.low,
            )))
            .when(!self.service.loading, |d| {
                d.child(row().child(self.button(
                    "fetch",
                    "Обновить словари",
                    Action::Refresh,
                    false,
                    cx,
                )))
            })
            .when(!self.service.dict_msg.is_empty(), |d| {
                d.child(label(self.service.dict_msg.clone(), 13., p.low).max_w(px(380.)))
            });
        let versions = section(concat!("TwinKey ", env!("CARGO_PKG_VERSION")))
            .child(self.switch(
                "Обновлять приложение",
                "Ежедневно проверять релизы GitHub",
                flag!(app_updates),
                cx,
            ))
            .child(
                row()
                    .gap_2()
                    .when(
                        self.cfg.app_updates
                            && !self.service.checking
                            && self.service.next_release.is_some(),
                        |d| {
                            d.child(self.button(
                                "update",
                                "Проверить версию",
                                Action::Check,
                                true,
                                cx,
                            ))
                        },
                    )
                    .child(self.button(
                        "github",
                        "Релизы на GitHub",
                        Action::Link("https://github.com/Desai0/TwinKey/releases"),
                        false,
                        cx,
                    )),
            )
            .when(!self.service.release_msg.is_empty(), |d| {
                d.child(label(self.service.release_msg.clone(), 13., p.low).max_w(px(380.)))
            });
        let mut app = col().w_full().gap_3().child(
            row()
                .w_full()
                .justify_between()
                .pt_4()
                .border_t_1()
                .border_color(rgb(p.line))
                .child(self.button(
                    "credits",
                    if self.licenses {
                        "Скрыть лицензии"
                    } else {
                        "Источники и лицензии"
                    },
                    Action::Licenses,
                    false,
                    cx,
                ))
                .child(self.button("exit", "Выйти из TwinKey", Action::Quit, false, cx)),
        );
        if self.licenses {
            for (name, url) in [
                (
                    "FrequencyWords · CC BY-SA 4.0",
                    "https://github.com/hermitdave/FrequencyWords",
                ),
                ("Tatoeba · CC BY 2.0 FR", "https://tatoeba.org/en/downloads"),
                ("typos · MIT", "https://github.com/crate-ci/typos"),
                ("eyo-kernel · MIT", "https://github.com/e2yo/eyo-kernel"),
                ("Onest · OFL", "https://github.com/googlefonts/onest"),
            ] {
                app = app.child(row().child(self.button(name, name, Action::Link(url), false, cx)));
            }
            app = app
                .child(label(self.service.dir.display().to_string(), 12., p.low).max_w(px(604.)))
                .child(
                    label(include_str!("../../assets/OFL-Onest.txt"), 12., p.low).max_w(px(604.)),
                );
        }

        let column = || col().flex_1().min_w_0().gap(px(30.));
        col()
            .w_full()
            .gap_6()
            .child(
                row()
                    .items_start()
                    .gap(px(56.))
                    .w_full()
                    .child(column().child(behavior).child(sounds))
                    .child(column().child(versions).child(rules)),
            )
            .child(app)
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let brand = row()
            .h_full()
            .gap(px(10.))
            .window_control_area(WindowControlArea::Drag)
            .child(
                center()
                    .size(px(36.))
                    .rounded(px(11.))
                    .bg(gradient(0x507aff, 0x1742f1))
                    .child(icon("mark", 26., 0xffffff)),
            )
            .child(label("TwinKey", 23., p.text).font_weight(FontWeight::BOLD));
        let current = self.selection.position();
        let tail = self.trailing.position();
        let stretch = (current - tail).abs().min(0.52);
        let mut nav = row().relative().h(px(48.)).child(
            div()
                .absolute()
                .left(px(102. * (current + tail) * 0.5 + 38. - 51. * stretch))
                .bottom(px(1.))
                .h(px(3.))
                .w(px(26. + 102. * stretch))
                .rounded_full()
                .bg(rgb(p.accent)),
        );
        for (i, s) in TABS.iter().enumerate() {
            nav = nav.child(
                center()
                    .id(("nav", i))
                    .w(px(102.))
                    .h(px(37.))
                    .cursor_pointer()
                    .rounded_lg()
                    .hover(|d| d.bg(rgb(p.surface)))
                    .active(|d| d.opacity(0.65))
                    .child(
                        label(
                            *s,
                            14.,
                            blend(p.soft, p.accent, (1. - (current - i as f32).abs()).max(0.)),
                        )
                        .font_weight(if i == self.page {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        }),
                    )
                    .on_click(cx.listener(move |v, _, w, cx| v.act(Action::Tab(i), w, cx))),
            );
        }
        let on = self.cfg.enabled;
        let ready = self.service.status.ready;
        let power = row()
            .id("power")
            .gap(px(9.))
            .h(px(40.))
            .cursor_pointer()
            .active(|d| d.opacity(0.74))
            .child(div().size(px(7.)).rounded_full().bg(rgb(if !on {
                p.low
            } else if ready {
                0x18b57c
            } else {
                0xf39a31
            })))
            .child(label(
                if !on {
                    "На паузе"
                } else if ready {
                    "Активно"
                } else {
                    "Ожидание"
                },
                14.,
                p.text,
            ))
            .child(self.rail("power", on))
            .on_click(
                cx.listener(|v, _, w, cx| v.act(Action::Toggle(flag!(enabled), "power"), w, cx)),
            );
        let drag = || fill().h_full().window_control_area(WindowControlArea::Drag);
        row()
            .h(px(72.))
            .w_full()
            .max_w(px(910.))
            .flex_none()
            .child(brand)
            .child(drag())
            .child(nav)
            .child(drag())
            .child(
                center()
                    .id("appearance")
                    .size(px(36.))
                    .rounded_full()
                    .mr_4()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(p.lift)))
                    .active(|d| d.opacity(0.68))
                    .child(icon(
                        if self.cfg.dark_theme { "sun" } else { "moon" },
                        20.,
                        p.soft,
                    ))
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.act(Action::Toggle(flag!(dark_theme), "Тёмная тема"), w, cx)
                    })),
            )
            .child(power)
    }
    fn window_bar(&self, cx: &Context<Self>) -> Div {
        let p = self.palette();
        let mut bar = row()
            .w_full()
            .flex_none()
            .h(px(28.))
            .child(fill().h_full().window_control_area(WindowControlArea::Drag));
        if cfg!(windows) {
            for (i, name) in ["min", "zoom", "close"].into_iter().enumerate() {
                bar = bar.child(
                    center()
                        .id(("control", i))
                        .w(px(43.))
                        .h_full()
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(if i == 2 { p.danger } else { p.lift })))
                        .child(icon(name, 15., p.soft))
                        .on_click(cx.listener(move |v, _, w, cx| match i {
                            0 => w.minimize_window(),
                            1 => crate::toggle_zoom(w),
                            _ if v.service.can_hide() => crate::visibility(w, cx, false),
                            _ => cx.quit(),
                        })),
                );
            }
        }
        bar
    }
}
impl Render for View {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.progress();
        if self.cfg.reduce_motion {
            self.selection.aim(self.page as f32, true);
            self.trailing.aim(self.page as f32, true);
            self.lift.aim(0., true);
            self.toggled.clear();
            self.expansion.aim(self.deck as u8 as f32, true);
        }
        self.toggled.retain(|_, spring| spring.moving());
        self.colors = Palette::at(self.fraction("Тёмная тема", self.cfg.dark_theme));
        let p = self.palette();
        if t < 1.
            || self.trailing.moving()
            || self.lift.moving()
            || self.expansion.moving()
            || self.selection.moving()
            || !self.toggled.is_empty()
        {
            w.request_animation_frame();
        }
        let status = &self.service.status;
        let note = if !self.service.save_error.is_empty() {
            &self.service.save_error
        } else if self.cfg.enabled && !status.message.is_empty() {
            &status.message
        } else {
            &self.notice
        };
        let heading = [
            "",
            "Настройки ввода",
            "Личный словарь",
            "Программы",
            "Система",
        ][self.page];
        let body = if self.page == 0 {
            self.home(w, cx)
        } else {
            self.settings(cx)
        };
        let c = status.counts;
        let stats = row()
            .w_full()
            .border_t_1()
            .border_color(rgb(p.line))
            .gap_5()
            .pt(px(16.))
            .child(label("За сеанс", 13., p.low))
            .children(
                [
                    ("Раскладка", c.layout),
                    ("Исправления", c.spelling),
                    ("Вручную", c.manual),
                ]
                .map(|(name, n)| {
                    row().gap_2().child(label(name, 13., p.low)).child(strong(
                        n.to_string(),
                        13.,
                        p.text,
                    ))
                }),
            )
            .child(fill())
            .child(row().gap_2().child(icon("lock", 14., p.low)).child(label(
                "Обработка на устройстве",
                13.,
                p.low,
            )));
        let page = col()
            .w_full()
            .max_w(px(910.))
            .gap(px(22.))
            .flex_none()
            .pt(px(10.))
            .pb(px(22.))
            .when(self.page != 0, |d| {
                d.child(
                    label(heading, 30., p.text)
                        .font_weight(FontWeight::BOLD)
                        .mt_2(),
                )
            })
            .when(!note.is_empty(), |d| {
                d.child(label(note.clone(), 14., p.accent).max_w(px(850.)))
            })
            .child(body)
            .when(self.page == 0 && !self.deck, |d| d.child(stats))
            .relative()
            .left(px(34. * self.direction * (1. - t)))
            .top(px(14. * (1. - self.direction.abs()) * (1. - t)))
            .opacity(0.15 + 0.85 * t);
        col()
            .font_family("Onest")
            .size_full()
            .bg(rgb(p.base))
            .text_color(rgb(p.text))
            .when(cfg!(windows), |d| d.child(self.window_bar(cx)))
            .child(
                col()
                    .items_center()
                    .w_full()
                    .px(px(40.))
                    .flex_none()
                    .child(self.header(cx)),
            )
            .child(
                col()
                    .id(("body", self.page))
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .w_full()
                    .px(px(40.))
                    .overflow_y_scroll()
                    .child(page),
            )
    }
}
