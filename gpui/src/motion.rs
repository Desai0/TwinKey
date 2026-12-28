use std::time::Instant;

/// Analytic critical damping. Sampling uses elapsed time, so a dropped
/// frame or a different display refresh rate doesn't change the trajectory.
pub struct Spring {
    start: Instant,
    origin: f32,
    velocity: f32,
    target: f32,
    omega: f32,
}

impl Spring {
    pub fn new(value: f32, response: f32) -> Self {
        Self {
            start: Instant::now(),
            origin: value,
            velocity: 0.,
            target: value,
            omega: std::f32::consts::TAU / response,
        }
    }

    fn sample(&self, now: Instant) -> (f32, f32) {
        let t = now.duration_since(self.start).as_secs_f32();
        let offset = self.origin - self.target;
        let slope = self.velocity + self.omega * offset;
        let decay = (-self.omega * t).exp();
        let distance = (offset + slope * t) * decay;
        let speed = slope * decay - self.omega * distance;
        if distance.abs() < 0.001 && speed.abs() < 0.04 {
            (self.target, 0.)
        } else {
            (self.target + distance, speed)
        }
    }

    pub fn aim(&mut self, target: f32, reduced: bool) {
        let now = Instant::now();
        (self.origin, self.velocity) = if reduced {
            (target, 0.)
        } else {
            self.sample(now)
        };
        self.start = now;
        self.target = target;
    }

    pub fn position(&self) -> f32 {
        self.sample(Instant::now()).0
    }

    pub fn moving(&self) -> bool {
        self.sample(Instant::now()) != (self.target, 0.)
    }
}

/// A single reflection travels along the exposed sections of the metal loop.
/// Coordinates are in the original artwork's 1536 × 1024 space.
pub fn reflection(seconds: f32) -> impl gpui::IntoElement {
    use gpui::{prelude::*, *};
    const UPPER: [(f32, f32); 11] = [
        (692., 177.),
        (803., 136.),
        (919., 101.),
        (1035., 74.),
        (1154., 58.),
        (1274., 59.),
        (1388., 85.),
        (1462., 153.),
        (1466., 250.),
        (1424., 337.),
        (1376., 405.),
    ];
    const LOWER: [(f32, f32); 11] = [
        (842., 832.),
        (732., 874.),
        (621., 906.),
        (508., 930.),
        (393., 943.),
        (278., 938.),
        (170., 910.),
        (86., 844.),
        (71., 750.),
        (105., 665.),
        (152., 601.),
    ];
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let scale = f32::from(bounds.size.width) / 1536.;
            let rect = |x: f32, y: f32, r: f32| {
                Bounds::new(
                    bounds.origin + point(px(x * scale - r), px(y * scale - r)),
                    size(px(2. * r), px(2. * r)),
                )
            };
            for (arc, offset) in [(&UPPER, 0.), (&LOWER, 0.51)] {
                let time = (seconds - offset) / 0.48;
                if !(0. ..=1.28).contains(&time) {
                    continue;
                }
                for i in (0..=48).rev() {
                    let t = time - i as f32 * 0.0055;
                    if !(0. ..1.).contains(&t) {
                        continue;
                    }
                    let phase = t * (arc.len() - 1) as f32;
                    let k = phase as usize;
                    let u = phase.fract();
                    let (x0, y0) = arc[k];
                    let (x1, y1) = arc[k + 1];
                    let x = x0 + u * (x1 - x0);
                    let y = y0 + u * (y1 - y0);
                    let alpha = (t.min(1. - t) * 9.).min(1.) * (1. - i as f32 / 49.);
                    let spot = rect(x, y, 1. + 2. * alpha);
                    if i == 0 {
                        for (radius, blur, color) in [(13., 18., 0x397dffff), (5., 8., 0x7aeaffff)]
                        {
                            w.paint_shadows(
                                rect(x, y, radius),
                                px(radius).into(),
                                &[BoxShadow {
                                    color: Hsla::from(rgba(color)).opacity(alpha),
                                    blur_radius: px(blur),
                                    offset: point(px(0.), px(0.)),
                                    spread_radius: px(0.),
                                }],
                            );
                        }
                    }
                    let light = if i < 6 { 0xffffff } else { 0x75dfff };
                    w.paint_quad(
                        fill(spot, Hsla::from(rgb(light)).opacity(alpha)).corner_radii(px(4.)),
                    );
                }
            }
        },
    )
    .absolute()
    .inset_0()
}
