use crate::{
    icons::icon,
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

const TEXT: u32 = 0x162f2b;
const LOW: u32 = 0x667670;
const JADE: u32 = 0x116c58;
const WHITE: u32 = 0xffffff;
const PANEL: u32 = 0xeaf0ed;
const LINE: u32 = 0xd3e0da;
const TABS: [&str; 5] = ["Обзор", "Ввод", "Словарь", "Программы", "Система"];
fn panel() -> Div {
    col()
        .w(px(418.))
        .p(px(24.))
        .gap_3()
        .bg(rgb(WHITE))
        .rounded(px(19.))
        .border_1()
        .border_color(rgb(LINE))
}
fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn center() -> Div {
    row().justify_center()
}
fn label(s: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(color))
        .child(s.into())
}
fn title(s: impl Into<SharedString>) -> Div {
    label(s, 20., TEXT).font_weight(FontWeight::BOLD)
}
fn gradient(a: u32, b: u32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgb(a), 0.),
        linear_color_stop(rgb(b), 1.),
    )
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
    Tab(usize),
    Key(char),
    Toggle(Flag, &'static str),
    Apply,
    Copy,
    Sample(String),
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
pub struct View {
    cfg: Settings,
    engine: Engine,
    service: Service,
    rule: Option<String>,
    licenses: bool,
    inputs: Vec<Entity<InputState>>,
    page: usize,
    prev: f32,
    transition: Instant,
    ru: bool,
    shift: bool,
    flip: Option<Instant>,
    mode: Mode,
    notice: String,
    demo: bool,
    pressed: Option<(char, Instant)>,
    toggled: Option<(&'static str, Instant)>,
    editing: bool,
}
impl View {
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
            "Введите фразу",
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
        .enumerate()
        .map(|(i, h)| {
            cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(h)
                    .default_value(if i == 0 { "Ghbdtn" } else { "" })
            })
        })
        .collect();
        for (i, input) in inputs.iter().enumerate() {
            cx.subscribe_in(input, w, move |this, _, ev: &InputEvent, w, cx| {
                match ev {
                    InputEvent::Change => {
                        if i == 0 && this.editing {
                            this.demo = false;
                            if let Some(ch) = this.text(0, cx).chars().last() {
                                this.pressed =
                                    Some((ch.to_lowercase().next().unwrap_or(ch), Instant::now()));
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
                    InputEvent::Blur if i == 0 => this.editing = false,
                    _ => {}
                }
                cx.notify()
            })
            .detach();
        }
        Self {
            cfg,
            service,
            rule: None,
            licenses: false,
            engine,
            inputs,
            page: 0,
            prev: 0.,
            transition: Instant::now(),
            ru: false,
            shift: false,
            flip: None,
            mode: Mode::Manual,
            notice: String::new(),
            demo: true,
            pressed: None,
            toggled: None,
            editing: false,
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
        1. - (1. - (self.transition.elapsed().as_secs_f32() / 0.29).min(1.)).powi(4)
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
        match a {
            Action::Tab(i) => {
                if i != self.page {
                    self.prev += (self.page as f32 - self.prev) * self.progress();
                    self.page = i;
                    self.transition = Instant::now();
                    self.editing = false;
                }
            }
            Action::Toggle(f, name) => {
                (f.flip)(&mut self.cfg);
                self.toggled = Some((name, Instant::now()));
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
                            if self.demo {
                                s.clear();
                            }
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
                        self.demo = false;
                        self.set(0, s, w, cx);
                    }
                }
            }
            Action::Apply => {
                let raw = self.text(0, cx);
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
                self.demo = false;
                self.editing = false;
            }
            Action::Copy => {
                let s = if self.cfg.automatic {
                    self.engine.preview(&self.text(0, cx), &self.cfg)
                } else {
                    self.text(0, cx)
                };
                if !s.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                    self.notice = "Скопировано".into();
                }
            }
            Action::Sample(s) => {
                self.set(0, s, w, cx);
                self.demo = true;
                self.editing = false;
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
        center()
            .id(id)
            .h(px(36.))
            .px(px(15.))
            .rounded(px(11.))
            .cursor_pointer()
            .bg(rgb(if hot { JADE } else { PANEL }))
            .hover(move |d| d.bg(rgb(if hot { 0x21846b } else { LINE })))
            .active(|d| d.opacity(0.7))
            .child(label(s, 14., if hot { WHITE } else { TEXT }).font_weight(FontWeight::SEMIBOLD))
            .on_click(cx.listener(move |v, _, w, cx| v.act(a.clone(), w, cx)))
    }
    fn switch(
        &self,
        name: &'static str,
        hint: &'static str,
        f: Flag,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        self.control(name, hint, &[], f, cx)
    }
    fn shortcut(
        &self,
        name: &'static str,
        keys: &'static [&'static str],
        f: Flag,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        self.control(name, "", keys, f, cx)
    }
    fn control(
        &self,
        name: &'static str,
        hint: &'static str,
        keycaps: &'static [&'static str],
        f: Flag,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let compact = hint.is_empty() && keycaps.is_empty();
        let on = (f.read)(&self.cfg);
        let lag = if self.cfg.reduce_motion {
            0.
        } else {
            self.toggled
                .filter(|(label, _)| *label == name)
                .map_or(0., |(_, at)| {
                    (1. - at.elapsed().as_secs_f32() / 0.18).max(0.).powi(3)
                })
        };
        let fraction = if on { 1. - lag } else { lag };
        let rail = row()
            .flex_none()
            .w(px(37.))
            .h(px(22.))
            .px(px(3.))
            .rounded_full()
            .bg(rgb(if on { JADE } else { 0xc8d1cd }))
            .child(
                div()
                    .size(px(16.))
                    .relative()
                    .left(px(15. * fraction))
                    .rounded_full()
                    .bg(rgb(WHITE)),
            );
        let desc = col()
            .min_w_0()
            .max_w(px(308.))
            .gap_1()
            .child(
                label(name, 14., if on || !compact { TEXT } else { LOW })
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .when(!hint.is_empty(), |d| d.child(label(hint, 13., LOW)))
            .when(!keycaps.is_empty(), |d| {
                let mut keys = row().gap_1();
                for &key in keycaps {
                    keys = keys.child(if matches!(key, "+" | "или") {
                        label(key, 12., LOW).px_1()
                    } else {
                        label(key, 12., JADE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .px_2()
                            .rounded_md()
                            .bg(rgb(0xf4f7f4))
                            .border_1()
                            .border_b_2()
                            .border_color(rgb(LINE))
                    });
                }
                d.child(keys)
            });
        row()
            .id(name)
            .gap_3()
            .py_2()
            .cursor_pointer()
            .hover(|d| d.bg(rgba(0x14694d0a)))
            .rounded_lg()
            .when(compact, |d| d.flex_row_reverse())
            .when(!compact, |d| d.w_full().justify_between())
            .child(desc)
            .child(rail)
            .on_click(cx.listener(move |v, _, w, cx| v.act(Action::Toggle(f, name), w, cx)))
    }
    fn keyboard(&self, w: &Window, cx: &Context<Self>) -> Div {
        let time = if self.cfg.reduce_motion {
            1.
        } else {
            self.flip.map_or(1., |at| at.elapsed().as_secs_f32() / 0.41)
        };
        let mut deck = col()
            .gap(px(7.))
            .w(px(804.))
            .p(px(12.))
            .rounded(px(20.))
            .bg(rgb(0xd8dbd4))
            .border_color(rgb(0xc5c9c1))
            .border_1()
            .shadow_md();
        for (r, (en, ru)) in [
            ("qwertyuiop[]⌫", "йцукенгшщзхъ⌫"),
            ("⇧asdfghjkl;'↵", "⇧фывапролджэ↵"),
            ("⇄zxcvbnm,./␣", "⇄ячсмитьбю.␣"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut keys = row().gap(px(5.)).w_full();
            for (i, (a, b)) in en.chars().zip(ru.chars()).enumerate() {
                let phase = ((time - 0.034 * i as f32) * 2.0).clamp(0., 1.);
                let wave = 4. * phase * (1. - phase);
                let (main, sub) = if self.ru == (phase >= 0.5) {
                    (b, a)
                } else {
                    (a, b)
                };
                let c = if self.ru { b } else { a };
                let enter = c == '↵';
                let active = c == '⇧' && self.shift;
                let down = self.pressed.filter(|(k, _)| *k == c).map_or(0., |(_, at)| {
                    (1. - at.elapsed().as_secs_f32() / 0.14).max(0.).powi(2)
                });
                let depth = if self.cfg.reduce_motion {
                    0.
                } else {
                    3. * down + wave * 3.
                };
                let key = if c == '⇄' {
                    if self.ru {
                        "⇄    RU".into()
                    } else {
                        "⇄    EN".into()
                    }
                } else {
                    main.to_uppercase().to_string()
                };
                let width = match c {
                    '⌫' => 118.,
                    '⇧' => 70.,
                    '↵' => 98.,
                    '⇄' => 96.,
                    '␣' => 126.,
                    _ => 50.,
                };
                let face = center()
                    .relative()
                    .w_full()
                    .h(px(46.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(if enter { 0x397f6c } else { 0xffffff }))
                    .bg(if enter {
                        gradient(0x29836a, 0x12604e)
                    } else {
                        gradient(0xfefefa, 0xf5f4ee)
                    })
                    .child(
                        label(
                            key,
                            if c == '⇄' {
                                15.
                            } else if a == b {
                                22.
                            } else {
                                18.
                            },
                            if enter {
                                WHITE
                            } else if wave > 0.15 || active || c == '⇄' {
                                JADE
                            } else {
                                TEXT
                            },
                        )
                        .font_weight(FontWeight::SEMIBOLD),
                    )
                    .when(a != b, |d| {
                        d.child(
                            label(sub.to_uppercase().to_string(), 10., LOW)
                                .absolute()
                                .bottom(px(3.))
                                .right(px(7.)),
                        )
                    });
                keys = keys.child(
                    div()
                        .id(("key", r * 16 + i))
                        .w(px(width))
                        .h(px(51.))
                        .pt(px(depth))
                        .bg(rgb(if enter { 0x114637 } else { 0xafb3ab }))
                        .rounded(px(9.))
                        .cursor_pointer()
                        .hover(|d| d.border_1().border_color(rgb(JADE)))
                        .active(|d| d.pt(px(4.)))
                        .child(face)
                        .on_click(cx.listener(move |v, _, w, cx| v.act(Action::Key(c), w, cx))),
                );
            }
            deck = deck.child(keys);
        }
        if time < 1.
            || !self.cfg.reduce_motion
                && self
                    .pressed
                    .is_some_and(|(_, at)| at.elapsed().as_secs_f32() < 0.15)
        {
            w.request_animation_frame();
        }
        deck
    }
    fn home(&self, w: &Window, cx: &Context<Self>) -> Div {
        let raw = self.text(0, cx);
        let out = if self.cfg.automatic {
            self.engine.preview(&raw, &self.cfg)
        } else {
            raw.clone()
        };
        let large = if raw.chars().count().max(out.chars().count()) > 12 {
            21.
        } else {
            40.
        };
        let edit = if self.editing {
            Input::new(&self.inputs[0])
                .appearance(false)
                .text_size(px(23.))
                .text_color(rgb(TEXT))
                .bg(rgb(WHITE))
                .rounded_lg()
                .h(px(50.))
                .into_any_element()
        } else {
            label(
                if raw.is_empty() {
                    "Введите фразу".into()
                } else {
                    raw
                },
                large,
                0xf6f7ed,
            )
            .truncate()
            .id("edit")
            .cursor_text()
            .on_click(cx.listener(|v, _, w, cx| {
                v.editing = true;
                if v.demo {
                    v.set(0, "", w, cx);
                    v.demo = false;
                }
                v.inputs[0].update(cx, |i, cx| i.focus(w, cx));
                cx.notify();
            }))
            .into_any_element()
        };
        let preview = center()
            .gap_5()
            .h(px(62.))
            .child(row().w(px(340.)).justify_end().child(edit))
            .child(
                center()
                    .size(px(44.))
                    .rounded_full()
                    .bg(rgb(0xc8f4ac))
                    .child(icon("arrow", 23., TEXT))
                    .id("apply")
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(WHITE)))
                    .on_click(cx.listener(|v, _, w, cx| v.act(Action::Apply, w, cx))),
            )
            .child(
                row().w(px(340.)).child(
                    label(out, large, 0xc8f4ac)
                        .font_weight(FontWeight::BOLD)
                        .truncate()
                        .id("copy")
                        .cursor_pointer()
                        .hover(|d| d.text_color(rgb(WHITE)))
                        .on_click(cx.listener(|v, _, w, cx| v.act(Action::Copy, w, cx))),
                ),
            );
        let mut samples = center()
            .gap_2()
            .child(label("Примеры", 13., 0xa2c2b9).mr_2());
        for s in ["Z nen", "ВОт", "привте", "Ш фь"] {
            samples = samples.child(
                label(s, 13., 0xe7f4ec)
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(rgba(0xffffff16))
                    .id(s)
                    .cursor_pointer()
                    .hover(|d| d.bg(rgba(0xffffff33)))
                    .on_click(
                        cx.listener(move |v, _, w, cx| v.act(Action::Sample(s.into()), w, cx)),
                    ),
            );
        }
        let options = row()
            .justify_between()
            .w(px(804.))
            .child(self.switch("Автопереключение", "", flag!(automatic), cx))
            .child(self.switch("Опечатки", "", flag!(typos), cx))
            .child(self.switch("Регистр", "", flag!(capitals), cx))
            .child(self.switch("Буква «ё»", "", flag!(yo), cx));
        col()
            .items_center()
            .gap(px(26.))
            .child(
                col()
                    .items_center()
                    .justify_between()
                    .w(px(856.))
                    .h(px(206.))
                    .rounded(px(24.))
                    .relative()
                    .overflow_hidden()
                    .bg(gradient(0x204c43, 0x103631))
                    .child(
                        svg()
                            .path("ripples")
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(px(856.))
                            .h(px(206.))
                            .text_color(rgba(0xbbfbd333)),
                    )
                    .py(px(21.))
                    .child(
                        row()
                            .w(px(752.))
                            .justify_between()
                            .child(label("Ваш текст", 13., 0xaed1c3))
                            .child(
                                row()
                                    .id("copy-icon")
                                    .gap_2()
                                    .cursor_pointer()
                                    .child(label("Скопировать", 13., 0xaed1c3))
                                    .child(icon("copy", 15., 0xaed1c3))
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.act(Action::Copy, w, cx)),
                                    ),
                            ),
                    )
                    .child(preview)
                    .child(samples),
            )
            .child(self.keyboard(w, cx))
            .child(options)
    }
    fn field(&self, i: usize) -> Div {
        div()
            .rounded_lg()
            .bg(rgb(PANEL))
            .p_1()
            .child(Input::new(&self.inputs[i]).appearance(false))
    }
    fn settings(&self, cx: &Context<Self>) -> Div {
        let mut a = panel();
        let mut b = panel();
        let mode = |m| match m {
            Mode::Allow => "Обычный",
            Mode::Manual => "Вручную",
            Mode::Off => "Отключено",
        };
        match self.page {
            1 => {
                a = a
                    .child(title("Горячие клавиши"))
                    .child(self.shortcut("Отменить и запомнить", &["Esc"], flag!(escape), cx))
                    .child(self.shortcut("Сменить раскладку", &["Shift"], flag!(single), cx))
                    .child(self.shortcut(
                        "Исправить слово или выделение",
                        if cfg!(windows) {
                            &["Shift × 2", "или", "Pause"]
                        } else {
                            &["Shift × 2", "или", "F15"]
                        },
                        flag!(double),
                        cx,
                    ))
                    .child(self.shortcut(
                        "Переключить авторежим",
                        &["Левый Shift", "+", "Правый Shift"],
                        flag!(chord),
                        cx,
                    ));
                b = b
                    .child(title("При наборе"))
                    .child(self.switch(
                        "До пробела",
                        "Менять язык сразу после распознавания",
                        flag!(instant),
                        cx,
                    ))
                    .child(self.switch(
                        "Обучение",
                        "Повторный набор и две правки двойным Shift",
                        flag!(learning),
                        cx,
                    ))
                    .child(self.switch(
                        "Типографика",
                        "Длинное тире и кавычки «ёлочки»",
                        flag!(typography),
                        cx,
                    ));
                #[cfg(target_os = "macos")]
                {
                    b = b
                        .child(self.switch("Вставка без оформления", "⌘V", flag!(plain_paste), cx))
                        .child(self.switch("Раскладка Mac", "Русская", flag!(mac_keys), cx));
                }
            }
            2 => {
                a = a
                    .child(title(if self.rule.is_some() {
                        "Изменить правило"
                    } else {
                        "Новое правило"
                    }))
                    .child(self.field(1))
                    .child(self.field(2))
                    .child(label("Без замены слово станет исключением", 13., LOW))
                    .child(self.button("save", "Сохранить", Action::NewRule, true, cx))
                    .when(self.rule.is_some(), |d| {
                        d.child(self.button("cancel", "Отмена", Action::Cancel, false, cx))
                    });
                b = b
                    .child(title(format!(
                        "Правила  ·  {}",
                        self.cfg.words.len() + self.cfg.replacements.len()
                    )))
                    .child(self.field(3));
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
                            .gap_2()
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(label(k.clone(), 15., TEXT).truncate())
                                    .child(label(v.to_owned(), 13., LOW).truncate()),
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
                        "По этому запросу правил нет"
                    } else if self.cfg.escape {
                        "Нажмите Esc после автоправки, чтобы отменить её и добавить слово в исключения."
                    } else if self.cfg.learning {
                        "Дважды исправьте одно слово двойным Shift, и здесь появится правило замены."
                    } else {
                        "Добавьте первое правило в форме слева."
                    };
                    b = b.child(
                        row()
                            .gap_3()
                            .py_2()
                            .child(icon("book", 22., JADE))
                            .child(label(tip, 14., LOW).flex_1()),
                    );
                }
            }
            3 => {
                a = a
                    .child(title("Добавить программу"))
                    .child(self.field(4))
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
                    .child(label(
                        match self.mode {
                            Mode::Manual => "Только горячие клавиши",
                            Mode::Allow => "Использовать общие настройки",
                            Mode::Off => "Отключить TwinKey для этой программы",
                        },
                        13.,
                        LOW,
                    ))
                    .child(self.button("add", "Добавить", Action::AddApp, true, cx));
                b = b.child(title("Исключения")).child(self.switch(
                    "Игры и редакторы кода",
                    "Использовать только горячие клавиши",
                    flag!(skip_games),
                    cx,
                ));
                for (i, (k, m)) in self.cfg.apps.iter().enumerate() {
                    b = b.child(
                        row()
                            .gap_2()
                            .child(
                                label(k.rsplit('/').next().unwrap_or(k).to_string(), 14., TEXT)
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
            _ => {
                a = a
                    .child(title("Поведение"))
                    .child(self.switch(
                        "Меньше движения",
                        "Отключить переходы и волну клавиш",
                        flag!(reduce_motion),
                        cx,
                    ))
                    .child(self.switch(
                        "При входе в систему",
                        "Запускать приложение в фоне",
                        flag!(startup),
                        cx,
                    ))
                    .child(self.switch("Обновлять словари", "Раз в неделю", flag!(updates), cx));
                b = b.child(title("Звуки"));
                for (i, (name, sound)) in [
                    ("Раскладка", self.cfg.switch_sound),
                    ("Исправление", self.cfg.typo_sound),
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
                    b =
                        b.child(row().justify_between().child(label(name, 15., TEXT)).child(
                            self.button(("audio", i), sound, Action::Audio(i == 1), false, cx),
                        ));
                }
                let (typos, yo) = self.service.rules.lengths();
                a = a
                    .child(label(
                        format!("Опечаток {typos}  ·  Форм с «ё» {yo}"),
                        13.,
                        LOW,
                    ))
                    .child(label(
                        if self.service.rules.checked == 0 {
                            "Встроенные словари".to_string()
                        } else {
                            format!("Дней с обновления — {}", self.service.rules.age_days())
                        },
                        13.,
                        LOW,
                    ))
                    .when(!self.service.loading, |d| {
                        d.child(self.button(
                            "fetch",
                            "Обновить словари",
                            Action::Refresh,
                            false,
                            cx,
                        ))
                    })
                    .when(!self.service.dict_msg.is_empty(), |d| {
                        d.child(label(self.service.dict_msg.clone(), 13., LOW))
                    })
                    .child(self.button("exit", "Выйти из TwinKey", Action::Quit, false, cx));
                b = b
                    .child(title(format!("TwinKey {}", env!("CARGO_PKG_VERSION"))))
                    .child(self.switch(
                        "Обновлять приложение",
                        "Ежедневно проверять релизы GitHub",
                        flag!(app_updates),
                        cx,
                    ))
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
                    .when(!self.service.release_msg.is_empty(), |d| {
                        d.child(label(self.service.release_msg.clone(), 13., LOW))
                    })
                    .child(self.button(
                        "github",
                        "Релизы на GitHub",
                        Action::Link("https://github.com/Desai0/TwinKey/releases"),
                        false,
                        cx,
                    ))
                    .child(self.button(
                        "credits",
                        "Источники и лицензии",
                        Action::Licenses,
                        false,
                        cx,
                    ));
                #[cfg(target_os = "macos")]
                {
                    a = a
                        .child(label(self.service.status.editor_status, 13., LOW))
                        .child(self.button(
                            "access",
                            "Запросить доступ",
                            Action::Access,
                            false,
                            cx,
                        ));
                }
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
                        b = b.child(self.button(name, name, Action::Link(url), false, cx));
                    }
                    b = b
                        .child(label(self.service.dir.display().to_string(), 12., LOW))
                        .child(label(include_str!("../../assets/OFL-Onest.txt"), 12., LOW));
                }
            }
        }
        row()
            .items_start()
            .justify_between()
            .w(px(856.))
            .child(a)
            .child(b)
    }
}
impl Render for View {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.progress();
        if !self.cfg.reduce_motion
            && self
                .toggled
                .is_some_and(|(_, at)| at.elapsed().as_secs_f32() < 0.18)
        {
            w.request_animation_frame();
        }
        if t < 1. {
            w.request_animation_frame();
        }
        let brand = row()
            .gap_2()
            .pl_5()
            .pr_2()
            .h_full()
            .window_control_area(WindowControlArea::Drag)
            .child(
                center()
                    .size(px(34.))
                    .rounded(px(11.))
                    .bg(rgb(TEXT))
                    .child(icon("swap", 22., 0xc8f4ac)),
            )
            .child(label("TwinKey", 21., TEXT).font_weight(FontWeight::BOLD));
        let status = &self.service.status;
        let active = self.cfg.enabled && status.ready;
        let power = row()
            .gap_2()
            .id("power")
            .cursor_pointer()
            .rounded_full()
            .px_3()
            .h(px(34.))
            .mr_2()
            .bg(rgb(if active { 0xddeee4 } else { 0xebece8 }))
            .hover(|d| d.bg(rgb(LINE)))
            .child(div().size(px(8.)).rounded_full().bg(rgb(if active {
                0x1d9366
            } else {
                0xac915d
            })))
            .child(
                label(
                    if !self.cfg.enabled {
                        "Включить"
                    } else if active {
                        "Активно"
                    } else {
                        "Ожидание"
                    },
                    13.,
                    if active { JADE } else { LOW },
                )
                .font_weight(FontWeight::SEMIBOLD),
            )
            .on_click(
                cx.listener(|v, _, w, cx| v.act(Action::Toggle(flag!(enabled), "power"), w, cx)),
            );
        let mut nav = row().relative().h(px(68.)).child(
            div()
                .absolute()
                .bottom_0()
                .left(px(
                    10. + 118. * (self.prev + (self.page as f32 - self.prev) * t)
                ))
                .w(px(98.))
                .h(px(3.))
                .rounded_full()
                .bg(rgb(JADE)),
        );
        for (i, s) in TABS.into_iter().enumerate() {
            let color = if i == self.page { JADE } else { LOW };
            nav = nav.child(
                center()
                    .id(("nav", i))
                    .w(px(118.))
                    .h(px(39.))
                    .gap(px(7.))
                    .rounded_lg()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(PANEL)))
                    .child(icon(
                        ["keyboard", "tune", "book", "apps", "system"][i],
                        17.,
                        color,
                    ))
                    .child(label(s, 13., color).font_weight(FontWeight::SEMIBOLD))
                    .on_click(cx.listener(move |v, _, w, cx| v.act(Action::Tab(i), w, cx))),
            );
        }
        let drag = || {
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
        };
        let mut head = row()
            .h(px(69.))
            .flex_none()
            .w_full()
            .pr_3()
            .bg(rgb(WHITE))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(brand)
            .child(drag())
            .child(nav)
            .child(drag())
            .child(power);
        if cfg!(windows) {
            for (i, name) in ["min", "zoom", "close"].into_iter().enumerate() {
                head = head.child(
                    center()
                        .id(("control", i))
                        .size(px(30.))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(PANEL)))
                        .child(icon(name, 16., LOW))
                        .on_click(cx.listener(move |v, _, w, cx| match i {
                            0 => w.minimize_window(),
                            1 => w.zoom_window(),
                            _ if v.service.can_hide() => crate::visibility(w, cx, false),
                            _ => cx.quit(),
                        })),
                );
            }
        }
        let body = if self.page == 0 {
            self.home(w, cx)
        } else {
            self.settings(cx)
        };
        let c = status.counts;
        let note = if !self.service.save_error.is_empty() {
            &self.service.save_error
        } else if self.cfg.enabled && !status.message.is_empty() {
            &status.message
        } else {
            &self.notice
        };
        let footer = row()
            .flex_none()
            .w_full()
            .h(px(46.))
            .px_6()
            .border_t_1()
            .border_color(rgb(LINE))
            .gap_2()
            .child(icon("lock", 14., LOW))
            .child(label("Текст остаётся на устройстве", 12., LOW))
            .child(div().flex_1())
            .child(label(
                format!(
                    "За сеанс     Раскладка  {}      ·      Правки  {}      ·      Вручную  {}",
                    c.layout, c.spelling, c.manual
                ),
                12.,
                LOW,
            ));
        let intro = row()
            .w(px(856.))
            .justify_between()
            .child(
                label(
                    [
                        "Проверка ввода",
                        "Настройки ввода",
                        "Личный словарь",
                        "Правила приложений",
                        "Система",
                    ][self.page],
                    27.,
                    TEXT,
                )
                .font_weight(FontWeight::BOLD),
            )
            .child(
                label(
                    if note.is_empty() {
                        [
                            "Нажмите на текст, чтобы изменить его",
                            "Горячие клавиши и автоматические правки",
                            "Исключения и автозамены",
                            "Индивидуальный режим для каждой программы",
                            "Запуск, звуки и обновления",
                        ][self.page]
                            .to_owned()
                    } else {
                        note.clone()
                    },
                    13.,
                    if note.is_empty() { LOW } else { JADE },
                )
                .max_w(px(500.)),
            );
        let content = col()
            .flex_none()
            .items_center()
            .w_full()
            .py(px(21.))
            .gap_4()
            .child(intro)
            .child(body)
            .opacity(0.35 + 0.65 * t)
            .relative()
            .top(px(10. * (1. - t)));
        col()
            .size_full()
            .font_family("Onest")
            .bg(rgb(0xf5f6f2))
            .text_color(rgb(TEXT))
            .child(head)
            .child(
                col()
                    .id(("body", self.page))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(content),
            )
            .child(footer)
    }
}
