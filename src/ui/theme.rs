//! Soft Wisteria custom pastel palette.
//! Keep palette values and application roles together so every custom-painted
//! view and egui widget uses the same theme.
use super::*;

pub(super) const CONTROL_RADIUS: u8 = 11;
pub(super) const CARD_RADIUS: u8 = 13;
pub(super) const PANEL_RADIUS: u8 = 16;
pub(super) const DIALOG_RADIUS: u8 = 18;
pub(super) const DATE_MARKER_RADIUS: u8 = 9;

/// Concentric inner corner radius for a child inset inside a rounded container.
pub(super) const fn concentric_radius(outer: u8, inset: u8) -> u8 {
    outer.saturating_sub(inset)
}

/// Icon stroke weights paired with surrounding Regular/SemiBold typography.
pub(super) const ICON_STROKE_CAPTION: f32 = 1.2;
pub(super) const ICON_STROKE_REGULAR: f32 = 1.4;
pub(super) const ICON_STROKE_SEMIBOLD: f32 = 1.8;

pub(super) const INK: Color32 = Color32::from_rgb(56, 50, 71); // Warm Plum-Charcoal
pub(super) const MUTED: Color32 = Color32::from_rgb(92, 85, 110); // Soft Mauve-Slate
pub(super) const BASE: Color32 = Color32::from_rgb(252, 251, 249); // Crisp Warm White
pub(super) const PAPER: Color32 = Color32::from_rgb(245, 241, 236); // Warm Cream Paper
pub(super) const RAIL: Color32 = Color32::from_rgb(236, 232, 244); // Pastel Lavender Mist
pub(super) const WEEKEND: Color32 = Color32::from_rgb(249, 247, 249); // Whisper Lilac-Cream
pub(super) const LINE: Color32 = Color32::from_rgb(223, 217, 210); // Warm Stone Hairline
pub(super) const FIELD_STROKE: Color32 = LINE;
pub(super) const ACCENT: Color32 = Color32::from_rgb(110, 91, 166); // Dusty Wisteria
pub(super) const FOCUS: Color32 = Color32::from_rgb(84, 116, 201); // Soft Cornflower Blue
pub(super) const RED: Color32 = Color32::from_rgb(161, 52, 77); // Muted Rose-Berry
pub(super) const ON_ACCENT: Color32 = BASE;
// Opaque blends keep animated surfaces and contrast independent of their backdrop.
pub(super) const TASK_FILL: Color32 = Color32::from_rgb(230, 233, 250); // Pastel Periwinkle Pill
pub(super) const SELECTION: Color32 = Color32::from_rgb(232, 224, 250); // Pastel Lilac
pub(super) const COMPLETED: Color32 = PAPER;
pub(super) const COMPLETED_HOVER: Color32 = tint(COMPLETED, INK, 5);
pub(super) const COMPLETED_PRESSED: Color32 = tint(COMPLETED, INK, 8);
// Shared interaction roles. Widgets must consume these colors, not mix their own.
pub(super) const HOVER: Color32 = Color32::from_rgb(239, 234, 249);
pub(super) const PRESSED: Color32 = Color32::from_rgb(226, 217, 245);
pub(super) const PRIMARY_HOVER: Color32 = tint(ACCENT, Color32::BLACK, 13);
pub(super) const PRIMARY_PRESSED: Color32 = tint(ACCENT, Color32::BLACK, 22);
pub(super) const ERROR_FILL: Color32 = Color32::from_rgb(252, 232, 236);
pub(super) const ERROR_HOVER: Color32 = tint(ERROR_FILL, RED, 7);
pub(super) const ERROR_PRESSED: Color32 = tint(ERROR_FILL, RED, 14);
pub(super) const SIDEBAR_TODAY: Color32 = Color32::from_rgb(95, 77, 150);
pub(super) const SIDEBAR_UNDATED: Color32 = Color32::from_rgb(58, 110, 107);
pub(super) const SIDEBAR_LATER: Color32 = Color32::from_rgb(69, 97, 158);
pub(super) const MODAL_BACKDROP: Color32 = Color32::from_black_alpha(100);

pub(super) fn modal_backdrop(opacity: f32) -> Color32 {
    Color32::from_black_alpha((f32::from(MODAL_BACKDROP.a()) * opacity.clamp(0.0, 1.0)) as u8)
}

pub(super) fn shadow_popup_color() -> Color32 {
    INK.gamma_multiply(0.09)
}

pub(super) fn shadow_window_color() -> Color32 {
    INK.gamma_multiply(0.15)
}

pub(super) fn strong_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub(super) fn strong_font(size: f32) -> FontId {
    FontId::new(size, strong_family())
}

pub(super) fn strong_text(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(strong_font(size))
}

type FontPair = (Arc<[u8]>, Arc<[u8]>);

pub(super) fn install_fonts(ctx: &Context) {
    static SYSTEM_FONTS: std::sync::OnceLock<Option<FontPair>> = std::sync::OnceLock::new();
    let loaded = SYSTEM_FONTS.get_or_init(|| {
        const PAIRS: &[(&str, &str)] = &[
            (
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
            ),
            (
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
            ),
            (
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            ),
            (
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            ),
            (
                "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
            ),
            (
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            ),
        ];
        PAIRS.iter().find_map(|(regular, semibold)| {
            let reg = std::fs::read(regular).ok()?;
            let bold = std::fs::read(semibold).ok()?;
            Some((Arc::from(reg), Arc::from(bold)))
        })
    });
    let mut fonts = FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some((regular, semibold)) = loaded {
        fonts.font_data.insert(
            "ui_regular".into(),
            Arc::new(FontData::from_owned(regular.to_vec())),
        );
        fonts.font_data.insert(
            "ui_semibold".into(),
            Arc::new(FontData::from_owned(semibold.to_vec())),
        );
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.insert(0, "ui_regular".into());
        }
        let mut strong = vec!["ui_semibold".into()];
        strong.extend(fallback);
        fonts.families.insert(strong_family(), strong);
    } else {
        fonts.families.insert(strong_family(), fallback);
    }
    ctx.set_fonts(fonts);
}

pub(super) fn popup_shadow() -> Shadow {
    Shadow {
        offset: [0, 3],
        blur: 12,
        spread: 0,
        color: shadow_popup_color(),
    }
}

/// Hot-cold gradient from red-berry through warm amber to green for window resize feedback.
pub(super) fn hot_cold_color(value: f32, min_resize: f32, target: f32) -> Color32 {
    if value >= target {
        return Color32::from_rgb(30, 122, 75);
    }
    let t = ((value - min_resize) / (target - min_resize)).clamp(0.0, 1.0);
    let cold = (178.0_f32, 48.0_f32, 68.0_f32);
    let warm = (186.0_f32, 118.0_f32, 28.0_f32);
    Color32::from_rgb(
        (cold.0 + (warm.0 - cold.0) * t).round() as u8,
        (cold.1 + (warm.1 - cold.1) * t).round() as u8,
        (cold.2 + (warm.2 - cold.2) * t).round() as u8,
    )
}

const fn tint(base: Color32, accent: Color32, percent: u16) -> Color32 {
    let a = base.to_array();
    let b = accent.to_array();
    const fn channel(a: u8, b: u8, percent: u16) -> u8 {
        ((a as u16 * (100 - percent) + b as u16 * percent + 50) / 100) as u8
    }
    Color32::from_rgb(
        channel(a[0], b[0], percent),
        channel(a[1], b[1], percent),
        channel(a[2], b[2], percent),
    )
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color32 {
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c * 0.5;
    let channel = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(channel(r1), channel(g1), channel(b1))
}

fn sample_hsl_stops(stops: &[(f32, f32, f32, f32)], w: f32) -> (f32, f32, f32) {
    if w >= stops[0].0 {
        let (_, h, s, l) = stops[0];
        return (h, s, l);
    }
    for pair in stops.windows(2) {
        let (w0, h0, s0, l0) = pair[0];
        let (w1, h1, s1, l1) = pair[1];
        if w >= w1 {
            let t = (w0 - w) / (w0 - w1);
            return (h0 + (h1 - h0) * t, s0 + (s1 - s0) * t, l0 + (l1 - l0) * t);
        }
    }
    let (_, h, s, l) = stops[stops.len() - 1];
    (h, s, l)
}

/// Rest, hover, and pressed fills for a task card using a continuous asymptotic
/// HSL gradient (`w = 4 / (4 + priority - 1)`) from blossom peach through
/// honey buttercream, sage mint, soft seafoam, and powder sky toward a wisteria
/// mist limit, or a continuous rose-blush gradient when overdue.
pub(super) fn task_card_colors(
    priority: u32,
    overdue: bool,
    done: bool,
) -> (Color32, Color32, Color32) {
    if done {
        return (COMPLETED, COMPLETED_HOVER, COMPLETED_PRESSED);
    }
    const K: f32 = 4.0;
    let w = K / (K + priority.saturating_sub(1) as f32);
    let (h, s, l) = if overdue {
        (348.0, 0.36 + 0.42 * w, 0.948 - 0.044 * w)
    } else {
        const STOPS: &[(f32, f32, f32, f32)] = &[
            (1.00, 15.0, 0.86, 0.890),  // Blossom Peach
            (0.80, 42.0, 0.78, 0.895),  // Honey Buttercream
            (0.66, 138.0, 0.44, 0.905), // Sage Mint
            (0.55, 172.0, 0.42, 0.910), // Soft Seafoam
            (0.45, 212.0, 0.54, 0.915), // Powder Sky
            (0.00, 244.0, 0.52, 0.928), // Wisteria Mist
        ];
        sample_hsl_stops(STOPS, w)
    };
    (
        hsl_to_rgb(h, s, l),
        hsl_to_rgb(h, s + 0.04, l - 0.025),
        hsl_to_rgb(h, s + 0.06, l - 0.050),
    )
}

pub(super) fn visuals() -> Visuals {
    let mut v = Visuals::light();
    v.override_text_color = Some(INK);
    v.weak_text_color = Some(MUTED);
    v.panel_fill = PAPER;
    v.window_fill = BASE;
    v.window_stroke = Stroke::NONE;
    v.extreme_bg_color = RAIL;
    v.text_edit_bg_color = Some(PAPER);
    v.faint_bg_color = PAPER;
    v.code_bg_color = PAPER;
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = RED;
    v.error_fg_color = RED;
    v.selection.bg_fill = SELECTION;
    v.selection.stroke = Stroke::new(1.5, FOCUS);
    v.text_cursor.stroke.color = ACCENT;
    for (widget, fill, border) in [
        (&mut v.widgets.noninteractive, PAPER, Color32::TRANSPARENT),
        (&mut v.widgets.inactive, PAPER, Color32::TRANSPARENT),
        (&mut v.widgets.hovered, HOVER, Color32::TRANSPARENT),
        (&mut v.widgets.active, PRESSED, Color32::TRANSPARENT),
        (&mut v.widgets.open, SELECTION, Color32::TRANSPARENT),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, border);
        widget.fg_stroke = Stroke::new(1.0, INK);
        widget.expansion = 0.0;
        widget.corner_radius = CornerRadius::same(CONTROL_RADIUS);
    }
    v.window_corner_radius = CornerRadius::same(DIALOG_RADIUS);
    v.menu_corner_radius = CornerRadius::same(CARD_RADIUS);
    v.window_shadow.color = shadow_window_color();
    v.popup_shadow = popup_shadow();
    v
}

/// Apply continuous corners after the widgets and transition renderer have both
/// used the original rectangles for layout, hit testing, and interpolation.
pub(super) struct ContinuousCorners;

impl Plugin for ContinuousCorners {
    fn debug_name(&self) -> &'static str {
        "Continuous corners"
    }

    fn output_hook(&mut self, _: &Context, output: &mut FullOutput) {
        for clipped in &mut output.shapes {
            if clipped
                .shape
                .visual_bounding_rect()
                .intersects(clipped.clip_rect)
            {
                continuous_corners(&mut clipped.shape);
            }
        }
    }
}

pub(super) fn continuous_corners(shape: &mut Shape) {
    match shape {
        Shape::Vec(children) => children.iter_mut().for_each(continuous_corners),
        Shape::Rect(rect)
            if rect.corner_radius != CornerRadius::ZERO
                && rect.brush.is_none()
                && rect.blur_width == 0.0
                && rect.angle == 0.0
                && (rect.fill != Color32::TRANSPARENT || !rect.stroke.is_empty()) =>
        {
            let inset = match rect.stroke_kind {
                StrokeKind::Inside => rect.stroke.width / 2.0,
                StrokeKind::Middle => 0.0,
                StrokeKind::Outside => -rect.stroke.width / 2.0,
            };
            let bounds = rect.rect.shrink(inset);
            if !bounds.is_positive() {
                return;
            }
            let radius = rect.corner_radius;
            let mut points = Vec::with_capacity(36);
            for (corner, radius, incoming, outgoing) in [
                (bounds.right_top(), radius.ne, -Vec2::X, Vec2::Y),
                (bounds.right_bottom(), radius.se, -Vec2::Y, -Vec2::X),
                (bounds.left_bottom(), radius.sw, Vec2::X, -Vec2::Y),
                (bounds.left_top(), radius.nw, Vec2::Y, Vec2::X),
            ] {
                let reach = (f32::from(radius) - inset)
                    .clamp(0.0, bounds.width().min(bounds.height()) / 2.0);
                if radius == 0 || reach == 0.0 {
                    points.push(corner);
                    continue;
                }
                for step in 0..=8 {
                    let t = step as f32 / 8.0;
                    // The cubic has zero curvature where it joins each edge.
                    points.push(
                        corner + reach * (incoming * (1.0 - t).powi(3) + outgoing * t.powi(3)),
                    );
                }
            }
            points.dedup();
            if points.first() == points.last() {
                points.pop();
            }
            *shape = Shape::convex_polygon(points, rect.fill, rect.stroke);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuous_corners_preserve_bounds_and_use_a_tangent_profile() {
        let ctx = Context::default();
        ctx.add_plugin(ContinuousCorners);
        let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(100.0, 40.0));
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.painter().rect_filled(rect, DIALOG_RADIUS, ACCENT);
        });
        output.textures_delta.clear();
        let path = output
            .shapes
            .iter()
            .find_map(|entry| match &entry.shape {
                Shape::Path(path) if path.fill == ACCENT => Some(path),
                _ => None,
            })
            .expect("the output hook should paint a continuous path");
        assert_eq!(path.visual_bounding_rect(), rect);
        let first = path.points[0];
        let next = path.points[1] - first;
        assert_eq!(
            first,
            rect.right_top() - vec2(f32::from(DIALOG_RADIUS), 0.0)
        );
        assert!(next.x > 0.0 && next.y > 0.0 && next.y < next.x * 0.01);
    }

    #[test]
    fn form_dropdowns_keep_rows_inside_the_popup_during_interaction() {
        for options in [
            vec!["No Date", "Today", "On a Date", "Days from Today…"],
            vec!["Days", "Weeks", "Months"],
            vec!["Never", "After", "On a Date"],
        ] {
            let ctx = Context::default();
            super::super::style(&ctx);
            let mut current = 1;
            let mut render = |events| {
                let mut rows = Vec::new();
                let mut viewport = Rect::NOTHING;
                let mut output = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                        events,
                        ..Default::default()
                    },
                    |_ui| {
                        Modal::new(egui::Id::unique("dropdown_test"))
                            .frame(Frame::new().inner_margin(26))
                            .show(&ctx, |ui| {
                                ui.set_width(500.0);
                                ui.spacing_mut().interact_size.y = 32.0;
                                ui.spacing_mut().button_padding.y = 6.0;
                                let response = ComboBox::from_id_salt("choice")
                                    .width(500.0)
                                    .selected_text(options[current])
                                    .show_ui(ui, |ui| {
                                        viewport = ui.max_rect();
                                        for (index, name) in options.iter().enumerate() {
                                            rows.push(
                                                selectable_value(ui, &mut current, index, *name)
                                                    .rect,
                                            );
                                        }
                                    });
                                egui::Popup::open_id(&ctx, response.response.id.with("popup"));
                            });
                    },
                );
                output.textures_delta.clear();
                (rows, viewport, current)
            };
            // Let the popup finish its sizing pass before exercising its rows.
            render(vec![]);
            render(vec![]);
            let (baseline, _, _) = render(vec![]);
            assert_eq!(baseline.len(), options.len());
            for (index, row) in baseline.iter().enumerate() {
                let pos = row.center();
                for events in [
                    vec![Event::PointerMoved(pos)],
                    vec![Event::PointerMoved(pos)],
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    }],
                    vec![],
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    }],
                ] {
                    let (rows, viewport, _) = render(events);
                    assert_eq!(rows, baseline, "dropdown rows shifted for {options:?}");
                    assert!(
                        rows.iter().all(|row| viewport.contains_rect(*row)),
                        "dropdown overflowed: {rows:?} in {viewport:?}"
                    );
                }
                let (_, _, selected) = render(vec![Event::PointerGone]);
                assert_eq!(selected, index, "dropdown selection failed");
                render(vec![]);
            }
        }
    }
    #[test]
    fn selectable_buttons_keep_their_bounds_on_hover_and_press() {
        let ctx = Context::default();
        super::super::style(&ctx);
        let render = |events: Vec<Event>| {
            let mut rects = Vec::new();
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        for (selected, name) in [
                            (true, "Calendar"),
                            (false, "List"),
                            (false, "Year"),
                            (true, "Month"),
                            (false, "Day"),
                        ] {
                            rects.push(selectable(ui, selected, name).rect);
                        }
                    });
                },
            );
            output.textures_delta.clear();
            rects
        };
        let baseline = render(vec![]);
        for target in 0..baseline.len() {
            let pos = baseline[target].center();
            // Button visuals use the preceding frame's interaction state.
            for _ in 0..3 {
                render(vec![Event::PointerMoved(pos)]);
            }
            assert_eq!(
                render(vec![Event::PointerMoved(pos)]),
                baseline,
                "hovering button {target} moved its neighbors"
            );
            render(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }]);
            assert_eq!(
                render(vec![]),
                baseline,
                "pressed button {target} changed layout"
            );
            render(vec![
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerGone,
            ]);
        }
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |color: Color32| {
            let linear = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            linear(color.r()) * 0.2126 + linear(color.g()) * 0.7152 + linear(color.b()) * 0.0722
        };
        let a = luminance(a);
        let b = luminance(b);
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    #[test]
    fn small_text_is_readable_on_application_surfaces() {
        for surface in [
            BASE,
            PAPER,
            RAIL,
            WEEKEND,
            TASK_FILL,
            SELECTION,
            COMPLETED,
            COMPLETED_HOVER,
            COMPLETED_PRESSED,
            ERROR_FILL,
        ] {
            for text in [INK, MUTED, RED] {
                assert!(
                    contrast(text, surface) >= 4.5,
                    "{text:?} on {surface:?}: {}",
                    contrast(text, surface)
                );
            }
        }
        for heading in [SIDEBAR_TODAY, SIDEBAR_UNDATED, SIDEBAR_LATER] {
            assert!(
                contrast(heading, RAIL) >= 4.5,
                "{heading:?} on RAIL: {}",
                contrast(heading, RAIL)
            );
        }
        for priority in [1, 2, 3, 4, 5, 6, 8, 12, 25, 100, 1000, u32::MAX] {
            for overdue in [false, true] {
                let (rest, hover, pressed) = task_card_colors(priority, overdue, false);
                for text in [INK, MUTED, RED] {
                    assert!(
                        contrast(text, rest) >= 4.5,
                        "p{priority} overdue={overdue} {text:?} on rest {rest:?}: {}",
                        contrast(text, rest)
                    );
                }
                for surface in [hover, pressed] {
                    assert!(
                        contrast(INK, surface) >= 4.5,
                        "p{priority} overdue={overdue} INK on {surface:?}: {}",
                        contrast(INK, surface)
                    );
                }
            }
        }
        for background in [ACCENT, PRIMARY_HOVER, PRIMARY_PRESSED, RED] {
            assert!(contrast(ON_ACCENT, background) >= 4.5);
        }
        assert!(contrast(ACCENT, BASE) >= 4.5);
    }

    #[test]
    fn task_card_colors_scale_intensity_and_override_overdue_and_completed() {
        let luminance = |color: Color32| {
            let linear = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            linear(color.r()) * 0.2126 + linear(color.g()) * 0.7152 + linear(color.b()) * 0.0722
        };
        // Normal gradient spans pastel peach -> yellow -> mint green -> sky blue -> pale blue.
        let (p1, _, _) = task_card_colors(1, false, false);
        let (p2, _, _) = task_card_colors(2, false, false);
        let (p3, _, _) = task_card_colors(3, false, false);
        let (p5, _, _) = task_card_colors(5, false, false);
        let (p12, _, _) = task_card_colors(12, false, false);
        let (p_max, _, _) = task_card_colors(u32::MAX, false, false);
        assert!(p1.r() > p1.g() && p1.g() > p1.b());
        assert!(p2.r() >= p2.g() && p2.g() > p2.b());
        assert!(p3.g() > p3.r() && p3.g() > p3.b());
        assert!(p5.b() > p5.r());
        assert!(p12.b() > p12.r());
        assert!(p_max.b() > p_max.r() && p_max != COMPLETED && p_max != p12);

        // Overdue overrides hue to Red and tapers smoothly up to u32::MAX.
        let overdue_rest: Vec<_> = [1, 2, 3, 5, 12, 100, u32::MAX]
            .into_iter()
            .map(|p| task_card_colors(p, true, false).0)
            .collect();
        for pair in overdue_rest.windows(2) {
            assert!(pair[0].r() > pair[0].g() && pair[0].r() > pair[0].b());
            assert!(luminance(pair[0]) < luminance(pair[1]));
        }

        // Completed tasks always use the neutral Completed colors.
        for priority in [1, 2, 3, 4, 5, 12, u32::MAX] {
            for overdue in [false, true] {
                assert_eq!(
                    task_card_colors(priority, overdue, true),
                    (COMPLETED, COMPLETED_HOVER, COMPLETED_PRESSED)
                );
            }
        }
    }
}
