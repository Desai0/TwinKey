#![cfg_attr(windows, windows_subsystem = "windows")]
mod view;
use gpui::*;
use gpui_component::{Root, Theme, ThemeMode};
fn main() {
    Application::new().run(|cx| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let _ = cx.text_system().add_fonts(vec![
            std::borrow::Cow::Borrowed(include_bytes!("../../assets/Onest-430.ttf")),
            std::borrow::Cow::Borrowed(include_bytes!("../../assets/Onest-610.ttf")),
        ]);
        let bounds = Bounds::centered(None, size(px(920.), px(632.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(858.), px(600.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("TwinKey · GPUI".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |w, cx| {
                let view = cx.new(|cx| view::View::new(w, cx));
                cx.new(|cx| Root::new(view, w, cx))
            },
        )
        .unwrap();
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
