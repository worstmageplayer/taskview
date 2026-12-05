use super::*;
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IconWeight {
    Caption,
    Regular,
    Semibold,
}

impl IconWeight {
    pub(crate) const fn stroke_width(self) -> f32 {
        match self {
            Self::Caption => ICON_STROKE_CAPTION,
            Self::Regular => ICON_STROKE_REGULAR,
            Self::Semibold => ICON_STROKE_SEMIBOLD,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icon {
    Repeat,
    EditPencil,
    Calendar,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    Dismiss,
    Plus,
    Minus,
    OverdueAlert,
    Import,
    Bell,
}

impl Icon {
    pub(crate) const ALL: [Self; 13] = [
        Self::Repeat,
        Self::EditPencil,
        Self::Calendar,
        Self::ChevronLeft,
        Self::ChevronRight,
        Self::ChevronUp,
        Self::ChevronDown,
        Self::Dismiss,
        Self::Plus,
        Self::Minus,
        Self::OverdueAlert,
        Self::Import,
        Self::Bell,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Repeat => "Repeat",
            Self::EditPencil => "Edit Pencil",
            Self::Calendar => "Calendar",
            Self::ChevronLeft => "Chevron Left",
            Self::ChevronRight => "Chevron Right",
            Self::ChevronUp => "Chevron Up",
            Self::ChevronDown => "Chevron Down",
            Self::Dismiss => "Dismiss",
            Self::Plus => "Plus",
            Self::Minus => "Minus",
            Self::OverdueAlert => "Overdue Alert",
            Self::Import => "Import",
            Self::Bell => "Bell",
        }
    }
}

pub(crate) fn paint(
    painter: &Painter,
    icon: Icon,
    center: Pos2,
    weight: IconWeight,
    color: Color32,
) {
    paint_scaled(painter, icon, center, 1.0, weight, color);
}

pub(crate) fn paint_scaled(
    painter: &Painter,
    icon: Icon,
    center: Pos2,
    scale: f32,
    weight: IconWeight,
    color: Color32,
) {
    let mut shapes = Vec::new();
    collect_shapes(icon, center, scale, weight, color, &mut shapes);
    for shape in shapes {
        painter.add(shape);
    }
}

pub(crate) fn build_shape(
    icon: Icon,
    center: Pos2,
    scale: f32,
    weight: IconWeight,
    color: Color32,
) -> Shape {
    let mut shapes = Vec::new();
    collect_shapes(icon, center, scale, weight, color, &mut shapes);
    Shape::Vec(shapes)
}

pub(crate) fn recolor_shape(shape: &mut Shape, color: Color32) {
    match shape {
        Shape::Vec(shapes) => {
            for s in shapes {
                recolor_shape(s, color);
            }
        }
        Shape::Path(path) => {
            if path.stroke.width > 0.0 {
                path.stroke.color = epaint::ColorMode::Solid(color);
            }
            if path.fill != Color32::TRANSPARENT {
                path.fill = color;
            }
        }
        Shape::LineSegment { stroke, .. } => {
            stroke.color = color;
        }
        Shape::Circle(circle) => {
            if circle.fill != Color32::TRANSPARENT {
                circle.fill = color;
            }
            if circle.stroke.width > 0.0 {
                circle.stroke.color = color;
            }
        }
        _ => {}
    }
}

fn push_round_polyline(out: &mut Vec<Shape>, pts: Vec<Pos2>, stroke: Stroke) {
    let cap_r = (stroke.width * 0.5).max(0.4);
    if let Some(&first) = pts.first() {
        out.push(Shape::circle_filled(first, cap_r, stroke.color));
    }
    if let Some(&last) = pts.last() {
        out.push(Shape::circle_filled(last, cap_r, stroke.color));
    }
    out.push(Shape::line(pts, stroke));
}

fn push_round_segment(out: &mut Vec<Shape>, a: Pos2, b: Pos2, stroke: Stroke) {
    let cap_r = (stroke.width * 0.5).max(0.4);
    out.push(Shape::circle_filled(a, cap_r, stroke.color));
    out.push(Shape::circle_filled(b, cap_r, stroke.color));
    out.push(Shape::line_segment([a, b], stroke));
}

fn push_arc_points(
    pts: &mut Vec<Pos2>,
    arc_center: Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    steps: usize,
) {
    let steps = steps.max(1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start_angle + (end_angle - start_angle) * t;
        pts.push(arc_center + vec2(angle.cos() * radius, angle.sin() * radius));
    }
}

fn rounded_rect_points(center: Pos2, w: f32, h: f32, r: f32, scale: f32) -> Vec<Pos2> {
    let pt = |x: f32, y: f32| center + vec2(x * scale, y * scale);
    let hw = w * 0.5;
    let hh = h * 0.5;
    let r = r.min(hw).min(hh);
    let mut pts = Vec::with_capacity(20);

    push_arc_points(
        &mut pts,
        pt(-hw + r, -hh + r),
        r * scale,
        -std::f32::consts::PI,
        -FRAC_PI_2,
        4,
    );
    push_arc_points(&mut pts, pt(hw - r, -hh + r), r * scale, -FRAC_PI_2, 0.0, 4);
    push_arc_points(&mut pts, pt(hw - r, hh - r), r * scale, 0.0, FRAC_PI_2, 4);
    push_arc_points(
        &mut pts,
        pt(-hw + r, hh - r),
        r * scale,
        FRAC_PI_2,
        std::f32::consts::PI,
        4,
    );
    pts
}

fn collect_shapes(
    icon: Icon,
    center: Pos2,
    scale: f32,
    weight: IconWeight,
    color: Color32,
    out: &mut Vec<Shape>,
) {
    let pt = |x: f32, y: f32| center + vec2(x * scale, y * scale);
    let stroke = Stroke::new(weight.stroke_width(), color);

    match icon {
        Icon::Repeat => {
            let mut top = vec![pt(-4.8, -0.6)];
            push_arc_points(
                &mut top,
                pt(-3.0, -1.8),
                1.8 * scale,
                std::f32::consts::PI,
                std::f32::consts::PI + FRAC_PI_2,
                4,
            );
            top.push(pt(3.8, -3.6));
            push_round_polyline(out, top, stroke);
            push_round_polyline(
                out,
                vec![pt(2.0, -5.4), pt(4.0, -3.6), pt(2.0, -1.8)],
                stroke,
            );

            let mut bot = vec![pt(4.8, 0.6)];
            push_arc_points(&mut bot, pt(3.0, 1.8), 1.8 * scale, 0.0, FRAC_PI_2, 4);
            bot.push(pt(-3.8, 3.6));
            push_round_polyline(out, bot, stroke);
            push_round_polyline(
                out,
                vec![pt(-2.0, 1.8), pt(-4.0, 3.6), pt(-2.0, 5.4)],
                stroke,
            );
        }
        Icon::EditPencil => {
            out.push(Shape::closed_line(
                vec![
                    pt(-4.6, 4.6),
                    pt(-4.0, 1.8),
                    pt(1.9, -4.1),
                    pt(2.6, -4.45),
                    pt(3.4, -4.3),
                    pt(4.1, -3.6),
                    pt(4.3, -2.8),
                    pt(4.1, -1.9),
                    pt(-1.8, 4.0),
                ],
                stroke,
            ));
            out.push(Shape::line_segment([pt(0.6, -2.8), pt(2.8, -0.6)], stroke));
        }
        Icon::Calendar => {
            out.push(Shape::closed_line(
                rounded_rect_points(center, 10.8, 9.4, 2.0, scale),
                stroke,
            ));
            out.push(Shape::line_segment([pt(-5.0, -1.0), pt(5.0, -1.0)], stroke));
            push_round_segment(out, pt(-2.5, -5.6), pt(-2.5, -3.2), stroke);
            push_round_segment(out, pt(2.5, -5.6), pt(2.5, -3.2), stroke);
        }
        Icon::ChevronLeft => {
            push_round_polyline(
                out,
                vec![pt(2.6, -4.8), pt(-2.4, 0.0), pt(2.6, 4.8)],
                stroke,
            );
        }
        Icon::ChevronRight => {
            push_round_polyline(
                out,
                vec![pt(-2.6, -4.8), pt(2.4, 0.0), pt(-2.6, 4.8)],
                stroke,
            );
        }
        Icon::ChevronUp => {
            push_round_polyline(
                out,
                vec![pt(-3.5, 1.8), pt(0.0, -1.8), pt(3.5, 1.8)],
                stroke,
            );
        }
        Icon::ChevronDown => {
            push_round_polyline(
                out,
                vec![pt(-3.5, -1.8), pt(0.0, 1.8), pt(3.5, -1.8)],
                stroke,
            );
        }
        Icon::Dismiss => {
            push_round_segment(out, pt(-3.5, -3.5), pt(3.5, 3.5), stroke);
            push_round_segment(out, pt(3.5, -3.5), pt(-3.5, 3.5), stroke);
        }
        Icon::Plus => {
            push_round_segment(out, pt(-4.2, 0.0), pt(4.2, 0.0), stroke);
            push_round_segment(out, pt(0.0, -4.2), pt(0.0, 4.2), stroke);
        }
        Icon::Minus => {
            push_round_segment(out, pt(-4.2, 0.0), pt(4.2, 0.0), stroke);
        }
        Icon::OverdueAlert => {
            out.push(Shape::circle_stroke(center, 5.4 * scale, stroke));
            push_round_segment(out, pt(0.0, -2.5), pt(0.0, 0.5), stroke);
            out.push(Shape::circle_filled(
                pt(0.0, 2.7),
                (0.95 * scale).max(0.8),
                color,
            ));
        }
        Icon::Import => {
            push_round_segment(out, pt(0.0, -4.8), pt(0.0, 1.4), stroke);
            push_round_polyline(
                out,
                vec![pt(-2.5, -1.0), pt(0.0, 1.5), pt(2.5, -1.0)],
                stroke,
            );
            push_round_polyline(
                out,
                vec![
                    pt(-4.6, 1.4),
                    pt(-4.6, 3.8),
                    pt(-3.8, 4.6),
                    pt(3.8, 4.6),
                    pt(4.6, 3.8),
                    pt(4.6, 1.4),
                ],
                stroke,
            );
        }
        Icon::Bell => {
            push_round_polyline(
                out,
                vec![
                    pt(-4.2, 2.2),
                    pt(-3.2, 0.8),
                    pt(-3.2, -1.4),
                    pt(-2.1, -3.4),
                    pt(0.0, -4.2),
                    pt(2.1, -3.4),
                    pt(3.2, -1.4),
                    pt(3.2, 0.8),
                    pt(4.2, 2.2),
                    pt(-4.2, 2.2),
                ],
                stroke,
            );
            push_round_polyline(
                out,
                vec![pt(-1.2, 3.6), pt(0.0, 4.3), pt(1.2, 3.6)],
                stroke,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_icons_build_non_empty_shapes_and_recolor_cleanly() {
        for icon in Icon::ALL {
            let mut shape = build_shape(icon, pos2(50.0, 50.0), 1.0, IconWeight::Regular, INK);
            let Shape::Vec(ref parts) = shape else {
                panic!("expected Shape::Vec");
            };
            assert!(!parts.is_empty(), "{icon:?} should produce shapes");
            recolor_shape(&mut shape, RED);
        }
    }
}
