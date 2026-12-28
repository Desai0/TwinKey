use gpui::*;
use std::borrow::Cow;
pub struct Assets;
impl AssetSource for Assets {
    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
    fn load(&self, name: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let path = match name {
            "sun" => {
                "M17 12a5 5 0 1 1-10 0a5 5 0 1 1 10 0M12 1.5V4m0 16v2.5M1.5 12H4m16 0h2.5M4.6 4.6l1.8 1.8m11.2 11.2 1.8 1.8m-14.8 0 1.8-1.8M17.6 6.4l1.8-1.8"
            }
            "moon" => "M21.5 13.7A9.6 9.6 0 0 1 10.3 2.5A9.6 9.6 0 1 0 21.5 13.7Z",
            "refresh" => "M20 5V11H14 M20 11A8 8 0 1 0 18.5 17",
            "dial" => {
                "M21.5 12a9.5 9.5 0 1 1-19 0a9.5 9.5 0 1 1 19 0M12 14a2 2 0 1 0 0-4a2 2 0 1 0 0 4M13.5 10.5 17 7"
            }
            "edit" => "M4 16 16.5 3.5q1-1 2 0l2 2q1 1 0 2L8 20l-5 1ZM14 6l4 4",
            "type" => "M2 18 7 5l5 13M4 14h6m5-4q7-2 7 2v6m0-5q-7-1-7 3q0 4 7 1",
            "dots" => "M6 4h.3M17.7 4h.3M18 8H6v12h12M6 14h10",
            "spell" => "M2 17 7 4l5 13M4 13h6m3 4 3 3 6-7",
            "return" => "M20 5v8q0 2-2 2H4l5-5M4 15l5 5",
            "erase" => "M2 12l6-8h14v16H8ZM12 9l6 6M18 9l-6 6",
            "up" => "M12 3 2 13h6v7h8v-7h6Z",
            "space" => "M3 11v4h18v-4",
            "gear" => {
                "M10 2h4l.5 3 2 .8 2.7-1.6 2 3.5-2 2.1v4.4l2 2.1-2 3.5-2.7-1.6-2 .8-.5 3h-4l-.5-3-2-.8-2.7 1.6-2-3.5 2-2.1V9.8l-2-2.1 2-3.5 2.7 1.6 2-.8ZM15.5 12a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0"
            }
            "chevron" => "M6 9l6 6 6-6",
            "mark" => "M4 8H20L16 4 M20 16H4L8 20",
            "swap" => "M3 8h17l-5-5M21 16H4l5 5",
            "keyboard" => {
                "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2 M6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15.5h8"
            }
            "tune" => {
                "M3 7h3m6 0h9M3 17h9m6 0h3M6 7a3 3 0 1 0 6 0a3 3 0 1 0-6 0M12 17a3 3 0 1 0 6 0a3 3 0 1 0-6 0"
            }
            "book" => "M12 6Q8 3 2 5v14q6-2 10 1q4-3 10-1V5q-6-2-10 1v14",
            "apps" => "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
            "system" => "M2 5h20v13H2zM8 21h8M12 18v3",
            "copy" => "M9 9h11v12H9zM15 5V3H4v12h2",
            "arrow" => "M4 12h16m-7-7 7 7-7 7",
            "close" => "M5 5l14 14M5 19 19 5",
            "min" => "M5 12h14",
            "zoom" => "M5 5h14v14H5z",
            "lock" => "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3M12 14v3",
            "check" => "M4 12l5 5L20 6",
            _ => return Ok(None),
        };
        Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" fill="none" stroke="white" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#, if name == "mark" { 2.4 } else { 1.7 }).into_bytes())))
    }
}
pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .text_color(rgb(color))
        .flex_none()
}
