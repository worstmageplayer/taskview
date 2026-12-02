use super::*;

pub(super) const YEAR_GAP: f32 = 16.0;
const YEAR_HEADING: f32 = PERIOD_HEADING;

pub(super) struct YearLayout {
    pub(super) cards: Vec<Rect>,
    pub(super) left: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

impl YearLayout {
    pub(super) fn new(year: i32, width: f32) -> Self {
        let columns = (((width + YEAR_GAP) / (205.0 + YEAR_GAP)) as usize).clamp(2, 4);
        let card_width = ((width - YEAR_GAP * (columns - 1) as f32) / columns as f32).min(300.0);
        let grid_width = columns as f32 * card_width + (columns - 1) as f32 * YEAR_GAP;
        let left = ((width - grid_width) / 2.0).max(0.0);
        let mut y = YEAR_HEADING;
        let mut cards = Vec::with_capacity(12);
        for row in 0..12_usize.div_ceil(columns) {
            let first = row * columns;
            let months = first..(first + columns).min(12);
            let row_height = months
                .clone()
                .filter_map(|n| Date::from_ymd_opt(year, n as u32 + 1, 1))
                .map(year_month_height)
                .fold(0.0_f32, f32::max);
            for n in months {
                let col = n - first;
                cards.push(Rect::from_min_size(
                    pos2(left + col as f32 * (card_width + YEAR_GAP), y),
                    vec2(card_width, row_height),
                ));
            }
            y += row_height + YEAR_GAP;
        }
        Self {
            cards,
            left,
            width: grid_width,
            height: y - YEAR_GAP + 36.0,
        }
    }
}

impl CalendarApp {
    pub(super) fn years(
        &mut self,
        ui: &mut Ui,
        count_on: &impl Fn(Date) -> usize,
        event_colors_on: &impl Fn(Date) -> Vec<EventColor>,
        actions: &mut Vec<Action>,
    ) {
        let width = ui.available_width();
        let anchor = self.calendar_scroll.as_ref().map(|scroll| scroll.anchor);
        if self
            .calendar_scroll
            .as_ref()
            .is_some_and(CalendarScroll::starting_period)
            && self.selected.year() - self.year_start >= 3
            && self.year_start < 9995
            && let Some(current) = self.year_offset
        {
            let shift = (9995 - self.year_start).min(2) as usize;
            if self.year_heights.len() > shift {
                let removed = self.year_heights[..shift].iter().sum::<f32>();
                if current >= removed {
                    self.year_start += shift as i32;
                    self.year_offset = Some(current - removed);
                    self.year_heights.clear();
                }
            }
        }
        let count = (10000 - self.year_start).min(5);
        let layouts: Vec<_> = (0..count)
            .map(|n| YearLayout::new(self.year_start + n, width))
            .collect();
        let heights: Vec<_> = layouts.iter().map(|l| l.height).collect();
        let offsets = row_offsets(&heights);
        let total = offsets.last().copied().unwrap_or(0.0);
        let mut offset = match self.year_offset.take() {
            Some(offset) => remap_year_offset(offset, &self.year_heights, &heights),
            None => {
                let n = (self.selected.year() - self.year_start) as usize;
                let mut offset = offsets[n];
                if self.reveal_stage.is_some() || self.stage_zoom.is_some() {
                    let card = layouts[n].cards[self.selected.month0() as usize];
                    offset += (card.bottom() - ui.available_height() + 12.0).max(0.0);
                }
                offset
            }
        };
        if let Some(anchor) = anchor {
            let n = (self.selected.year() - self.year_start) as usize;
            let goal = if anchor == CalendarAnchor::Period {
                offsets[n]
            } else {
                let card = layouts[n].cards[self.selected.month0() as usize];
                offsets[n] + (card.bottom() + 12.0 - ui.available_height()).clamp(0.0, card.top())
            };
            offset = self.calendar_scroll_offset(ui, offset, goal, total);
        }
        self.year_heights = heights;
        let result = ScrollArea::vertical()
            .id_salt("years")
            .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, false])
            .vertical_scroll_offset(offset)
            .show_viewport(ui, |ui, view| {
                ui.set_min_height(total);
                let origin = ui.min_rect().min;
                for (n, layout) in layouts.iter().enumerate() {
                    let year = self.year_start + n as i32;
                    let at = origin + vec2(0.0, offsets[n]);
                    for (m, card) in layout.cards.iter().enumerate() {
                        if let Some(date) = Date::from_ymd_opt(year, m as u32 + 1, 1) {
                            year_card_geometry(ui, date, card.translate(at.to_vec2()));
                        }
                    }
                    if offsets[n + 1] < view.min.y || offsets[n] > view.max.y {
                        continue;
                    }
                    let year = self.year_start + n as i32;
                    let at = origin + vec2(0.0, offsets[n]);
                    for (m, card) in layout.cards.iter().enumerate() {
                        let card = card.translate(at.to_vec2());
                        if card.intersects(ui.clip_rect())
                            && let Some(date) = Date::from_ymd_opt(year, m as u32 + 1, 1)
                        {
                            self.visible_cards.insert(date, card);
                        }
                    }
                    draw_year(
                        ui,
                        count_on,
                        event_colors_on,
                        year,
                        self.today,
                        self.selected,
                        at,
                        layout,
                        actions,
                    );
                }
            });
        components::paint_scroll_edge_fades(
            ui.painter(),
            result.inner_rect,
            PAPER,
            true,
            false,
            result.state.clamped_offset().y,
            result.content_size.y,
        );
        let top = result.state.clamped_offset().y;
        self.year_offset = Some(top);
        if anchor.is_some() {
            return;
        }
        let n = offsets
            .partition_point(|y| *y <= top)
            .saturating_sub(1)
            .min(layouts.len() - 1);
        let year = self.year_start + n as i32;
        if self.stage_zoom.is_none() {
            self.selected = self
                .selected
                .with_year(year)
                .unwrap_or_else(|| Date::from_ymd_opt(year, 2, 28).unwrap_or(self.selected));
        }
        if top < 150.0 && self.year_start > 1 {
            let start = (self.year_start - 2).max(1);
            let extra: f32 = (start..self.year_start)
                .map(|y| YearLayout::new(y, width).height)
                .sum();
            self.year_start = start;
            self.year_offset = Some(top + extra);
            self.year_heights.clear();
        } else if top + result.inner_rect.height() > total - 150.0 && self.year_start < 9995 {
            let shift = (9995 - self.year_start).min(2) as usize;
            self.year_start += shift as i32;
            self.year_offset = Some((top - offsets[shift]).max(0.0));
            self.year_heights.clear();
        }
    }
}

fn row_offsets(heights: &[f32]) -> Vec<f32> {
    let mut offsets = Vec::with_capacity(heights.len() + 1);
    let mut total = 0.0;
    offsets.push(total);
    for &height in heights {
        total += height;
        offsets.push(total);
    }
    offsets
}

fn remap_year_offset(offset: f32, old: &[f32], new: &[f32]) -> f32 {
    if old.is_empty() || old == new {
        return offset;
    }
    let offsets = row_offsets(old);
    let n = offsets
        .partition_point(|y| *y <= offset)
        .saturating_sub(1)
        .min(new.len() - 1)
        .min(old.len() - 1);
    let fraction = ((offset - offsets[n]) / old[n]).clamp(0.0, 1.0);
    new.iter().take(n).sum::<f32>() + fraction * new[n]
}

#[allow(clippy::too_many_arguments)]
fn draw_year(
    ui: &mut Ui,
    count_on: &impl Fn(Date) -> usize,
    event_colors_on: &impl Fn(Date) -> Vec<EventColor>,
    year: i32,
    today: Date,
    selected: Date,
    origin: Pos2,
    layout: &YearLayout,
    actions: &mut Vec<Action>,
) {
    let heading = Rect::from_min_size(origin + vec2(layout.left, 10.0), vec2(layout.width, 34.0));
    element(ui, ElementId::Year(year), |ui| {
        paint_aligned_text(
            ui,
            heading.left_center(),
            Align2::LEFT_CENTER,
            year.to_string(),
            strong_font(27.0),
            INK,
        );
    });
    for (n, card) in layout.cards.iter().enumerate() {
        let rect = card.translate(origin.to_vec2());
        if ui.is_rect_visible(rect)
            && let Some(date) = Date::from_ymd_opt(year, n as u32 + 1, 1)
        {
            mini_month(
                ui,
                count_on,
                event_colors_on,
                date,
                today,
                Some(selected),
                rect,
                actions,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn mini_month(
    ui: &mut Ui,
    count_on: &impl Fn(Date) -> usize,
    event_colors_on: &impl Fn(Date) -> Vec<EventColor>,
    date: Date,
    today: Date,
    selected: Option<Date>,
    rect: Rect,
    actions: &mut Vec<Action>,
) {
    month_section(ui, date, rect);
    let response = ui
        .interact(
            rect,
            ui.scope_id().with(("year_month", date)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            ui.is_enabled(),
            format!("Open {}", date.format("%B %Y")),
        )
    });
    element(ui, ElementId::MonthSurface(date), |ui| {
        let fill = motion::background(ui, &response, BASE, HOVER, PRESSED);
        ui.painter().rect_filled(rect, PANEL_RADIUS, fill);
    });
    if response.has_focus() {
        components::focus_radius(ui.ctx(), response.id, PANEL_RADIUS);
    }
    if response.clicked() {
        actions.push(Action::Month(date));
    }
    element(ui, ElementId::MonthName(date), |ui| {
        ui.painter().add(year_month_title(ui, rect, date));
    });
    for column in 0..7 {
        element(ui, ElementId::Weekday(date, column), |ui| {
            ui.painter().add(year_month_weekday(ui, rect, column));
        });
    }
    for (d, marker) in year_date_markers(rect, date) {
        date_geometry(ui, d, marker, None, today);
        let count = count_on(d);
        let event_colors = event_colors_on(d);
        DateMarker::YEAR.paint(ui, d, marker, d == today, selected == Some(d));
        if !event_colors.is_empty() {
            if count > 0 {
                let dot_radius = 2.0;
                let pitch = 4.8;
                for (i, &color) in event_colors.iter().take(3).enumerate() {
                    let dot_center =
                        pos2(marker.right() + 1.0, marker.top() + 3.0 + i as f32 * pitch);
                    ui.painter()
                        .circle_filled(dot_center, dot_radius, theme::event_color(color));
                }
            } else {
                let dot_radius = if event_colors.len() == 1 { 2.6 } else { 2.2 };
                let pitch = 6.0;
                let n = event_colors.len().min(3);
                let start_x = marker.center().x - (n.saturating_sub(1) as f32) * pitch * 0.5;
                let y = marker.center().y + 14.0;
                for (i, &color) in event_colors.iter().take(3).enumerate() {
                    let dot_center = pos2(start_x + i as f32 * pitch, y);
                    ui.painter()
                        .circle_filled(dot_center, dot_radius, theme::event_color(color));
                }
            }
        }
        if count > 0 {
            let overdue = d < today;
            let (badge, fill, text) = year_task_badge(ui, marker, count, overdue);
            badge_geometry(ui, d, badge, count, overdue);
            element(ui, ElementId::TaskBadge(d), |ui| {
                ui.painter().rect_filled(badge, CARD_RADIUS, fill)
            });
            element(ui, ElementId::TaskCount(d), |ui| ui.painter().add(text));
            ui.interact(badge, ui.scope_id().with(("year_count", d)), Sense::hover())
                .on_hover_text(format!(
                    "{count} Unfinished Task{} · {}",
                    if count == 1 { "" } else { "s" },
                    d.format("%A, %-d %B")
                ));
        }
    }
}
