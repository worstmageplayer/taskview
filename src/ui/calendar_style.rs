//! Calendar shapes shared by the live views and transition preparation.
use super::{
    DAY_PADDING, Stage, WEEKDAYS, aligned_galley,
    theme::*,
    transition::{ElementId, element},
};
use crate::model::Date;
use chrono::Datelike;
use eframe::egui::*;

pub(super) fn month_weekday(ui: &Ui, header: Rect, index: usize) -> Shape {
    let col_left = super::month::month_column_edges(
        header.left(),
        header.width(),
        ui.ctx().pixels_per_point(),
    )[index]
        .0;
    let center = pos2(
        col_left + DAY_PADDING + 0.5 * DateMarker::MONTH.size.x,
        header.center().y,
    );
    let text =
        ui.painter()
            .layout_no_wrap(WEEKDAYS[index].into(), FontId::proportional(12.0), MUTED);
    aligned_galley(center, Align2::CENTER_CENTER, text, MUTED)
}

const YEAR_MONTH_INSET: f32 = 16.0;
const YEAR_FIRST_DATE: f32 = 74.0;
const YEAR_WEEK_PITCH: f32 = 37.0;
const YEAR_BADGE_OFFSET: f32 = 18.0;
const YEAR_BADGE_HEIGHT: f32 = 14.0;
const YEAR_BOTTOM_INSET: f32 = 14.0;

fn year_month_weeks(first: Date) -> (u32, u32) {
    let last_day = (28..=31)
        .rev()
        .find(|day| first.with_day(*day).is_some())
        .unwrap_or(28);
    let last_week = (first.weekday().num_days_from_monday() + last_day - 1) / 7;
    (last_day, last_week)
}

const YEAR_FOOTER: f32 = YEAR_BADGE_OFFSET + YEAR_BADGE_HEIGHT / 2.0 + YEAR_BOTTOM_INSET;

pub(super) fn year_month_height(date: Date) -> f32 {
    let (_, last_week) = year_month_weeks(date);
    YEAR_FIRST_DATE + last_week as f32 * YEAR_WEEK_PITCH + YEAR_FOOTER
}

pub(super) fn year_month_title(ui: &Ui, rect: Rect, date: Date) -> Shape {
    let text = ui
        .painter()
        .layout_no_wrap(date.format("%B").to_string(), strong_font(18.0), INK);
    aligned_galley(
        rect.min + vec2(YEAR_MONTH_INSET, 23.0),
        Align2::LEFT_CENTER,
        text,
        INK,
    )
}

fn year_column_x(rect: Rect, column: u32) -> f32 {
    let pitch = (rect.width() - 2.0 * YEAR_MONTH_INSET) / 7.0;
    rect.left() + YEAR_MONTH_INSET + (column as f32 + 0.5) * pitch
}

pub(super) fn year_month_weekday(ui: &Ui, rect: Rect, column: u32) -> Shape {
    let text = ui.painter().layout_no_wrap(
        (if rect.width() < 250.0 {
            &WEEKDAYS[column as usize][..2]
        } else {
            WEEKDAYS[column as usize]
        })
        .into(),
        FontId::proportional(11.0),
        MUTED,
    );
    aligned_galley(
        pos2(year_column_x(rect, column), rect.top() + 49.0),
        Align2::CENTER_CENTER,
        text,
        MUTED,
    )
}

pub(super) fn year_date_markers(rect: Rect, first: Date) -> impl Iterator<Item = (Date, Rect)> {
    let (last_day, _) = year_month_weeks(first);
    let first_column = first.weekday().num_days_from_monday();
    (1..=last_day).filter_map(move |day| {
        let date = first.with_day(day)?;
        let cell = first_column + day - 1;
        let center = pos2(
            year_column_x(rect, cell % 7),
            rect.top() + YEAR_FIRST_DATE + (cell / 7) as f32 * YEAR_WEEK_PITCH,
        );
        Some((date, Rect::from_center_size(center, DateMarker::YEAR.size)))
    })
}

pub(super) fn year_task_badge(
    ui: &Ui,
    marker: Rect,
    count: usize,
    overdue: bool,
) -> (Rect, Color32, Shape) {
    let color = if overdue { RED } else { INK };
    let fill = if overdue { ERROR_FILL } else { TASK_FILL };
    let text = ui.painter().layout_no_wrap(
        count.to_string(),
        FontId::proportional(if count > 999 { 8.0 } else { 10.0 }),
        color,
    );
    let badge = Rect::from_center_size(
        marker.center() + vec2(0.0, YEAR_BADGE_OFFSET),
        vec2((text.size().x + 8.0).max(18.0), YEAR_BADGE_HEIGHT),
    );
    (
        badge,
        fill,
        aligned_galley(badge.center(), Align2::CENTER_CENTER, text, color),
    )
}

pub(super) fn month_day_fill(date: Date) -> Color32 {
    match date.weekday() {
        chrono::Weekday::Sat | chrono::Weekday::Sun => WEEKEND,
        _ => BASE,
    }
}

pub(super) fn day_surface(rect: Rect, fill: Color32, stage: Stage) -> Shape {
    if stage == Stage::Month {
        return Shape::rect_filled(rect, 0, fill);
    }
    let stroke = Stroke::new(1.0, LINE);
    epaint::RectShape::new(rect, PANEL_RADIUS, fill, stroke, StrokeKind::Inside).into()
}

pub(super) struct DateMarker {
    pub(super) size: Vec2,
    font_size: f32,
}

impl DateMarker {
    pub(super) const YEAR: Self = Self {
        size: vec2(24.0, 20.0),
        font_size: 14.0,
    };
    pub(super) const MONTH: Self = Self {
        size: vec2(40.0, 28.0),
        font_size: 14.0,
    };
    pub(super) const DAY: Self = Self {
        size: vec2(48.0, 34.0),
        font_size: 22.0,
    };

    pub(super) fn highlight(rect: Rect, today: bool) -> Shape {
        Shape::rect_filled(
            rect,
            DATE_MARKER_RADIUS,
            if today { ACCENT } else { SELECTION },
        )
    }

    pub(super) fn number(&self, ui: &Ui, date: Date, rect: Rect, today: bool) -> Shape {
        let color = if today { ON_ACCENT } else { INK };
        let font = if today {
            strong_font(self.font_size)
        } else {
            FontId::proportional(self.font_size)
        };
        let text = ui
            .painter()
            .layout_no_wrap(date.day().to_string(), font, color);
        aligned_galley(rect.center(), Align2::CENTER_CENTER, text, color)
    }

    pub(super) fn paint(&self, ui: &mut Ui, date: Date, rect: Rect, today: bool, selected: bool) {
        if today || selected {
            element(ui, ElementId::Highlight(date), |ui| {
                ui.painter().add(Self::highlight(rect, today))
            });
        }
        element(ui, ElementId::DayNumber(date), |ui| {
            ui.painter().add(self.number(ui, date, rect, today))
        });
    }
}
