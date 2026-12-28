use gpui::*;
use std::borrow::Cow;
pub struct Assets;
impl AssetSource for Assets {
    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
    fn load(&self, name: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if name == "ripples" {
            let mut svg = String::from(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="856" height="206" fill="none" stroke="white" stroke-width="0.85">"#,
            );
            for i in 0..17 {
                let x = 9 * i;
                let y = 90 + 6 * i;
                svg.push_str(&format!(r#"<path d="M-5 {y} C{x} {y} {x} 228 {} 220" /><path d="M861 {} C{} {} {} -20 {} -15"/>"#,95+x,206-y,856-x,206-y,856-x,761-x));
            }
            svg.push_str("</svg>");
            return Ok(Some(Cow::Owned(svg.into_bytes())));
        }
        let path = match name {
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
        Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#).into_bytes())))
    }
}
pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .text_color(rgb(color))
        .flex_none()
}
