#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod tray;
mod ui;
use eframe::egui;
use std::fs::OpenOptions;
use twinkey::{config, engine::Rules, platform, runtime::Runtime};

const ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon128.rgba"));

fn main() {
    if let Err(e) = launch() {
        let _ = rfd::MessageDialog::new()
            .set_title("TwinKey")
            .set_description(format!("Не удалось открыть приложение.\n{e}"))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let dir = config::directory()?;
    let instance = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("app.lock"))?;
    let background = std::env::args_os().any(|arg| arg == "--background");
    match fs2::FileExt::try_lock_exclusive(&instance) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.raw_os_error() == Some(33) => {
            if !background {
                std::fs::write(dir.join("reopen"), [])?;
            }
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    }
    let settings = config::read_settings(&dir)?;
    let rules = Rules::load(&dir);
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TwinKey")
            .with_decorations(false)
            .with_inner_size([1032., 670.])
            .with_min_inner_size([930., 580.])
            .with_icon(egui::IconData {
                width: 128,
                height: 128,
                rgba: ICON.to_vec(),
            }),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "TwinKey",
        native,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let window = tray::WindowWake::new(cc);
            let wake = ctx.clone();
            let rt = Runtime::new(settings, rules.clone(), move || {
                window.request(&wake, false)
            });
            let tray = tray::Tray::new(&ctx, &dir, window)?;
            let app = ui::App::new(ctx, rt.clone(), rules, dir, tray, background);
            if let Err(e) = platform::start(rt.clone()) {
                rt.problem(&e);
            }
            Ok(Box::new(app))
        }),
    )?;
    drop(instance);
    Ok(())
}
