use super::style::*;
use eframe::egui::*;

pub fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let c = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k.clamp(0., 1.)) as u8;
    Color32::from_rgb(c(a.r(), b.r()), c(a.g(), b.g()), c(a.b(), b.b()))
}
pub fn arrows(p: &Painter, c: Pos2, color: Color32, scale: f32) {
    let stroke = Stroke::new(1.75 * scale, color);
    for sign in [1., -1.] {
        let f = |x, y| c + vec2(x, y) * sign * scale;
        p.line_segment([f(-8., -3.5), f(8., -3.5)], stroke);
        p.add(Shape::line(
            vec![f(4., -7.5), f(8., -3.5), f(4., 0.5)],
            stroke,
        ));
    }
}

pub fn icon(p: &Painter, c: Pos2, idx: usize, color: Color32) {
    let s = Stroke::new(1.6, color);
    let path = |a: &[(f32, f32)]| {
        p.add(Shape::line(
            a.iter().map(|(x, y)| c + vec2(*x, *y)).collect(),
            s,
        ));
    };
    let rect = |w, h| Rect::from_center_size(c, vec2(w, h));
    match idx {
        0 => {
            for x in [-5., 5.] {
                for y in [-5., 5.] {
                    p.rect_stroke(
                        Rect::from_center_size(c + vec2(x, y), vec2(7., 7.)),
                        2,
                        s,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        1 => {
            p.rect_stroke(rect(20., 15.), 3, s, StrokeKind::Middle);
            for x in [-6., -2., 2., 6.] {
                for y in [-3., 0.] {
                    p.circle_filled(c + vec2(x, y), 0.9, color);
                }
            }
            path(&[(-4., 3.5), (4., 3.5)]);
        }
        2 => {
            path(&[
                (-9., 7.),
                (-9., -7.),
                (-4., -8.),
                (0., -6.),
                (4., -8.),
                (9., -7.),
                (9., 7.),
                (4., 6.),
                (0., 8.),
                (-4., 6.),
                (-9., 7.),
            ]);
            path(&[(0., -6.), (0., 8.)]);
        }
        3 => {
            p.rect_stroke(rect(18., 16.), 3, s, StrokeKind::Middle);
            path(&[(-9., -3.), (9., -3.)]);
            for x in [-6., -3.] {
                p.circle_filled(c + vec2(x, -5.5), 0.8, color);
            }
        }
        4 => {
            for (y, x) in [(-5., 3.), (5., -3.)] {
                p.line_segment([c + vec2(-9., y), c + vec2(x - 3., y)], s);
                p.line_segment([c + vec2(x + 3., y), c + vec2(9., y)], s);
                p.circle_stroke(c + vec2(x, y), 3., s);
            }
        }
        5 => arrows(p, c, color, 1.),
        6 => {
            p.text(c, Align2::CENTER_CENTER, "Aa", bold(16.), color);
        }
        7 => {
            p.text(c, Align2::CENTER_CENTER, "Ё", bold(18.), color);
        }
        8 => {
            path(&[(-9., -3.), (-5., -8.), (-1., -3.)]);
            path(&[(-5., -8.), (-5., 6.)]);
            path(&[(0., 2.), (3., 5.), (10., -3.)]);
        }
        9 => {
            path(&[
                (1., -5.),
                (1., -8.),
                (-8., -8.),
                (-8., 8.),
                (1., 8.),
                (1., 5.),
            ]);
            path(&[(-2., 0.), (10., 0.)]);
            path(&[(5., -4.), (10., 0.), (5., 4.)]);
        }
        10 => {
            p.rect_stroke(
                rect(12., 13.).translate(vec2(2., 2.)),
                2,
                s,
                StrokeKind::Middle,
            );
            path(&[(3., -7.), (3., -9.), (-8., -9.), (-8., 4.), (-6., 4.)]);
        }
        11 => {
            path(&[(-7., 0.), (-2., 5.), (7., -5.)]);
        }
        15 => {
            p.circle_stroke(c, 7.8, s);
            p.circle_stroke(c, 2.7, s);
            for j in 0..8 {
                let v = Vec2::angled(j as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + v * 7., c + v * 9.5], Stroke::new(2.4, color));
            }
        }
        _ => {}
    }
}

pub fn keycap(p: &Painter, c: Pos2, text: &str) {
    let r = Rect::from_center_size(c, vec2(50., 28.));
    super::deck::cap(p, r, 0., 0., false);
    p.text(c, Align2::CENTER_CENTER, text, bold(13.), INK);
}
pub fn empty(ui: &mut Ui, dictionary: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.), Sense::hover());
    let p = ui.painter();
    let c = r.center();
    let f = Rect::from_center_size(c, vec2(52., 43.));
    super::deck::cap(p, f, 0., 0., false);
    icon(p, c, if dictionary { 2 } else { 3 }, ACCENT);
}
