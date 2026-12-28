#![cfg_attr(windows, windows_subsystem = "windows")]
mod view;
use gpui::*;
use gpui_component::{Root, Theme, ThemeMode};
mod icons;
mod service;
mod tray;
use std::fs::OpenOptions;
use twinkey::config;

fn main() {
    if let Err(e) = launch() {
        rfd::MessageDialog::new()
            .set_title("TwinKey")
            .set_description(format!("Ошибка запуска. {e}"))
            .show();
    }
}

fn launch() -> Result<()> {
    let preview = std::env::args_os().any(|a| a == "--preview-ui");
    let temp = preview.then(tempfile::tempdir).transpose()?;
    let dir = if let Some(temp) = &temp {
        temp.path().to_owned()
    } else {
        config::directory()?
    };
    let background = !preview && std::env::args_os().any(|a| a == "--background");
    let instance = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("app.lock"))?;
    if let Err(e) = fs2::FileExt::try_lock_exclusive(&instance) {
        if e.kind() == std::io::ErrorKind::WouldBlock || e.raw_os_error() == Some(33) {
            if !background {
                std::fs::write(dir.join("reopen"), [])?;
            }
            return Ok(());
        }
        return Err(e.into());
    }
    let mut cfg = config::read_settings(&dir)?;
    if preview {
        cfg.enabled = true;
    }
    Application::new()
        .with_assets(icons::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Light, None, cx);
            let _ = cx.text_system().add_fonts(vec![
                std::borrow::Cow::Borrowed(include_bytes!("../../assets/Onest-430.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../../assets/Onest-610.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../../assets/Onest-720.ttf")),
            ]);
            let (service, rx) = service::Service::new(dir, cfg, preview);
            let hide = service.can_hide();
            let show = !background || !hide;
            let bounds = Bounds::centered(None, size(px(1010.), px(704.)), cx);
            let open = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(972.), px(610.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some(
                            if preview {
                                "TwinKey · GPUI"
                            } else {
                                "TwinKey"
                            }
                            .into(),
                        ),
                        appears_transparent: cfg!(windows),
                        ..Default::default()
                    }),
                    focus: show,
                    show,
                    ..Default::default()
                },
                move |w, cx| {
                    if hide {
                        w.on_window_should_close(cx, |w, cx| {
                            visibility(w, cx, false);
                            false
                        });
                    }
                    let view = cx.new(|cx| view::View::new(service, rx, w, cx));
                    cx.new(|cx| Root::new(view, w, cx))
                },
            );
            if let Err(e) = open {
                rfd::MessageDialog::new()
                    .set_title("TwinKey")
                    .set_description(format!("Не удалось открыть окно. {e}"))
                    .show();
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            if show {
                cx.activate(true);
            }
        });
    drop(instance);
    Ok(())
}

pub fn visibility(w: &mut Window, cx: &mut App, show: bool) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{IsIconic, SW_HIDE, SW_RESTORE, SW_SHOW, ShowWindowAsync},
        };
        if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) {
            let hwnd = HWND(h.hwnd.get() as _);
            unsafe {
                let _ = ShowWindowAsync(
                    hwnd,
                    if !show {
                        SW_HIDE
                    } else if IsIconic(hwnd).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_SHOW
                    },
                );
            }
        }
    }
    #[cfg(target_os = "macos")]
    if !show {
        cx.hide();
    }
    if show {
        cx.activate(true);
        w.activate_window();
        w.refresh();
    }
}
