use super::*;
use art::mix;

pub fn backdrop(ctx: &Context) -> TextureHandle {
    let (w, h) = (1024, 720);
    let mut px = Vec::with_capacity(w * h);
    let mut seed = 42_u32;
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32 - 0.5;
            let v = y as f32 / h as f32 - 0.45;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let dither = (seed >> 24) as f32 / 85. - 1.5;
            let f = |x: f32, y: f32| (-(x * x + y * y)).exp();
            let base = 15. + 15. * f(2.4 * u, 2.4 * v) + dither;
            let rim = f((u + 0.12) * 2.5, (v + 0.12) * 6.5);
            let light = f((u - 0.32) * 5., (v - 0.03) * 8.);
            px.push(Color32::from_rgb(
                (base + rim * 7. + light * 31.) as u8,
                (base + rim * 8. + light * 9.) as u8,
                (base + 2. + rim * 11. + light * 2.) as u8,
            ));
        }
    }
    ctx.load_texture(
        "graphite",
        ColorImage::new([w, h], px),
        TextureOptions::LINEAR,
    )
}

pub fn hit(ui: &Ui, r: Rect, name: &str, id: Id) -> Response {
    let res = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), name));
    if res.has_focus() && !res.hovered() {
        ui.painter().rect_stroke(
            r.expand(2.),
            10,
            Stroke::new(1., ACCENT),
            StrokeKind::Outside,
        );
    }
    res
}
fn square(c: Pos2, s: f32) -> Rect {
    Rect::from_center_size(c, Vec2::splat(s))
}
pub fn window_edges(ui: &Ui, r: Rect) {
    use ResizeDirection::*;
    let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let d = match (
        pos.x - r.left() < 6.,
        r.right() - pos.x < 6.,
        pos.y - r.top() < 6.,
        r.bottom() - pos.y < 6.,
    ) {
        (true, _, true, _) => NorthWest,
        (true, _, _, true) => SouthWest,
        (_, true, true, _) => NorthEast,
        (_, true, _, true) => SouthEast,
        (true, _, _, _) => West,
        (_, true, _, _) => East,
        (_, _, true, _) => North,
        (_, _, _, true) => South,
        _ => return,
    };
    ui.ctx().set_cursor_icon(match d {
        NorthWest | SouthEast => CursorIcon::ResizeNwSe,
        NorthEast | SouthWest => CursorIcon::ResizeNeSw,
        North | South => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeHorizontal,
    });
    if ui.input(|i| i.pointer.primary_pressed()) {
        ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(d));
    }
}
impl App {
    pub(super) fn bar(&mut self, ui: &mut Ui, r: Rect, cfg: &mut Settings, status: &Status) {
        let p = ui.painter();
        let top = r.top() + 37.;
        let left = r.left() + 23.;
        let side = Rect::from_min_size(r.min, vec2(210., r.height()));
        p.rect_filled(side, 0, Color32::from_rgb(21, 21, 24));
        p.vline(side.right(), side.y_range(), Stroke::new(1., EDGE));
        if self.page == 0 {
            p.text(
                pos2(r.left() + 250., top + 5.),
                Align2::LEFT_CENTER,
                "Проверка ввода",
                display(26.),
                INK,
            );
        }
        let drag = Rect::from_min_max(r.min + vec2(6., 6.), pos2(r.right() - 284., top + 24.));
        let res = ui.interact(drag, Id::new("move"), Sense::click_and_drag());
        if res.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if res.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(
                !ui.input(|i| i.viewport().maximized.unwrap_or(false)),
            ));
        }
        p.image(
            self.mark.id(),
            square(pos2(left + 15., top), 32.),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        p.text(
            pos2(left + 42., top),
            Align2::LEFT_CENTER,
            "TwinKey",
            display(21.),
            INK,
        );
        let x = r.right() - 34.;
        for (i, t) in ["Скрыть в трей", "Свернуть"].iter().enumerate() {
            let c = pos2(x - i as f32 * 39., top);
            let res = hit(ui, square(c, 34.), t, Id::new(t));
            let h = motion::hover(ui, &res);
            p.rect_filled(
                square(c, 32.),
                16,
                Color32::from_white_alpha((25. * h) as u8),
            );
            let s = Stroke::new(1.6, mix(MUTED, INK, h));
            if i == 0 {
                for d in [-5., 5.] {
                    p.line_segment([c - vec2(d, 5.), c + vec2(d, 5.)], s);
                }
            } else {
                p.line_segment([c - vec2(6., 0.), c + vec2(6., 0.)], s);
            }
            if res.on_hover_text(*t).clicked() {
                ui.ctx().send_viewport_cmd(if i == 0 {
                    ViewportCommand::Visible(false)
                } else {
                    ViewportCommand::Minimized(true)
                });
            }
        }
        let c = pos2(x - 139., top);
        let r = Rect::from_center_size(c, vec2(132., 38.));
        let power = hit(
            ui,
            r,
            "Включить или приостановить TwinKey",
            Id::new("power"),
        );
        let h = motion::hover(ui, &power);
        let press = motion::pressure(ui, &power);
        let v = motion::blend(ui.ctx(), Id::new("run"), cfg.enabled as u8 as f32, 0.22);
        let b = r.shrink2(r.size() * (press * 0.017));
        p.rect_filled(
            b,
            20,
            mix(Color32::from_gray(37), Color32::from_gray(55), h),
        );
        p.rect_stroke(
            b,
            20,
            Stroke::new(1., mix(Color32::from_gray(58), ACCENT, h * 0.6)),
            StrokeKind::Inside,
        );
        let bulb = c - vec2(46., 0.);
        let lamp = mix(ACCENT, Color32::from_rgb(145, 232, 178), v);
        if !cfg.enabled {
            p.add(Shape::convex_polygon(
                vec![
                    bulb - vec2(3., 6.),
                    bulb + vec2(6., 0.),
                    bulb + vec2(-3., 6.),
                ],
                lamp,
                Stroke::NONE,
            ));
        } else {
            for i in 0..6 {
                p.circle_filled(bulb, 5. + i as f32, lamp.gamma_multiply(0.06));
            }
            p.circle_filled(bulb, 4., if status.ready { lamp } else { WARN });
        }
        let state = if !cfg.enabled {
            "Включить"
        } else if !status.ready {
            "Ожидание"
        } else {
            "Активно"
        };
        p.text(
            c + vec2(9., 0.),
            Align2::CENTER_CENTER,
            state,
            bold(14.),
            INK,
        );
        let hint = if cfg.enabled {
            "Приостановить TwinKey"
        } else {
            "Включить TwinKey. Сначала закройте другие переключатели."
        };
        let counts = &status.counts;
        if power
            .on_hover_text(format!(
                "{hint}\nЗа сеанс   ·   Раскладка {}   ·   Правки {}   ·   Вручную {}",
                counts.layout, counts.spelling, counts.manual
            ))
            .clicked()
        {
            cfg.enabled = !cfg.enabled;
        }
    }

    pub(super) fn dock(&mut self, ui: &mut Ui, r: Rect, status: &Status) {
        let p = ui.painter();
        let x = r.left() + 105.;
        let at = |i: usize| pos2(x, r.top() + 115. + i as f32 * 49.);
        let mut hover = Vec::new();
        for (i, label) in PAGES.iter().enumerate() {
            let res = hit(
                ui,
                Rect::from_center_size(at(i), vec2(182., 43.)),
                label,
                Id::new(("tab", i)),
            );
            if res.clicked() {
                self.page = i;
                self.notice.clear();
            }
            hover.push(motion::hover(ui, &res));
        }
        let y = motion::blend(ui.ctx(), Id::new("sidebar"), at(self.page).y, 0.24);
        let active = Rect::from_center_size(pos2(x, y), vec2(182., 43.));
        p.rect_filled(active, 11, Color32::from_rgb(47, 40, 36));
        p.rect_stroke(
            active,
            11,
            Stroke::new(1., Color32::from_rgb(70, 52, 43)),
            StrokeKind::Inside,
        );
        for (i, label) in PAGES.iter().enumerate() {
            let v = motion::blend(
                ui.ctx(),
                Id::new(("tabcolor", i)),
                (self.page == i) as u8 as f32,
                0.19,
            );
            let col = mix(mix(MUTED, INK, hover[i]), ACCENT, v);
            art::icon(p, at(i) - vec2(65., 0.), [1, 4, 2, 3, 15][i], col);
            p.text(
                at(i) - vec2(43. - hover[i] * 2., 0.),
                Align2::LEFT_CENTER,
                label,
                bold(15.),
                col,
            );
        }
        let bottom = r.bottom();
        let c = status.counts;
        let start = x - 78.;
        p.hline(start..=x + 78., bottom - 200., Stroke::new(1., EDGE));
        p.text(
            pos2(start, bottom - 172.),
            Align2::LEFT_CENTER,
            "За сеанс",
            bold(14.),
            INK,
        );
        for (i, (label, n)) in [
            ("Раскладка", c.layout),
            ("Исправления", c.spelling),
            ("Вручную", c.manual),
        ]
        .into_iter()
        .enumerate()
        {
            let y = bottom - 139. + 29. * i as f32;
            p.text(
                pos2(start, y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(13.),
                MUTED,
            );
            p.text(pos2(x + 77., y), Align2::RIGHT_CENTER, n, bold(14.), INK);
        }
        p.text(
            pos2(start, bottom - 31.),
            Align2::LEFT_CENTER,
            concat!("TwinKey   /   ", env!("CARGO_PKG_VERSION")),
            FontId::proportional(12.),
            Color32::from_gray(128),
        );
    }
}
