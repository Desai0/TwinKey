use eframe::egui::{Context, ViewportCommand};
use std::sync::mpsc::{Receiver, channel};
use std::{path::Path, time::Duration};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use twinkey::config::Settings;

/// Wake the root window directly. A hidden Win32 window may never receive
/// the redraw that egui needs to process its queued Visible(true) command.
#[derive(Clone, Copy)]
pub struct WindowWake {
    #[cfg(windows)]
    handle: isize,
}

impl WindowWake {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let handle = match _cc.window_handle().map(|w| w.as_raw()) {
                Ok(RawWindowHandle::Win32(w)) => w.hwnd.get(),
                _ => 0,
            };
            Self { handle }
        }
        #[cfg(not(windows))]
        Self {}
    }

    pub fn request(self, ctx: &Context, open: bool) {
        #[cfg(windows)]
        if self.handle != 0 {
            use windows::Win32::{
                Foundation::{HWND, LPARAM, WPARAM},
                UI::WindowsAndMessaging::{
                    GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE,
                    SW_SHOW, ShowWindowAsync, WM_PAINT,
                },
            };
            let hwnd = HWND(self.handle as _);
            // Tray callbacks and the second-instance watcher may run off
            // the UI thread. Only queue work for our own still-live window.
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid == std::process::id() {
                    let hidden = !IsWindowVisible(hwnd).as_bool();
                    let minimized = IsIconic(hwnd).as_bool();
                    if open && (hidden || minimized) {
                        let _ = ShowWindowAsync(hwnd, if minimized { SW_RESTORE } else { SW_SHOW });
                    }
                    if hidden || minimized {
                        let _ = PostMessageW(Some(hwnd), WM_PAINT, WPARAM(0), LPARAM(0));
                    }
                }
            }
        }
        if open {
            show(ctx);
        } else {
            ctx.request_repaint();
        }
    }
}

pub struct Tray {
    icon: TrayIcon,
    power: CheckMenuItem,
    auto: CheckMenuItem,
    pub commands: Receiver<String>,
}
pub fn show(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}

impl Tray {
    pub fn new(
        ctx: &Context,
        dir: &Path,
        window: WindowWake,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let menu = Menu::new();
        let open = MenuItem::with_id("open", "Открыть TwinKey", true, None);
        let power = CheckMenuItem::with_id("power", "TwinKey включён", true, false, None);
        let auto = CheckMenuItem::with_id("auto", "Автопереключение", true, false, None);
        let words = MenuItem::with_id("words", "Словарь и исключения", true, None);
        let quit = MenuItem::with_id("quit", "Выйти из TwinKey", true, None);
        menu.append_items(&[
            &open,
            &PredefinedMenuItem::separator(),
            &power,
            &auto,
            &words,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .with_icon(tray_image(false)?)
            .with_tooltip("TwinKey")
            .build()?;
        let (send, commands) = channel();
        let emit = {
            let ctx = ctx.clone();
            move |m: &str| {
                if send.send(m.to_owned()).is_ok() {
                    window.request(&ctx, matches!(m, "open" | "words"));
                }
            }
        };
        let open = emit.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| emit(&event.id.0)));
        let click = open.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if cfg!(windows)
                && matches!(
                    event,
                    TrayIconEvent::Click {
                        button: tray_icon::MouseButton::Left,
                        button_state: tray_icon::MouseButtonState::Up,
                        ..
                    }
                )
            {
                click("open");
            }
        }));
        let flag = dir.join("reopen");
        std::thread::Builder::new()
            .name("twinkey-instance".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(650));
                    if flag.exists() && std::fs::remove_file(&flag).is_ok() {
                        open("open");
                    }
                }
            })?;
        Ok(Self {
            icon,
            power,
            auto,
            commands,
        })
    }

    pub fn sync(&self, cfg: &Settings) {
        self.power.set_checked(cfg.enabled);
        self.auto.set_enabled(cfg.enabled);
        self.auto.set_checked(cfg.automatic);
        let text = match (cfg.enabled, cfg.automatic) {
            (false, _) => "TwinKey • На паузе",
            (true, true) => "TwinKey • Автоматически",
            _ => "TwinKey • Вручную",
        };
        let _ = self.icon.set_tooltip(Some(text));
        if let Ok(icon) = tray_image(cfg.enabled) {
            let _ = self.icon.set_icon(Some(icon));
        }
    }
}
fn tray_image(enabled: bool) -> Result<Icon, tray_icon::BadIcon> {
    let mut px = include_bytes!(concat!(env!("OUT_DIR"), "/icon32.rgba")).to_vec();
    if !enabled {
        for p in px.chunks_exact_mut(4) {
            let gray = ((u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2])) / 3) as u8;
            p[..3].fill(gray);
        }
    }
    Icon::from_rgba(px, 32, 32)
}
