use super::{art, motion};
use eframe::egui::*;

pub const INK: Color32 = Color32::from_rgb(248, 247, 243);
pub const MUTED: Color32 = Color32::from_rgb(164, 164, 171);
pub const EDGE: Color32 = Color32::from_rgb(52, 52, 57);
pub const PAPER: Color32 = Color32::from_rgb(17, 17, 19);
pub const ACCENT: Color32 = Color32::from_rgb(255, 133, 63);
pub const TINT: Color32 = Color32::from_rgb(64, 42, 30);
pub const SIDE: Color32 = Color32::from_rgb(35, 35, 39);
pub const WARN: Color32 = Color32::from_rgb(255, 170, 122);

pub fn fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (name, data) in [
        (
            "body",
            include_bytes!("../../assets/Onest-430.ttf").as_slice(),
        ),
        (
            "heading",
            include_bytes!("../../assets/Onest-610.ttf").as_slice(),
        ),
        (
            "display",
            include_bytes!("../../assets/Onest-720.ttf").as_slice(),
        ),
    ] {
        fonts.font_data.insert(
            name.into(),
            std::sync::Arc::new(FontData::from_static(data)),
        );
        let mut stack = fallback.clone();
        stack.insert(0, name.to_owned());
        let family = if name == "body" {
            FontFamily::Proportional
        } else {
            FontFamily::Name(name.into())
        };
        fonts.families.insert(family, stack);
    }
    ctx.set_fonts(fonts);
    ctx.set_visuals(Visuals::dark());
    ctx.style_mut(|s| {
        s.visuals.override_text_color = Some(INK);
        s.visuals.panel_fill = PAPER;
        s.visuals.window_fill = SIDE;
        s.visuals.extreme_bg_color = Color32::from_rgb(27, 27, 30);
        s.visuals.weak_text_color = Some(MUTED);
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1., EDGE);
        s.visuals.widgets.inactive.weak_bg_fill = PAPER;
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., EDGE);
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1., ACCENT);
        s.visuals.widgets.hovered.weak_bg_fill = TINT;
        s.visuals.widgets.active.bg_stroke = Stroke::new(1.5, ACCENT);
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.active,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.noninteractive,
        ] {
            w.corner_radius = CornerRadius::same(9);
            w.expansion = 0.;
            w.fg_stroke = Stroke::new(1.5, INK);
        }
        s.visuals.selection.bg_fill = Color32::from_rgb(105, 61, 31);
        s.visuals.selection.stroke = Stroke::new(1., ACCENT);
        s.visuals.text_cursor.stroke = Stroke::new(1.5, ACCENT);
        s.visuals.hyperlink_color = ACCENT;
        s.spacing.item_spacing = vec2(8., 6.);
        s.spacing.interact_size.y = 34.;
        s.spacing.button_padding = vec2(13., 7.);
        s.spacing.scroll.floating = true;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
    });
}
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("heading".into()))
}
pub fn strong(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold(size)).color(INK)
}
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.5).color(MUTED)
}
pub fn header(ui: &mut Ui, name: &str, desc: &str) {
    ui.label(RichText::new(name).font(display(28.)).color(INK));
    if ui.available_height() > 340. {
        ui.label(RichText::new(desc).size(14.).color(MUTED));
        ui.add_space(16.);
    } else {
        ui.add_space(6.);
    }
}
pub fn split(ui: &mut Ui, left_width: f32, draw: impl FnOnce(&mut Ui, &mut Ui)) {
    let area = ui.available_rect_before_wrap();
    let x = area.left() + left_width;
    let mut left = ui.new_child(
        UiBuilder::new()
            .id_salt("left")
            .max_rect(Rect::from_min_max(area.min, pos2(x, area.bottom()))),
    );
    let mut right = ui.new_child(
        UiBuilder::new()
            .id_salt("right")
            .max_rect(Rect::from_min_max(pos2(x + 54., area.top()), area.max)),
    );
    draw(&mut left, &mut right);
    let bounds = left.min_rect().union(right.min_rect());
    ui.painter().vline(
        x + 27.,
        bounds.y_range(),
        Stroke::new(1., Color32::from_white_alpha(26)),
    );
    ui.advance_cursor_after_rect(bounds);
}
pub fn group(ui: &mut Ui, label: impl Into<String>) {
    ui.label(strong(label, 18.));
    ui.add_space(8.);
}
pub fn line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1., EDGE));
}
pub fn button(ui: &mut Ui, text: &str, filled: bool) -> bool {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), bold(14.), if filled { PAPER } else { INK });
    let (r, response) = ui.allocate_exact_size(vec2(galley.size().x + 28., 38.), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), text));
    let p = ui.painter();
    let down = motion::pressure(ui, &response);
    let r = r.shrink2(r.size() * 0.017 * down);
    let hover = motion::hover(ui, &response);
    let color = if filled {
        art::mix(ACCENT, Color32::from_rgb(255, 172, 111), hover)
    } else {
        art::mix(SIDE, EDGE, hover)
    };
    p.rect_filled(r, 10, color);
    if !filled {
        p.rect_stroke(r, 10, Stroke::new(1., EDGE), StrokeKind::Inside);
    }
    if response.has_focus() {
        p.rect_stroke(
            r.expand(2.),
            12,
            Stroke::new(1., ACCENT),
            StrokeKind::Outside,
        );
    }
    p.galley(r.center() - galley.size() / 2., galley, INK);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub fn row(ui: &mut Ui, label: &str, hint: &str, on: &mut bool) {
    option(ui, None, label, hint, on);
}
pub fn option(ui: &mut Ui, icon: Option<usize>, label: &str, hint: &str, on: &mut bool) {
    let w = ui.available_width();
    let keys = matches!(icon, Some(12..=14));
    let start = if keys {
        0.
    } else if icon.is_some() {
        50.
    } else {
        0.
    };
    let g = ui.painter().layout(
        hint.to_owned(),
        FontId::proportional(13.5),
        MUTED,
        w - start - 55.,
    );
    let height = if keys {
        78.
    } else {
        (g.size().y + 34.).max(51.)
    };
    let (r, mut res) = ui.allocate_exact_size(vec2(w, height), Sense::click());
    if res.clicked() {
        *on = !*on;
        res.mark_changed();
    }
    res.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, label));
    let res = res.on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    let mid = if keys { r.top() + 16. } else { r.center().y };
    if res.hovered() {
        p.rect_filled(r.expand2(vec2(8., 3.)), 9, SIDE);
    }
    if keys {
        let c = pos2(r.left() + 25., r.top() + 52.);
        art::keycap(p, c, "Shift");
        if icon != Some(12) {
            p.text(
                c + vec2(38., 0.),
                Align2::CENTER_CENTER,
                if icon == Some(13) { "→" } else { "+" },
                bold(14.),
                MUTED,
            );
            art::keycap(p, c + vec2(77., 0.), "Shift");
        }
        if icon == Some(13) {
            p.text(
                c + vec2(115., 0.),
                Align2::LEFT_CENTER,
                "или",
                FontId::proportional(13.),
                MUTED,
            );
            art::keycap(
                p,
                c + vec2(173., 0.),
                if cfg!(windows) { "Pause" } else { "F15" },
            );
        }
        res.clone().on_hover_text(hint);
    } else if let Some(id) = icon {
        let c = pos2(r.left() + 18., mid);
        p.rect_filled(
            Rect::from_center_size(c, Vec2::splat(36.)),
            10,
            if *on { TINT } else { SIDE },
        );
        art::icon(p, c, id, if *on { ACCENT } else { MUTED });
    }
    let x = r.left() + start;
    p.text(
        pos2(x, r.top() + 4.),
        Align2::LEFT_TOP,
        label,
        bold(15.),
        INK,
    );
    if !keys {
        p.galley(pos2(x, r.top() + 27.), g, MUTED);
    }
    let t = motion::blend(ui.ctx(), res.id.with("thumb"), *on as u8 as f32, 0.18);
    let track = Rect::from_center_size(pos2(r.right() - 22., mid), vec2(42., 24.));
    let color = art::mix(Color32::from_rgb(62, 62, 68), ACCENT, t);
    p.rect_filled(track, 12, color);
    if res.has_focus() || res.hovered() {
        p.rect_stroke(
            track.expand(2.),
            14,
            Stroke::new(1., color),
            StrokeKind::Outside,
        );
    }
    p.circle_filled(
        pos2(track.left() + 12. + 18. * t, mid),
        if res.is_pointer_button_down_on() {
            8.
        } else {
            9.
        },
        art::mix(INK, PAPER, t),
    );
}
pub fn input(ui: &mut Ui, binding: &mut String, width: f32, hint: &str) -> bool {
    let r = ui.add(
        TextEdit::singleline(binding)
            .desired_width(width)
            .margin(Margin::symmetric(11, 10))
            .char_limit(256)
            .hint_text(muted(hint)),
    );
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}
