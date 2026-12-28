use eframe::egui::*;

#[derive(Clone, Copy)]
struct Track {
    from: f32,
    to: f32,
    at: f64,
}
fn bezier(v: f32, a: f32, b: f32) -> f32 {
    let u = 1. - v;
    3. * u * u * v * a + 3. * u * v * v * b + v * v * v
}
fn out(t: f32) -> f32 {
    if t <= 0. || t >= 1. {
        return t.clamp(0., 1.);
    }
    let (mut l, mut r) = (0., 1.);
    for _ in 0..11 {
        let v = (l + r) / 2.;
        if bezier(v, 0.23, 0.32) < t {
            l = v;
        } else {
            r = v;
        }
    }
    bezier((l + r) * 0.5, 1., 1.)
}

pub fn reduced(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(Id::new("low-motion")).unwrap_or_default())
}
pub fn preference(ctx: &Context, reduce: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("low-motion"), reduce));
}
pub fn blend(ctx: &Context, id: Id, goal: f32, duration: f32) -> f32 {
    let t = ctx.input(|i| i.time);
    let snap = reduced(ctx)
        || ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, Event::Key { pressed: true, .. }))
        });
    let (value, busy) = ctx.data_mut(|d| {
        let tr = d.get_temp_mut_or_insert_with(id, || Track {
            from: goal,
            to: goal,
            at: t,
        });
        if snap {
            tr.from = goal;
            tr.to = goal;
        }
        let dt = (t - tr.at) as f32 / duration;
        let x = tr.from
            + (tr.to - tr.from)
                * if id == Id::new("alphabet") {
                    let t = dt.clamp(0., 1.);
                    t * t * (3. - 2. * t)
                } else {
                    out(dt)
                };
        if goal != tr.to {
            *tr = Track {
                from: x,
                to: goal,
                at: t,
            };
        }
        (x, tr.from != tr.to && t - tr.at < duration as f64)
    });
    if busy {
        ctx.request_repaint();
    }
    value
}
pub fn hover(ui: &Ui, res: &Response) -> f32 {
    let hovered = res.hovered() && ui.input(|i| !i.any_touches());
    blend(ui.ctx(), res.id.with("hover"), hovered as u8 as f32, 0.13)
}
pub fn pressure(ui: &Ui, res: &Response) -> f32 {
    blend(
        ui.ctx(),
        res.id.with("press"),
        res.is_pointer_button_down_on() as u8 as f32,
        0.10,
    )
}
#[derive(Default)]
pub struct View {
    last: usize,
    direction: f32,
    start: Option<f64>,
}
impl View {
    pub fn transition(&mut self, ctx: &Context, page: usize) -> (f32, f32) {
        let now = ctx.input(|i| i.time);
        if page != self.last {
            self.direction = if self.last < page { 1. } else { -1. };
            self.last = page;
            self.start = Some(
                if ctx.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e, Event::Key { pressed: true, .. }))
                }) {
                    now - 1.
                } else {
                    now
                },
            );
        }
        let elapsed = (now - *self.start.get_or_insert(now)) as f32;
        let t = if reduced(ctx) {
            1.
        } else {
            out(elapsed / 0.26)
        };
        if t < 1. {
            ctx.request_repaint();
        }
        ((1. - t) * self.direction * 36., 0.22 + 0.78 * t)
    }
}
