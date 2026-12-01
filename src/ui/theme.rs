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
pub(super) const FOCUS: Color32 = Color32::from_rgb(72, 103, 190); // Soft Cornflower Blue (OKLCH L=0.535)
pub(super) const RED: Color32 = Color32::from_rgb(161, 52, 77); // Muted Rose-Berry (OKLCH L=0.491)
pub(super) const FINANCE_POSITIVE: Color32 = Color32::from_rgb(45, 122, 86); // Dusty Sage-Green (#2D7A56, OKLCH L=0.50)
pub(super) const FINANCE_POSITIVE_FORECAST: Color32 = Color32::from_rgb(136, 183, 160); // Soft Sage Mist (#88B7A0)
pub(super) const FINANCE_NEGATIVE_FORECAST: Color32 = Color32::from_rgb(206, 136, 152); // Soft Rose-Berry Mist (#CE8898)
pub(super) const ON_ACCENT: Color32 = BASE;
// Opaque blends keep animated surfaces and contrast independent of their backdrop.
pub(super) const TASK_FILL: Color32 = Color32::from_rgb(230, 233, 250); // Pastel Periwinkle Pill
pub(super) const SELECTION: Color32 = Color32::from_rgb(232, 224, 250); // Pastel Lilac
pub(super) const COMPLETED: Color32 = PAPER;
// Precomputed OKLCH mixes (verified against `tint()` in unit tests).
pub(super) const COMPLETED_HOVER: Color32 = Color32::from_rgb(236, 230, 225); // tint(COMPLETED, INK, 0.05)
pub(super) const COMPLETED_PRESSED: Color32 = Color32::from_rgb(230, 224, 218); // tint(COMPLETED, INK, 0.08)
// Shared interaction roles. Widgets must consume these colors, not mix their own.
pub(super) const HOVER: Color32 = Color32::from_rgb(239, 234, 249);
pub(super) const PRESSED: Color32 = Color32::from_rgb(226, 217, 245);
pub(super) const PRIMARY_HOVER: Color32 = Color32::from_rgb(90, 74, 137); // tint(ACCENT, BLACK, 0.13)
pub(super) const PRIMARY_PRESSED: Color32 = Color32::from_rgb(77, 63, 118); // tint(ACCENT, BLACK, 0.22)
pub(super) const ERROR_FILL: Color32 = Color32::from_rgb(252, 232, 236);
pub(super) const ERROR_HOVER: Color32 = Color32::from_rgb(247, 219, 225); // tint(ERROR_FILL, RED, 0.07)
pub(super) const ERROR_PRESSED: Color32 = Color32::from_rgb(241, 207, 213); // tint(ERROR_FILL, RED, 0.14)
pub(super) const SIDEBAR_TODAY: Color32 = Color32::from_rgb(100, 82, 155); // OKLCH L=0.491
pub(super) const SIDEBAR_UNDATED: Color32 = Color32::from_rgb(23, 110, 106); // OKLCH L=0.489
pub(super) const SIDEBAR_LATER: Color32 = Color32::from_rgb(65, 94, 156); // OKLCH L=0.490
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

fn srgb_to_linear(channel: u8) -> f32 {
    let v = f32::from(channel) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f32) -> u8 {
    let v = value.clamp(0.0, 1.0);
    let srgb = if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

fn rgb_to_oklch(color: Color32) -> (f32, f32, f32) {
    let r = srgb_to_linear(color.r());
    let g = srgb_to_linear(color.g());
    let b = srgb_to_linear(color.b());
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b).cbrt();
    let l_ok = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let b_ok = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    let c = a.hypot(b_ok);
    let h = b_ok.atan2(a).to_degrees().rem_euclid(360.0);
    (l_ok, c, h)
}

fn oklch_to_rgb(l: f32, c: f32, h: f32) -> Color32 {
    let c = c.max(0.0);
    let rad = h.to_radians();
    let a = c * rad.cos();
    let b = c * rad.sin();
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_35 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_4 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    Color32::from_rgb(linear_to_srgb(r), linear_to_srgb(g), linear_to_srgb(bl))
}

/// Interpolate between two sRGB colors in OKLCH space using shortest-arc hue blending.
pub(super) fn tint(base: Color32, accent: Color32, amount: f32) -> Color32 {
    let t = amount.clamp(0.0, 1.0);
    let a0 = f32::from(base.a());
    let a1 = f32::from(accent.a());
    let a = (a0 + (a1 - a0) * t).round().clamp(0.0, 255.0) as u8;
    if base.a() == 0 {
        return Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a);
    }
    if accent.a() == 0 {
        return Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), a);
    }
    let (l0, c0, h0) = rgb_to_oklch(base);
    let (l1, c1, h1) = rgb_to_oklch(accent);
    let l = l0 + (l1 - l0) * t;
    let c = c0 + (c1 - c0) * t;
    let h = if c0 < 1e-4 {
        h1
    } else if c1 < 1e-4 {
        h0
    } else {
        let dh = (h1 - h0 + 540.0).rem_euclid(360.0) - 180.0;
        (h0 + dh * t).rem_euclid(360.0)
    };
    let rgb = oklch_to_rgb(l, c, h);
    if a == 255 {
        rgb
    } else {
        Color32::from_rgba_unmultiplied(rgb.r(), rgb.g(), rgb.b(), a)
    }
}

/// Hot-cold gradient from red-berry through warm amber to green for window resize feedback,
/// interpolated in OKLCH space to preserve saturation across the transition.
pub(super) fn hot_cold_color(value: f32, min_resize: f32, target: f32) -> Color32 {
    if value >= target {
        return Color32::from_rgb(30, 122, 75);
    }
    let t = ((value - min_resize) / (target - min_resize)).clamp(0.0, 1.0);
    let cold = Color32::from_rgb(178, 48, 68);
    let warm = Color32::from_rgb(186, 118, 28);
    tint(cold, warm, t)
}

fn sample_oklch_stops(stops: &[(f32, f32, f32, f32)], w: f32) -> (f32, f32, f32) {
    if w >= stops[0].0 {
        let (_, l, c, h) = stops[0];
        return (l, c, h);
    }
    for pair in stops.windows(2) {
        let (w0, l0, c0, h0) = pair[0];
        let (w1, l1, c1, h1) = pair[1];
        if w >= w1 {
            let t = (w0 - w) / (w0 - w1);
            return (l0 + (l1 - l0) * t, c0 + (c1 - c0) * t, h0 + (h1 - h0) * t);
        }
    }
    let (_, l, c, h) = stops[stops.len() - 1];
    (l, c, h)
}

/// Rest, hover, and pressed fills for a task card using a continuous asymptotic
/// OKLCH gradient (`w = 4 / (4 + priority - 1)`) from blossom peach through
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
    let (l, c, h) = if overdue {
        (0.952 - 0.048 * w, 0.012 + 0.034 * w, 4.5)
    } else {
        const STOPS: &[(f32, f32, f32, f32)] = &[
            (1.00, 0.916, 0.048, 39.0),  // Blossom Peach
            (0.80, 0.946, 0.056, 86.0),  // Honey Buttercream
            (0.66, 0.942, 0.036, 155.0), // Sage Mint
            (0.55, 0.945, 0.030, 186.0), // Soft Seafoam
            (0.45, 0.944, 0.028, 248.0), // Powder Sky
            (0.00, 0.944, 0.026, 288.0), // Wisteria Mist
        ];
        sample_oklch_stops(STOPS, w)
    };
    (
        oklch_to_rgb(l, c, h),
        oklch_to_rgb(l - 0.026, c + 0.008, h),
        oklch_to_rgb(l - 0.052, c + 0.014, h),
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

    #[test]
    fn oklch_mix_constants_and_hot_cold_gradient_match_oklch() {
        assert_eq!(COMPLETED_HOVER, tint(COMPLETED, INK, 0.05));
        assert_eq!(COMPLETED_PRESSED, tint(COMPLETED, INK, 0.08));
        assert_eq!(PRIMARY_HOVER, tint(ACCENT, Color32::BLACK, 0.13));
        assert_eq!(PRIMARY_PRESSED, tint(ACCENT, Color32::BLACK, 0.22));
        assert_eq!(ERROR_HOVER, tint(ERROR_FILL, RED, 0.07));
        assert_eq!(ERROR_PRESSED, tint(ERROR_FILL, RED, 0.14));

        // Midpoint of hot_cold_color preserves OKLCH chroma instead of desaturating.
        let mid = hot_cold_color(500.0, 256.0, 900.0);
        let (_, c, _) = rgb_to_oklch(mid);
        assert!(c > 0.13, "expected vibrant OKLCH midpoint chroma, got {c}");
    }
}
