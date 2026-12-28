use gpui::{prelude::*, *};
use gpui_component::input::{Input, InputEvent, InputState};
use std::time::Instant;
use twinkey::{
    config::{self, Mode, Settings, Sound},
    engine::{Engine, Rules, manual},
    platform::Layout,
};

const TEXT: u32 = 0xf5f4f2;
const LOW: u32 = 0xaaaab2;
const ORANGE: u32 = 0xff8945;
const DARK: u32 = 0x141416;
const PANEL: u32 = 0x252529;
const LINE: u32 = 0x39393f;
const TABS: [&str; 5] = ["Обзор", "Ввод", "Словарь", "Программы", "Система"];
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
    label(s, 25., TEXT).font_weight(FontWeight::BOLD)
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
    Reset,
}
pub struct View {
    cfg: Settings,
    engine: Engine,
    initial: Settings,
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
    pub fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let dir = config::directory().unwrap();
        let cfg = config::read_settings(&dir).unwrap_or_default();
        let engine = Engine::new(Rules::load(&dir));
        let inputs: Vec<_> = [
            "Введите фразу",
            "Слово",
            "Замена",
            "Поиск",
            "Имя приложения или путь",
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
            cfg: cfg.clone(),
            initial: cfg,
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
    fn act(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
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
                self.editing = false;
                self.set(0, s, w, cx);
                self.demo = true;
                self.editing = false;
            }
            Action::NewRule => {
                let k = self.text(1, cx).trim().to_lowercase();
                let value = self.text(2, cx).trim().to_owned();
                if !(2..=48).contains(&k.chars().count())
                    || !k.chars().all(char::is_alphabetic)
                    || value.chars().count() > 100
                {
                    self.notice = "Введите слово из 2–48 букв и замену до 100 знаков".into();
                } else {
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
                self.set(1, k.clone(), w, cx);
                self.set(
                    2,
                    self.cfg.replacements.get(&k).cloned().unwrap_or_default(),
                    w,
                    cx,
                );
            }
            Action::Delete(k) => {
                self.cfg.words.remove(&k);
                self.cfg.replacements.remove(&k);
            }
            Action::Browse => {
                if let Some(p) = rfd::FileDialog::new().pick_file() {
                    self.set(4, p.to_string_lossy().to_string(), w, cx);
                }
            }
            Action::NextMode(name) => {
                let m = if let Some(name) = name {
                    self.cfg.apps.get_mut(&name).unwrap()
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
            Action::Reset => {
                self.cfg = self.initial.clone();
                self.notice = "Тестовые изменения сброшены".into();
            }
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
            .bg(rgb(if hot { ORANGE } else { PANEL }))
            .hover(move |d| d.bg(rgb(if hot { 0xffad74 } else { LINE })))
            .active(|d| d.opacity(0.7))
            .child(label(s, 14., if hot { DARK } else { TEXT }).font_weight(FontWeight::SEMIBOLD))
            .on_click(cx.listener(move |v, _, w, cx| v.act(a.clone(), w, cx)))
    }
    fn switch(
        &self,
        name: &'static str,
        hint: &'static str,
        f: Flag,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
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
            .w(px(37.))
            .h(px(22.))
            .px(px(3.))
            .rounded_full()
            .bg(rgb(if on { ORANGE } else { 0x46464c }))
            .child(
                div()
                    .size(px(16.))
                    .relative()
                    .left(px(15. * fraction))
                    .rounded_full()
                    .bg(rgb(if on { DARK } else { TEXT })),
            );
        let desc = col()
            .gap_1()
            .child(
                label(name, 14., if on || !hint.is_empty() { TEXT } else { LOW })
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .when(!hint.is_empty(), |d| d.child(label(hint, 13., LOW)));
        row()
            .id(name)
            .gap_3()
            .py_2()
            .cursor_pointer()
            .hover(|d| d.bg(rgba(0xffffff0a)))
            .rounded_lg()
            .when(hint.is_empty(), |d| d.flex_row_reverse())
            .when(!hint.is_empty(), |d| d.w_full().justify_between())
            .child(desc)
            .child(rail)
            .on_click(cx.listener(move |v, _, w, cx| v.act(Action::Toggle(f, name), w, cx)))
    }
    fn keyboard(&self, w: &Window, cx: &Context<Self>) -> Div {
        let time = if self.cfg.reduce_motion {
            1.
        } else {
            self.flip.map_or(1., |at| at.elapsed().as_secs_f32() / 0.34)
        };
        let mut deck = col()
            .gap(px(7.))
            .w(px(804.))
            .p(px(12.))
            .rounded(px(20.))
            .bg(rgb(0x101012))
            .border_color(rgb(0x4a4a4e))
            .border_2()
            .shadow_xl();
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
                let phase = ((time - 0.045 * i as f32) * 2.5).clamp(0., 1.);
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
                    3. * down + wave * 2.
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
                    '⌫' => 106.,
                    '⇧' => 70.,
                    '↵' => 87.,
                    '⇄' => 96.,
                    '␣' => 121.,
                    _ => 50.,
                };
                let face = center()
                    .relative()
                    .w_full()
                    .h(px(46.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(if enter { 0xffbe83 } else { 0x646469 }))
                    .bg(if enter {
                        gradient(0xffad66, 0xfa6b1b)
                    } else {
                        gradient(0x505054, 0x353538)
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
                                DARK
                            } else if wave > 0.15 || active || c == '⇄' {
                                ORANGE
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
                        .bg(rgb(if enter { 0xb84612 } else { 0x222225 }))
                        .rounded(px(9.))
                        .cursor_pointer()
                        .hover(|d| d.border_1().border_color(rgb(ORANGE)))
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
            38.
        };
        let edit = if self.editing {
            Input::new(&self.inputs[0])
                .appearance(false)
                .text_size(px(23.))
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
                LOW,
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
                label("⟶", 37., ORANGE)
                    .id("apply")
                    .cursor_pointer()
                    .hover(|d| d.text_color(rgb(TEXT)))
                    .on_click(cx.listener(|v, _, w, cx| v.act(Action::Apply, w, cx))),
            )
            .child(
                row().w(px(340.)).child(
                    label(out, large, TEXT)
                        .font_weight(FontWeight::BOLD)
                        .truncate()
                        .id("copy")
                        .cursor_pointer()
                        .hover(|d| d.text_color(rgb(ORANGE)))
                        .on_click(cx.listener(|v, _, w, cx| v.act(Action::Copy, w, cx))),
                ),
            );
        let mut samples = center().gap_4().child(label("Попробуйте", 13., LOW));
        for s in ["Z nen", "ВОт", "привте", "Ш фь"] {
            samples = samples.child(
                label(s, 13., TEXT)
                    .id(s)
                    .cursor_pointer()
                    .hover(|d| d.text_color(rgb(ORANGE)))
                    .on_click(
                        cx.listener(move |v, _, w, cx| v.act(Action::Sample(s.into()), w, cx)),
                    ),
            );
        }
        let options = row()
            .justify_between()
            .w(px(715.))
            .child(self.switch("Автопереключение", "", flag!(automatic), cx))
            .child(self.switch("Опечатки", "", flag!(typos), cx))
            .child(self.switch("Регистр", "", flag!(capitals), cx))
            .child(self.switch("Буква «ё»", "", flag!(yo), cx));
        col()
            .items_center()
            .gap(px(25.))
            .child(col().items_center().gap_1().child(preview).child(samples))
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
        let mut a = col().w(px(350.)).gap_3();
        let mut b = col().w(px(370.)).gap_3();
        let mode = |m| match m {
            Mode::Allow => "Обычный",
            Mode::Manual => "Вручную",
            Mode::Off => "Отключено",
        };
        match self.page {
            1 => {
                a = a
                    .child(title("Горячие клавиши"))
                    .child(self.switch("Сменить раскладку", "Shift", flag!(single), cx))
                    .child(self.switch(
                        "Исправить или отменить",
                        "Shift  →  Shift",
                        flag!(double),
                        cx,
                    ))
                    .child(self.switch(
                        "Переключить авторежим",
                        "Левый Shift + правый Shift",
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
                        "Запоминать повторный ввод",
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
                    .child(title("Личный словарь"))
                    .child(self.field(1))
                    .child(self.field(2))
                    .child(label("Без замены слово станет исключением", 13., LOW))
                    .child(self.button("save", "Сохранить", Action::NewRule, true, cx));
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
                    b = b.child(label("Здесь появятся ваши слова и замены", 14., LOW));
                }
            }
            3 => {
                a = a
                    .child(title("Программы"))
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
                    .child(title("Система"))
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
                b = b
                    .child(label(
                        "Настройки этой сборки действуют только в тестовом окне до его закрытия.",
                        14.,
                        LOW,
                    ))
                    .child(self.button("reset", "Сбросить изменения", Action::Reset, false, cx));
            }
        }
        row()
            .items_start()
            .justify_between()
            .w(px(790.))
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
        let head = row()
            .w_full()
            .justify_between()
            .child(
                row()
                    .gap_3()
                    .child(
                        center()
                            .size(px(34.))
                            .rounded(px(10.))
                            .bg(gradient(0xffad6a, 0xff6820))
                            .child(label("⇄", 23., DARK)),
                    )
                    .child(label("TwinKey", 22., TEXT).font_weight(FontWeight::BOLD))
                    .child(label("GPUI", 12., ORANGE)),
            )
            .child(label(
                "Тестовый режим   ·   изменения только в этом окне",
                13.,
                LOW,
            ));
        let mut dock = row()
            .relative()
            .bg(rgb(0x202023))
            .rounded_full()
            .border_1()
            .border_color(rgb(LINE))
            .p(px(5.))
            .shadow_lg()
            .child(
                div()
                    .absolute()
                    .left(px(
                        5. + 132. * (self.prev + (self.page as f32 - self.prev) * t)
                    ))
                    .top(px(5.))
                    .w(px(132.))
                    .h(px(45.))
                    .rounded_full()
                    .bg(rgb(0x3c3c41))
                    .border_1()
                    .border_color(rgb(0x515154)),
            );
        for (i, s) in TABS.into_iter().enumerate() {
            dock = dock.child(
                center()
                    .id(("nav", i))
                    .w(px(132.))
                    .h(px(45.))
                    .gap_2()
                    .cursor_pointer()
                    .rounded_full()
                    .hover(|d| d.bg(rgba(0xffffff0b)))
                    .child(label(
                        ["⌨", "☷", "◫", "▣", "⚙"][i],
                        18.,
                        if i == self.page { ORANGE } else { LOW },
                    ))
                    .child(
                        label(s, 14., if i == self.page { TEXT } else { LOW })
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .on_click(cx.listener(move |v, _, w, cx| v.act(Action::Tab(i), w, cx))),
            );
        }
        let body = if self.page == 0 {
            self.home(w, cx)
        } else {
            self.settings(cx).mt(px(36.))
        };
        col()
            .size_full()
            .font_family("Onest")
            .bg(gradient(0x18181c, 0x101012))
            .text_color(rgb(TEXT))
            .items_center()
            .p(px(26.))
            .gap_3()
            .child(head)
            .child(
                col()
                    .id(("body", self.page))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_center()
                    .overflow_y_scroll()
                    .when(self.page == 0, |d| d.justify_center())
                    .child(
                        body.opacity(0.3 + 0.7 * t)
                            .relative()
                            .left(px((1. - t) * 28. * (self.page as f32 - self.prev).signum())),
                    ),
            )
            .child(
                label(
                    if self.notice.is_empty() && self.page == 0 && !self.cfg.automatic {
                        "Автопереключение отключено. Нажмите стрелку для ручной правки".to_owned()
                    } else if self.notice.is_empty() && self.page == 0 {
                        "Нажмите слева, чтобы ввести текст, справа — чтобы скопировать результат"
                            .to_owned()
                    } else {
                        self.notice.clone()
                    },
                    13.,
                    LOW,
                )
                .h(px(20.)),
            )
            .child(dock)
    }
}
