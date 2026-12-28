//! Draw the real views with in-memory settings and no platform listeners.
use eframe::{App, egui::*};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::mpsc::channel,
};
use twinkey::{config::Settings, engine::Rules, runtime::Runtime};
#[path = "../src/ui/mod.rs"]
mod ui;
const ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon128.rgba"));
mod tray {
    pub struct Tray {
        pub commands: std::sync::mpsc::Receiver<String>,
    }
    impl Tray {
        pub fn sync(&self, _: &twinkey::config::Settings) {}
    }
    pub fn show(_: &eframe::egui::Context) {}
}
// Replay only egui events into the isolated app. No system input is sent.
// cargo run --release --example gallery -- 904 622 1
fn pointer(frame: usize, events: &mut Vec<Event>) -> Pos2 {
    let timeline = [
        (0, 460., 645.),
        (45, 115., 377.),
        (92, 336., 158.),
        (174, 518., 482.),
        (214, 518., 482.),
        (260, 306., 568.),
        (322, 428., 568.),
        (380, 572., 568.),
        (438, 718., 568.),
        (498, 188., 568.),
        (549, 114., 378.),
        (601, 200., 644.),
    ];
    let mut pos = Pos2::ZERO;
    for &(at, x, y) in &timeline {
        let target = pos2(x, y);
        if frame < at {
            let u = (1. - (at - frame) as f32 / 26.).max(0.);
            pos = pos.lerp(target, u * u * (3. - 2. * u));
            break;
        }
        pos = target;
        if at > 0 && at < 601 && (frame == at || frame == at + 6) {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: frame == at,
                modifiers: Default::default(),
            });
        }
    }
    events.insert(0, Event::PointerMoved(pos));
    if let Some(ch) = match frame {
        109 => Some("В"),
        118 => Some("О"),
        126 => Some("т"),
        _ => None,
    } {
        events.push(Event::Text(ch.into()));
    }
    pos
}

fn cursor(ctx: &Context, pos: Pos2) {
    let paint = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("cursor")));
    let points = [
        (0., 0.),
        (0., 17.),
        (4., 13.),
        (8., 20.),
        (11., 18.),
        (7., 11.),
        (14., 11.),
        (0., 0.),
    ]
    .map(|(x, y)| pos + vec2(x, y));
    let fill = Color32::WHITE;
    for tri in [[0, 1, 2], [0, 2, 5], [0, 5, 6], [2, 3, 4], [2, 4, 5]] {
        paint.add(Shape::convex_polygon(
            tri.map(|n| points[n]).to_vec(),
            fill,
            Stroke::NONE,
        ));
    }
    paint.add(Shape::line(
        points.to_vec(),
        Stroke::new(1.3, Color32::BLACK),
    ));
}

fn main() {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .map(|v| v.parse::<usize>().unwrap())
        .collect();
    let w = args.first().copied().unwrap_or(904);
    let h = args.get(1).copied().unwrap_or(622);
    let ctx = Context::default();
    let dir = tempfile::tempdir().unwrap();
    let rules = Rules::bundled();
    let cfg = Settings::default();
    let rt = Runtime::new(cfg, rules.clone(), || {});
    let (_, rx) = channel();
    let mut app = ui::App::new(
        ctx.clone(),
        rt.clone(),
        rules,
        dir.path().to_owned(),
        tray::Tray { commands: rx },
        false,
    );
    let mut renderer = EguiSoftwareRender::new(ColorFieldOrder::Rgba);
    let mut frame = eframe::Frame::_new_kittest();
    let mut buffer = vec![[0u8; 4]; w * h];
    std::fs::create_dir_all("target/gallery").unwrap();
    let movie = args.get(2) == Some(&1);
    let mut encoder = movie.then(|| {
        assert_eq!((w, h), (904, 622));
        std::fs::create_dir_all("dist").unwrap();
        Command::new("rtk")
            .args([
                "proxy",
                "ffmpeg",
                "-v",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s:v",
                "904x622",
                "-r",
                "60",
                "-i",
                "pipe:0",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-crf",
                "15",
                "-preset",
                "fast",
                "-movflags",
                "+faststart",
                "-an",
                "-y",
                "dist/TwinKey-0.3-motion.mp4",
            ])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap()
    });
    for i in 0..if movie { 620 } else { 9 } {
        if i == 5 && !movie {
            rt.update(|s| s.enabled = true);
            rt.ready();
        }
        if i == 6 {
            rt.update(|cfg| {
                cfg.words.extend(["спб", "имхо", "чатик"].map(String::from));
                cfg.replacements.insert("дд".into(), "Добрый день!".into());
                cfg.apps
                    .insert("notepad.exe".into(), twinkey::config::Mode::Allow);
                cfg.apps.insert(
                    "long-example-application-with-a-long-file-name.exe".into(),
                    twinkey::config::Mode::Manual,
                );
            });
        }
        if !movie {
            app.page = i % 5;
        }
        for _frame in 0..if movie { 1 } else { 4 } {
            let mut events = vec![];
            let cursor_at = movie.then(|| pointer(i, &mut events));
            let out = ctx.run(
                RawInput {
                    time: Some(if movie {
                        i as f64 / 60. + 1.
                    } else {
                        i as f64 + _frame as f64 * 0.25
                    }),
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32))),
                    ..Default::default()
                },
                |ctx| {
                    app.update(ctx, &mut frame);
                    if let Some(pos) = cursor_at {
                        cursor(ctx, pos);
                    }
                },
            );
            let p = ctx.tessellate(out.shapes, out.pixels_per_point);
            renderer.render(
                &mut BufferMutRef::new(&mut buffer, w, h),
                &p,
                &out.textures_delta,
                out.pixels_per_point,
            );
        }
        let name = if let Some(child) = encoder.as_mut() {
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(buffer.as_flattened())
                .unwrap();
            if !matches!(i, 59 | 145 | 194 | 247 | 270 | 352 | 529) {
                continue;
            }
            format!("mov{i}")
        } else {
            format!("{w}-{i}")
        };
        let file = std::fs::File::create(format!("target/gallery/{name}.png")).unwrap();
        let mut enc = png::Encoder::new(file, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(buffer.as_flattened())
            .unwrap();
    }
    if let Some(mut encoder) = encoder {
        drop(encoder.stdin.take());
        assert!(encoder.wait().unwrap().success());
    }
}
