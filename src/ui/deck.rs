use super::*;
use art::mix;
use shell::hit;
use twinkey::{engine::manual, platform::Layout as Language};

#[derive(Default)]
pub struct Keyboard {
    russian: bool,
    shift: bool,
    demo: bool,
    tapped: Option<(usize, f64)>,
}

fn plate(p: &Painter, r: Rect, radius: f32, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    let half = r.size() * 0.5;
    m.colored_vertex(r.center(), mix(top, bottom, 0.5));
    let radius = radius.min(half.y);
    for (i, (x, y)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)]
        .into_iter()
        .enumerate()
    {
        let corner = vec2(x * (half.x - radius), y * (half.y - radius));
        for n in 0..=7 {
            let d = Vec2::angled((i as f32 + n as f32 / 7.) * std::f32::consts::FRAC_PI_2);
            let v = corner + radius * d;
            let col = mix(top, bottom, 0.5 + v.y / r.height());
            m.colored_vertex(r.center() + v, col);
            m.colored_vertex(
                r.center() + v + d / p.pixels_per_point(),
                Color32::TRANSPARENT,
            );
        }
    }
    for i in 0..32 {
        let a = i * 2 + 1;
        let b = (i + 1) % 32 * 2 + 1;
        m.add_triangle(0, a, b);
        m.add_triangle(a, b, a + 1);
        m.add_triangle(b, b + 1, a + 1);
    }
    p.add(m);
}

pub fn cap(p: &Painter, r: Rect, down: f32, light: f32, accent: bool) {
    let rgb = Color32::from_rgb;
    let n = (r.height() / 48.).clamp(0.65, 1.35);
    let radius = 8. * n;
    let depth = 4.5 * n;
    let rr = r.translate(vec2(0., down * depth * 0.86));
    let edge = r.translate(vec2(0., depth));
    let face = |normal, orange| if accent { orange } else { normal };
    p.rect_filled(
        edge.translate(vec2(0., 2.)).expand(1.),
        radius as u8 + 1,
        Color32::from_black_alpha(155),
    );
    plate(
        p,
        edge,
        radius,
        face(rgb(49, 49, 52), rgb(255, 131, 49)),
        face(rgb(24, 24, 27), rgb(173, 63, 12)),
    );
    plate(
        p,
        rr,
        radius,
        face(rgb(117, 117, 121), rgb(255, 204, 127)),
        face(rgb(59, 59, 61), rgb(248, 118, 45)),
    );
    let lift = light.max(down * 0.5);
    let top = mix(
        face(rgb(74, 74, 78), rgb(255, 164, 92)),
        face(rgb(114, 113, 117), rgb(255, 194, 127)),
        lift,
    );
    let bottom = mix(
        face(rgb(53, 53, 56), rgb(247, 102, 24)),
        face(rgb(75, 74, 78), rgb(255, 123, 36)),
        lift,
    );
    plate(p, rr.shrink(1.2 * n), radius - 1., top, bottom);
    if light > 0.01 && !accent {
        p.rect_stroke(
            rr,
            radius as u8,
            Stroke::new(1., ACCENT.gamma_multiply(light * 0.85)),
            StrokeKind::Inside,
        );
    }
}

const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,./";
const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбю.";
const ROWS: [&[usize]; 3] = [
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 33],
    &[34, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 35],
    &[36, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 37],
];
fn units(key: usize) -> f32 {
    match key {
        33 => 2.,
        34 => 1.35,
        35 => 1.65,
        36 => 1.85,
        37 => 2.15,
        _ => 1.,
    }
}
fn key_name(k: usize, ru: bool, shift: bool) -> String {
    let normal = if ru { RU } else { EN };
    match k {
        33 => "Удалить".into(),
        34 => "Shift".into(),
        35 => "Применить исправление".into(),
        36 => "Сменить раскладку примера".into(),
        37 => "Пробел".into(),
        _ if shift => if ru {
            "ЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ,"
        } else {
            "QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>?"
        }
        .chars()
        .nth(k)
        .unwrap()
        .to_string(),
        _ => normal.chars().nth(k).unwrap().to_string(),
    }
}

impl Keyboard {
    pub fn demo() -> Self {
        Self {
            demo: true,
            ..Default::default()
        }
    }
    fn press(&mut self, k: usize, text: &mut String, corrected: &str, t: f64) {
        self.tapped = Some((k, t));
        match k {
            33 => {
                text.pop();
                self.demo = false;
            }
            34 => self.shift = !self.shift,
            35 => {
                *text = corrected.into();
                self.demo = false;
            }
            36 => {
                self.russian = !self.russian;
            }
            _ => {
                if self.demo {
                    text.clear();
                    self.demo = false;
                }
                if text.chars().count() < 320 {
                    if k == 37 {
                        text.push(' ');
                    } else {
                        text.push_str(&key_name(k, self.russian, self.shift));
                    }
                }
                self.shift = false;
            }
        }
    }

    fn draw(
        &mut self,
        ui: &Ui,
        center: Pos2,
        pitch: f32,
        text: &mut String,
        corrected: &str,
    ) -> bool {
        let ctx = ui.ctx();
        let p = ui.painter();
        let now = ctx.input(|i| i.time);
        let reduced = motion::reduced(ctx);
        let f = pitch / 52.;
        let outer =
            Rect::from_center_size(center, vec2(14. * pitch + 22. * f, 3. * pitch + 24. * f));
        let base = outer.translate(vec2(0., 6. * f));
        for n in (1..=16).rev() {
            let v = n as f32;
            p.rect_filled(
                base.expand2(vec2(v * 1.6, v)).translate(vec2(0., v * 0.85)),
                (20. + v) as u8,
                Color32::from_black_alpha((25. - 1.4 * v) as u8),
            );
        }
        let rgb = Color32::from_rgb;
        plate(p, base, 19. * f, rgb(51, 51, 54), rgb(23, 23, 25));
        plate(p, outer, 19. * f, rgb(118, 118, 123), rgb(65, 65, 68));
        plate(
            p,
            outer.shrink(1.2),
            18. * f,
            rgb(62, 62, 65),
            rgb(45, 45, 48),
        );
        plate(
            p,
            outer.shrink(7. * f),
            13. * f,
            rgb(10, 10, 11),
            rgb(25, 25, 27),
        );
        let wave = motion::blend(ctx, Id::new("alphabet"), self.russian as u8 as f32, 0.29);
        let mut pressed = None;
        for (row, keys) in ROWS.iter().enumerate() {
            let mut x = center.x - 7. * pitch;
            for &k in *keys {
                let width = pitch * units(k);
                let c = pos2(
                    x + width / 2.,
                    center.y + (row as f32 - 1.) * pitch - 2. * f,
                );
                x += width;
                let rect = Rect::from_center_size(c, vec2(width, pitch));
                let name = key_name(k, self.russian, self.shift);
                let res = hit(ui, rect.shrink(0.8), &name, Id::new(("key", k)));
                let hover = motion::hover(ui, &res);
                let mut down = motion::pressure(ui, &res);
                if let Some((id, time)) = self.tapped
                    && id == k
                {
                    let dt = (now - time) as f32;
                    if dt < 0.16 && !reduced {
                        down = down.max((1. - dt / 0.16).powi(2));
                        ctx.request_repaint();
                    }
                }
                if res.clicked() {
                    pressed = Some(k);
                }
                if k >= 33 {
                    res.on_hover_text(&name);
                }
                let phase = if reduced {
                    wave
                } else {
                    ((wave - 0.58 * ((c.x - outer.left()) / outer.width())) / 0.42).clamp(0., 1.)
                };
                let pulse = 4. * phase * (1. - phase);
                let active = k == 34 && self.shift;
                let light = if active { 1. } else { hover.max(pulse) };
                if reduced {
                    down = 0.;
                }
                let travel = down.max(pulse * 0.42);
                cap(p, rect.shrink2(vec2(2.6, 4.4) * f), travel, light, k == 35);
                let pt = c + vec2(0., travel * 3.5 * f);
                let ink = if k == 35 {
                    rgb(44, 23, 10)
                } else if active {
                    ACCENT
                } else {
                    mix(rgb(221, 220, 218), INK, light)
                };
                let stroke = Stroke::new(1.75 * f, ink);
                let path = |a: &[(f32, f32)]| {
                    p.add(Shape::line(
                        a.iter().map(|(x, y)| pt + vec2(*x, *y) * f).collect(),
                        stroke,
                    ));
                };
                match k {
                    33 => {
                        path(&[
                            (-11., 0.),
                            (-5., -7.),
                            (10., -7.),
                            (10., 7.),
                            (-5., 7.),
                            (-11., 0.),
                        ]);
                        path(&[(-1., -3.), (5., 3.)]);
                        path(&[(-1., 3.), (5., -3.)]);
                    }
                    34 => path(&[
                        (-5., 8.),
                        (-5., 0.),
                        (-10., 0.),
                        (0., -9.),
                        (10., 0.),
                        (5., 0.),
                        (5., 8.),
                        (-5., 8.),
                    ]),
                    35 => {
                        path(&[(11., -8.), (11., 3.), (-11., 3.)]);
                        path(&[(-4., -4.), (-11., 3.), (-4., 10.)]);
                    }
                    36 => {
                        art::arrows(p, pt - vec2(17. * f, 0.), ACCENT, 0.94 * f);
                        p.text(
                            pt + vec2(13. * f, 0.),
                            Align2::CENTER_CENTER,
                            if self.russian { "RU" } else { "EN" },
                            bold(14. * f),
                            INK,
                        );
                    }
                    37 => path(&[(-18., -3.), (-18., 3.), (18., 3.), (18., -3.)]),
                    _ => {
                        let label = key_name(k, phase >= 0.5, self.shift).to_uppercase();
                        let tiny = key_name(k, phase < 0.5, self.shift).to_uppercase();
                        let fade = if phase < 0.5 { phase } else { phase - 1. };
                        p.text(
                            pt + vec2(-4., -2. - fade * 13.) * f,
                            Align2::CENTER_CENTER,
                            label,
                            bold(17. * f),
                            mix(ink, ACCENT, pulse),
                        );
                        p.text(
                            pt + vec2(11., 10.) * f,
                            Align2::CENTER_CENTER,
                            tiny,
                            FontId::proportional(10.5 * f),
                            rgb(164, 163, 168),
                        );
                    }
                }
            }
        }
        if let Some(k) = pressed {
            self.press(k, text, corrected, now);
            ctx.request_repaint();
            true
        } else {
            false
        }
    }
}
fn toggle(ui: &Ui, r: Rect, label: &str, hint: &str, on: &mut bool) {
    let res = hit(ui, r, label, Id::new(("switch", label)));
    let h = motion::hover(ui, &res);
    let p = ui.painter();
    if res.on_hover_text(hint).clicked() {
        *on = !*on;
    }
    let v = motion::blend(ui.ctx(), Id::new(("v", label)), *on as u8 as f32, 0.19);
    let c = r.left_center() + vec2(23., 0.);
    let rail = Rect::from_center_size(c, vec2(34., 20.));
    p.rect_filled(rail, 11, mix(Color32::from_gray(60), ACCENT, v));
    p.circle_filled(c + vec2(-7. + 14. * v, 0.), 7., mix(MUTED, PAPER, v));
    p.text(
        c + vec2(27., 0.),
        Align2::LEFT_CENTER,
        label,
        bold(14.),
        mix(MUTED, INK, (v * 0.78 + h).min(1.)),
    );
}

impl App {
    pub(super) fn home(&mut self, ui: &mut Ui, cfg: &mut Settings, _: &Status) {
        let size = ui.available_size();
        if size.y < 315. {
            ScrollArea::vertical().id_salt("short-home").show(ui, |ui| {
                ui.set_min_height(338.);
                self.home_content(ui, cfg, ui.available_width(), 338.);
            });
        } else {
            self.home_content(ui, cfg, size.x, size.y);
        }
    }
    fn home_content(&mut self, ui: &mut Ui, cfg: &mut Settings, w: f32, h: f32) {
        let size = vec2(w, h);
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let center = r.center();
        let pitch = ((size.x - 52.) / 14.5).min(size.y * 0.124).min(60.);
        let y = r.top() + size.y * 0.154;
        let preview = Rect::from_min_max(
            r.min + vec2(18., 10.),
            pos2(r.right() - 18., r.top() + size.y * 0.30),
        );
        let p = ui.painter();
        p.rect_filled(preview, 20, Color32::from_rgb(34, 34, 39));
        p.rect_stroke(
            preview,
            20,
            Stroke::new(1., Color32::from_white_alpha(21)),
            StrokeKind::Inside,
        );
        let a = motion::blend(
            ui.ctx(),
            Id::new("preview-hot"),
            ui.rect_contains_pointer(preview) as u8 as f32,
            0.24,
        );
        p.rect_stroke(
            preview,
            20,
            Stroke::new(1., ACCENT.gamma_multiply(a * 0.55)),
            StrokeKind::Inside,
        );
        let mut full = self.preview.preview(&self.sample, cfg);
        let font = if self.sample.chars().count().max(full.chars().count()) > 13 {
            21.
        } else {
            (size.y * 0.091).clamp(30., 43.)
        };
        let room = size.x * 0.5 - 106.;
        let left = Rect::from_min_max(
            pos2(center.x - 45. - room, y - 28.),
            pos2(center.x - 45., y + 28.),
        );
        let p = ui.painter().clone();
        let mut area = ui.new_child(
            UiBuilder::new()
                .max_rect(left)
                .layout(Layout::right_to_left(Align::Center)),
        );
        let mut field = TextEdit::singleline(&mut self.sample)
            .frame(false)
            .char_limit(320)
            .margin(Margin::ZERO)
            .font(FontId::proportional(font))
            .desired_width(room)
            .horizontal_align(Align::Max)
            .text_color(Color32::from_rgb(149, 148, 151))
            .hint_text(muted("Наберите текст"))
            .show(&mut area);
        let editor = field.response;
        if self.keyboard.demo && (editor.clicked() || editor.gained_focus()) && !editor.changed() {
            field
                .state
                .cursor
                .set_char_range(Some(text::CCursorRange::two(
                    text::CCursor::new(0),
                    text::CCursor::new(self.sample.chars().count()),
                )));
            field.state.store(ui.ctx(), editor.id);
            ui.ctx().request_repaint();
        }
        if editor.changed() {
            full = self.preview.preview(&self.sample, cfg);
            if !motion::reduced(ui.ctx()) {
                // Visual feedback only for edits inside the demonstration field.
                if let Some(key) = ui.input(|i| {
                    i.events.iter().rev().find_map(|e| match e {
                        Event::Text(s) if s.chars().count() == 1 => {
                            let c = s.chars().next()?.to_lowercase().next()?;
                            if c == ' ' {
                                Some(37)
                            } else {
                                EN.chars()
                                    .position(|x| x == c)
                                    .or_else(|| RU.chars().position(|x| x == c))
                            }
                        }
                        Event::Key {
                            key: Key::Backspace,
                            pressed: true,
                            ..
                        } => Some(33),
                        _ => None,
                    })
                }) {
                    self.keyboard.tapped = Some((key, ui.input(|i| i.time)));
                }
            }
            ui.ctx().request_repaint();
            self.copied = None;
            self.keyboard.demo = false;
        }
        let manual_only = full == self.sample;
        let action = if manual_only && !self.sample.is_empty() {
            manual(
                &self.sample,
                if cfg.mac_keys {
                    Language::RuMac
                } else {
                    Language::Ru
                },
                Language::En,
            )
        } else {
            full.clone()
        };
        if editor.has_focus() || editor.hovered() {
            p.hline(
                left.x_range(),
                left.bottom() + 2.,
                Stroke::new(1., if editor.has_focus() { ACCENT } else { EDGE }),
            );
        }
        let a = pos2(center.x, y);
        let arrow = hit(
            ui,
            Rect::from_center_size(a, vec2(60., 48.)),
            "Применить замену",
            Id::new("apply"),
        );
        let x = motion::hover(ui, &arrow);
        let v = if motion::reduced(ui.ctx()) {
            0.
        } else {
            x * 4.
        };
        p.line_segment(
            [a + vec2(-18., 0.), a + vec2(18. + v, 0.)],
            Stroke::new(2., ACCENT),
        );
        p.add(Shape::line(
            vec![
                a + vec2(8. + v, -10.),
                a + vec2(18. + v, 0.),
                a + vec2(8. + v, 10.),
            ],
            Stroke::new(2., ACCENT),
        ));
        if arrow
            .on_hover_text(if manual_only {
                "Сменить раскладку вручную"
            } else {
                "Применить в примере"
            })
            .clicked()
            || (editor.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
        {
            self.sample = action.clone();
            ui.ctx().request_repaint();
            self.keyboard.demo = false;
            self.copied = None;
        }
        let out = a + vec2(45., 0.);
        let mut job = text::LayoutJob::simple(full.clone(), bold(font), ACCENT, room);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let g = p.layout_job(job);
        let rect = Rect::from_min_size(out - vec2(0., g.size().y / 2.), g.size());
        let copy = hit(
            ui,
            rect.expand2(vec2(8., 4.)),
            "Копировать",
            Id::new("copy-output"),
        );
        let h = motion::hover(ui, &copy);
        p.galley(rect.min, g, INK);
        let done = self
            .copied
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        if done || h > 0. {
            art::icon(
                &p,
                rect.right_center() + vec2(23., 0.),
                if done { 11 } else { 10 },
                if done {
                    ACCENT
                } else {
                    MUTED.gamma_multiply(h)
                },
            );
        }
        if copy.on_hover_text("Копировать результат").clicked() && !full.is_empty()
        {
            ui.ctx().copy_text(full.clone());
            self.copied = Some(Instant::now());
            ui.ctx().request_repaint_after(Duration::from_secs(2));
        }
        let hint = if self.sample.is_empty() {
            "Попробуйте набрать фразу"
        } else if manual_only {
            "Нет исправлений. Нажмите стрелку, чтобы сменить раскладку вручную"
        } else if !self.keyboard.demo {
            "Стрелка применяет правку, нажатие на результат копирует его"
        } else {
            "Нажмите на текст, чтобы проверить свою фразу"
        };
        p.text(
            a + vec2(0., font * 0.6 + 22.),
            Align2::CENTER_CENTER,
            hint,
            FontId::proportional(13.),
            MUTED,
        );
        let deck_center = pos2(center.x, r.top() + size.y * 0.571);
        if self
            .keyboard
            .draw(ui, deck_center, pitch, &mut self.sample, &action)
        {
            self.copied = None;
        }
        let width = (size.x - 52.).min(742.);
        p.hline(
            r.left() + 20. ..=r.right() - 20.,
            r.bottom() - size.y * 0.157,
            Stroke::new(1., Color32::from_white_alpha(28)),
        );
        let mut x = center.x - width * 0.5;
        let y = r.bottom() - size.y * 0.085;
        for (f, label, tip, value) in [
            (
                0.32,
                "Автопереключение",
                "Автоматическое исправление в других приложениях",
                &mut cfg.automatic,
            ),
            (
                0.24,
                "Опечатки",
                "Пропуски, повторы и перестановки букв",
                &mut cfg.typos,
            ),
            (
                0.22,
                "Регистр",
                "ВОт → Вот, пРИВЕТ → Привет",
                &mut cfg.capitals,
            ),
            (
                0.22,
                "Буква «ё»",
                "Восстанавливать «ё» в однозначных случаях",
                &mut cfg.yo,
            ),
        ] {
            let w = width * f;
            toggle(
                ui,
                Rect::from_center_size(pos2(x + w / 2., y), vec2(w, 42.)),
                label,
                tip,
                value,
            );
            x += w;
        }
    }
}
