use super::theme::*;
use super::{
    Action, Rows, TASK_GAP, TaskCompletions, TaskReveal, TaskView, components, draw_row,
    draw_timeline_event, draw_timeline_reminder, draw_timeline_task, event_height, motion,
    paint_aligned_text, reminder_height, task_height,
};
use crate::model::{Date, DayItem, Store, Time};
use crate::worker::Snapshot;
use chrono::Timelike;
use eframe::egui::{self, *};
use std::time::Duration as StdDuration;

pub(super) const HOUR_HEIGHT: f32 = 80.0;
pub(super) const MIN_SLOT_MINUTES: u16 = 30;
pub(super) const PINNED_COLLAPSED_LIMIT: usize = 3;
pub(super) const HOVER_INTENT_DELAY: f64 = 0.12;
pub(super) const EXPAND_DURATION: f64 = 0.16;
const MIN_SLOT_HEIGHT: f32 = (MIN_SLOT_MINUTES as f32 / 60.0) * HOUR_HEIGHT;
const TIMELINE_PAD_Y: f32 = 12.0;
const GUTTER_WIDTH: f32 = 52.0;
const COLUMN_GAP: f32 = 4.0;
const PINNED_TOGGLE_HEIGHT: f32 = 28.0;
const PINNED_DIVIDER_GAP: f32 = 8.0;
const PINNED_COLLAPSED_MAX_RATIO: f32 = 0.38;
const PINNED_EXPANDED_MAX_RATIO: f32 = 0.68;
const PINNED_MIN_TIMELINE_HEIGHT: f32 = 180.0;

pub(super) struct DayRenderCtx<'a> {
    pub(super) selected: Date,
    pub(super) today: Date,
    pub(super) now_time: Time,
    pub(super) snapshot: &'a Snapshot,
    pub(super) completions: &'a TaskCompletions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TimelineInput {
    pub(super) item: DayItem,
    pub(super) start_min: u16,
    pub(super) end_min: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TimelinePlacement {
    pub(super) item: DayItem,
    pub(super) start_min: u16,
    pub(super) end_min: u16,
    pub(super) col: usize,
    pub(super) total_cols: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ActiveExpansion {
    pub(super) item: DayItem,
    pub(super) end_min: u16,
    pub(super) extra: f32,
}

pub(super) fn item_time_span(item: DayItem, store: &Store, date: Date) -> Option<(u16, u16)> {
    match item {
        DayItem::Event(id) => {
            let e = store.events.get(&id)?;
            let (start, end) = e.day_time_span(date)?;
            let clamped_end = end
                .unwrap_or_else(|| start.saturating_add(MIN_SLOT_MINUTES))
                .max(start.saturating_add(MIN_SLOT_MINUTES))
                .min(24 * 60);
            Some((start.min(24 * 60), clamped_end))
        }
        DayItem::Reminder(id) => {
            let r = store.reminders.get(&id)?;
            let (_, time) = r.effective_local_date_time();
            let tm = time?;
            let start = (tm.hour() * 60 + tm.minute()) as u16;
            let end = start.saturating_add(MIN_SLOT_MINUTES).min(24 * 60);
            Some((start, end))
        }
        DayItem::Task(id) => {
            let t = store.tasks.get(&id)?;
            let tm = t.effective_local_time()?;
            let start = (tm.hour() * 60 + tm.minute()) as u16;
            let end = start.saturating_add(MIN_SLOT_MINUTES).min(24 * 60);
            Some((start, end))
        }
    }
}

pub(super) fn layout_timeline_entries(entries: &[TimelineInput]) -> Vec<TimelinePlacement> {
    let mut out = Vec::with_capacity(entries.len());
    let mut cluster_start = 0;
    while cluster_start < entries.len() {
        let mut cluster_end_min = entries[cluster_start].end_min;
        let mut cluster_end = cluster_start + 1;
        while cluster_end < entries.len() && entries[cluster_end].start_min < cluster_end_min {
            cluster_end_min = cluster_end_min.max(entries[cluster_end].end_min);
            cluster_end += 1;
        }
        let mut col_ends: Vec<u16> = Vec::new();
        let mut assigned: Vec<(TimelineInput, usize)> =
            Vec::with_capacity(cluster_end - cluster_start);
        for &entry in &entries[cluster_start..cluster_end] {
            let col = if let Some(c) = col_ends.iter().position(|&end| end <= entry.start_min) {
                col_ends[c] = entry.end_min;
                c
            } else {
                col_ends.push(entry.end_min);
                col_ends.len() - 1
            };
            assigned.push((entry, col));
        }
        let total_cols = col_ends.len().max(1);
        for (entry, col) in assigned {
            out.push(TimelinePlacement {
                item: entry.item,
                start_min: entry.start_min,
                end_min: entry.end_min,
                col,
                total_cols,
            });
        }
        cluster_start = cluster_end;
    }
    out
}

pub(super) fn rest_slot_height(placement: TimelinePlacement) -> f32 {
    let span_min = placement.end_min.saturating_sub(placement.start_min);
    ((span_min as f32 / 60.0) * HOUR_HEIGHT).max(MIN_SLOT_HEIGHT)
}

pub(super) fn minute_y(min: u16, expansion: Option<ActiveExpansion>) -> f32 {
    let base = (min.min(24 * 60) as f32 / 60.0) * HOUR_HEIGHT;
    match expansion {
        Some(exp) if min >= exp.end_min => base + exp.extra,
        _ => base,
    }
}

pub(super) fn placement_vertical_span(
    placement: TimelinePlacement,
    expansion: Option<ActiveExpansion>,
) -> (f32, f32) {
    let base_y = (placement.start_min as f32 / 60.0) * HOUR_HEIGHT;
    let rest_h = rest_slot_height(placement);
    match expansion {
        Some(exp) if exp.item == placement.item => (base_y, rest_h + exp.extra),
        Some(exp) if placement.start_min >= exp.end_min => (base_y + exp.extra, rest_h),
        _ => (base_y, rest_h),
    }
}

pub(super) fn y_to_half_hour(rel_y: f32, expansion: Option<ActiveExpansion>) -> Option<u16> {
    let total = 24.0 * HOUR_HEIGHT + expansion.map_or(0.0, |e| e.extra);
    if rel_y < 0.0 || rel_y >= total {
        return None;
    }
    let adjusted = match expansion {
        Some(exp) => {
            let cut = (exp.end_min as f32 / 60.0) * HOUR_HEIGHT;
            if rel_y >= cut + exp.extra {
                rel_y - exp.extra
            } else if rel_y >= cut {
                (cut - 1.0).max(0.0)
            } else {
                rel_y
            }
        }
        None => rel_y,
    };
    Some(((adjusted / (HOUR_HEIGHT * 0.5)).floor() as u16).min(47))
}

pub(super) fn slot_times_for_half_hour(half_hour: u16) -> (Time, Option<Time>) {
    let start_min = (half_hour * 30).min(23 * 60 + 30);
    let start = Time::from_hms_opt((start_min / 60) as u32, (start_min % 60) as u32, 0).unwrap();
    let end_min = (start_min + 60).min(23 * 60 + 59);
    let end = Time::from_hms_opt((end_min / 60) as u32, (end_min % 60) as u32, 0);
    (start, end)
}

#[derive(Default)]
pub(super) struct DayTimelineState {
    pub(super) placements: Vec<TimelinePlacement>,
    pub(super) pinned_expanded: bool,
    pub(super) scroll_date: Option<Date>,
    pub(super) scroll_top: f32,
    pub(super) revealed_item: Option<DayItem>,
    hover_candidate: Option<(DayItem, f64)>,
    pub(super) active_expansion: Option<ActiveExpansion>,
    anim_start_extra: f32,
    anim_target_extra: f32,
    anim_started: Option<f64>,
}

impl DayTimelineState {
    pub(super) fn set_items(&mut self, date: Date, store: &Store, items: &[DayItem]) {
        if self.scroll_date != Some(date) {
            self.pinned_expanded = false;
            self.revealed_item = None;
            self.hover_candidate = None;
            self.active_expansion = None;
            self.anim_start_extra = 0.0;
            self.anim_target_extra = 0.0;
            self.anim_started = None;
        }
        let mut inputs = Vec::new();
        for &item in items {
            if let Some((start_min, end_min)) = item_time_span(item, store, date) {
                inputs.push(TimelineInput {
                    item,
                    start_min,
                    end_min,
                });
            }
        }
        self.placements = layout_timeline_entries(&inputs);
        if let Some(exp) = self.active_expansion
            && !self.placements.iter().any(|p| p.item == exp.item)
        {
            self.active_expansion = None;
            self.anim_started = None;
        }
        if let Some(rev) = self.revealed_item
            && !self.placements.iter().any(|p| p.item == rev)
        {
            self.revealed_item = None;
        }
    }

    fn card_focus_id(ui: &Ui, item: DayItem, date: Date) -> egui::Id {
        match item {
            DayItem::Event(id) => ui
                .scope_id()
                .with((TaskView::Day.salt(), "event", id, date)),
            DayItem::Reminder(id) => ui.scope_id().with((TaskView::Day.salt(), "reminder", id)),
            DayItem::Task(id) => ui.scope_id().with((TaskView::Day.salt(), id)),
        }
    }

    fn full_item_height(
        ui: &Ui,
        item: DayItem,
        width: f32,
        today: Date,
        snapshot: &Snapshot,
    ) -> f32 {
        match item {
            DayItem::Event(id) => snapshot.store.events.get(&id).map_or(0.0, |e| {
                event_height(ui, e, width, today, false, true, TaskView::Day)
            }),
            DayItem::Reminder(id) => snapshot.store.reminders.get(&id).map_or(0.0, |r| {
                reminder_height(ui, r, width, today, false, true, TaskView::Day)
            }),
            DayItem::Task(id) => snapshot.store.tasks.get(&id).map_or(0.0, |t| {
                task_height(ui, t, width, today, false, true, TaskView::Day)
            }),
        }
    }

    fn initial_scroll_offset(&self, date: Date, today: Date, now_time: Time) -> f32 {
        let target_min = if date == today {
            ((now_time.hour() * 60 + now_time.minute()) as u16).saturating_sub(60)
        } else if let Some(first) = self.placements.first() {
            first.start_min.saturating_sub(30)
        } else {
            8 * 60
        };
        (target_min as f32 / 60.0) * HOUR_HEIGHT
    }

    fn step_animation(&mut self, ctx: &Context, now: f64, reduced: bool) {
        let Some(started) = self.anim_started else {
            return;
        };
        let Some(mut exp) = self.active_expansion else {
            self.anim_started = None;
            return;
        };
        if reduced || now - started >= EXPAND_DURATION {
            exp.extra = self.anim_target_extra;
            self.anim_started = None;
            self.active_expansion = if exp.extra > 0.25 { Some(exp) } else { None };
            return;
        }
        let raw = ((now - started) / EXPAND_DURATION).clamp(0.0, 1.0) as f32;
        let eased = 1.0 - (1.0 - raw).powi(3);
        exp.extra = lerp(self.anim_start_extra..=self.anim_target_extra, eased);
        self.active_expansion = Some(exp);
        ctx.request_repaint();
    }

    fn set_target_expansion(
        &mut self,
        ctx: &Context,
        now: f64,
        reduced: bool,
        target: Option<(DayItem, u16, f32)>,
    ) {
        match target {
            Some((item, end_min, target_extra)) if target_extra > 0.5 => {
                let same_item = self.active_expansion.is_some_and(|e| e.item == item);
                if same_item && (self.anim_target_extra - target_extra).abs() <= 0.25 {
                    return;
                }
                let start_extra = if same_item {
                    self.active_expansion.map_or(0.0, |e| e.extra)
                } else {
                    0.0
                };
                self.anim_start_extra = start_extra;
                self.anim_target_extra = target_extra;
                if reduced {
                    self.active_expansion = Some(ActiveExpansion {
                        item,
                        end_min,
                        extra: target_extra,
                    });
                    self.anim_started = None;
                } else {
                    self.active_expansion = Some(ActiveExpansion {
                        item,
                        end_min,
                        extra: start_extra,
                    });
                    self.anim_started = Some(now);
                    ctx.request_repaint();
                }
            }
            _ => {
                if self.active_expansion.is_none() || self.anim_target_extra <= 0.25 {
                    return;
                }
                self.anim_start_extra = self.active_expansion.map_or(0.0, |e| e.extra);
                self.anim_target_extra = 0.0;
                if reduced {
                    self.active_expansion = None;
                    self.anim_started = None;
                } else {
                    self.anim_started = Some(now);
                    ctx.request_repaint();
                }
            }
        }
    }

    pub(super) fn render(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        ctx: &DayRenderCtx<'_>,
        day_rows: &mut Rows,
        actions: &mut Vec<Action>,
    ) {
        let mut timeline_top = rect.top();
        if !day_rows.values.is_empty() {
            let pinned_bottom = self.render_pinned_strip(ui, rect, ctx, day_rows, actions);
            let divider_y = pinned_bottom + PINNED_DIVIDER_GAP * 0.5;
            ui.painter().line_segment(
                [pos2(rect.left(), divider_y), pos2(rect.right(), divider_y)],
                Stroke::new(1.0, LINE),
            );
            timeline_top = pinned_bottom + PINNED_DIVIDER_GAP;
        }
        let timeline_rect = Rect::from_min_max(pos2(rect.left(), timeline_top), rect.max);
        if timeline_rect.height() <= 1.0 {
            return;
        }
        self.render_timeline(ui, timeline_rect, ctx, actions);
    }

    fn render_pinned_strip(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        ctx: &DayRenderCtx<'_>,
        day_rows: &mut Rows,
        actions: &mut Vec<Action>,
    ) -> f32 {
        let total = day_rows.values.len();
        if day_rows.reveal.is_some() {
            self.pinned_expanded = true;
        }
        let has_overflow = total > PINNED_COLLAPSED_LIMIT;
        let collapsed = has_overflow && !self.pinned_expanded;
        let visible_count = if collapsed {
            PINNED_COLLAPSED_LIMIT
        } else {
            total
        };
        let max_strip_height = if self.pinned_expanded {
            (rect.height() * PINNED_EXPANDED_MAX_RATIO)
                .min((rect.height() - PINNED_MIN_TIMELINE_HEIGHT).max(96.0))
                .max(96.0)
        } else {
            (rect.height() * PINNED_COLLAPSED_MAX_RATIO).max(96.0)
        };
        let toggle_space = if has_overflow {
            PINNED_TOGGLE_HEIGHT + TASK_GAP
        } else {
            0.0
        };
        let rows_budget = (max_strip_height - toggle_space).max(48.0);
        let width = rect.width();
        day_rows.layout(ui, ctx.snapshot, width, ctx.today, true, TaskView::Day);
        let content_height = (day_rows.offsets[visible_count] - TASK_GAP).max(0.0);
        let needs_scroll = content_height > rows_budget + 0.5;
        let rows_bottom = if !needs_scroll {
            day_rows.scroll_top = 0.0;
            let focus = day_rows.reveal.take().map(|r| r.id);
            for n in 0..visible_count {
                let top = day_rows.offsets[n];
                let bottom = day_rows.offsets[n + 1];
                let h = bottom - top - TASK_GAP;
                if h <= 0.0 {
                    continue;
                }
                let item_rect =
                    Rect::from_min_size(pos2(rect.left(), rect.top() + top), vec2(width, h));
                draw_row(
                    ui,
                    &day_rows.values[n],
                    item_rect,
                    ctx.snapshot,
                    ctx.today,
                    ctx.now_time,
                    0,
                    0,
                    false,
                    true,
                    TaskView::Day,
                    focus,
                    ctx.completions,
                    actions,
                );
            }
            rect.top() + content_height
        } else {
            let rows_rect = Rect::from_min_size(rect.min, vec2(width, rows_budget));
            ui.scope_builder(UiBuilder::new().max_rect(rows_rect), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(rows_rect));
                let reveal = TaskReveal::offset(
                    &mut day_rows.reveal,
                    ui,
                    &day_rows.values[..visible_count],
                    day_rows.scroll_top,
                    content_height,
                    |index| day_rows.offsets[index],
                );
                let mut scroll = ScrollArea::vertical()
                    .id_salt((TaskView::Day.salt(), self.pinned_expanded))
                    .max_height(rows_budget)
                    .auto_shrink([false, false]);
                if let Some((offset, _)) = reveal {
                    scroll = scroll.vertical_scroll_offset(offset);
                }
                let result = scroll.show_viewport(ui, |ui, viewport| {
                    ui.set_min_height(content_height);
                    let origin = ui.min_rect().min;
                    let offsets = &day_rows.offsets[..=visible_count];
                    let start = offsets
                        .partition_point(|y| *y < viewport.min.y - 12.0)
                        .saturating_sub(1);
                    for n in start..visible_count {
                        if day_rows.offsets[n] > viewport.max.y + 12.0 {
                            break;
                        }
                        let top = day_rows.offsets[n];
                        let bottom = day_rows.offsets[n + 1];
                        let h = bottom - top - TASK_GAP;
                        if h <= 0.0 {
                            continue;
                        }
                        let item_rect =
                            Rect::from_min_size(origin + vec2(0.0, top), vec2(width, h));
                        draw_row(
                            ui,
                            &day_rows.values[n],
                            item_rect,
                            ctx.snapshot,
                            ctx.today,
                            ctx.now_time,
                            0,
                            0,
                            false,
                            true,
                            TaskView::Day,
                            reveal.and_then(|(_, focus)| focus),
                            ctx.completions,
                            actions,
                        );
                    }
                });
                components::paint_scroll_edge_fades(
                    ui.painter(),
                    result.inner_rect,
                    BASE,
                    true,
                    true,
                    result.state.clamped_offset().y,
                    result.content_size.y,
                );
                day_rows.record_scroll(ui, result.state, reveal);
            });
            rows_rect.bottom()
        };
        if !has_overflow {
            return rows_bottom;
        }
        let toggle_rect = Rect::from_min_size(
            pos2(rect.left(), rows_bottom + TASK_GAP),
            vec2(width, PINNED_TOGGLE_HEIGHT),
        );
        if collapsed {
            let hidden = total - PINNED_COLLAPSED_LIMIT;
            if self.paint_pinned_toggle(
                ui,
                toggle_rect,
                &format!("+{hidden} more untimed"),
                ctx.selected,
            ) {
                self.pinned_expanded = true;
            }
        } else if self.paint_pinned_toggle(ui, toggle_rect, "Show fewer untimed", ctx.selected) {
            self.pinned_expanded = false;
        }
        toggle_rect.bottom()
    }

    fn paint_pinned_toggle(&self, ui: &mut Ui, rect: Rect, label: &str, selected: Date) -> bool {
        let response = ui
            .interact(
                rect,
                ui.scope_id().with(("day_pinned_toggle", selected)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
        let fill = motion::background(ui, &response, RAIL, HOVER, PRESSED);
        fill.paint(ui.painter(), rect, CONTROL_RADIUS);
        paint_aligned_text(
            ui,
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            strong_font(12.0),
            ACCENT,
        );
        response.clicked()
    }

    fn render_timeline(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        ctx: &DayRenderCtx<'_>,
        actions: &mut Vec<Action>,
    ) {
        let DayRenderCtx {
            selected,
            today,
            now_time,
            snapshot,
            completions,
        } = *ctx;
        let now = ui.input(|i| i.time);
        let reduced = motion::reduced(ui.ctx());
        self.step_animation(ui.ctx(), now, reduced);
        let active_exp = self.active_expansion;

        let mut scroll = ScrollArea::vertical()
            .id_salt("day_timeline_scroll")
            .auto_shrink([false, false]);
        if self.scroll_date != Some(selected) {
            let initial = self.initial_scroll_offset(selected, today, now_time);
            scroll = scroll.vertical_scroll_offset(initial);
            self.scroll_date = Some(selected);
        }

        let mut next_revealed = self.revealed_item;
        let mut next_hover_candidate = self.hover_candidate;
        let mut next_target: Option<(DayItem, u16, f32)> = None;

        let result = ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(rect));
            scroll.show(ui, |ui| {
                let extra_total = active_exp.map_or(0.0, |e| e.extra);
                let total_height = 24.0 * HOUR_HEIGHT + extra_total + 2.0 * TIMELINE_PAD_Y;
                let width = ui.available_width();
                let (canvas, _) = ui.allocate_exact_size(vec2(width, total_height), Sense::hover());
                let track_left = canvas.left() + GUTTER_WIDTH;
                let track_right = (canvas.right() - 8.0).max(track_left + 40.0);
                let track_width = track_right - track_left;
                let track_top = canvas.top() + TIMELINE_PAD_Y;
                let viewport = ui.clip_rect();

                let pointer_pos = ui.input(|i| i.pointer.hover_pos());
                let pointer_in_viewport =
                    pointer_pos.is_some_and(|p| viewport.contains(p) && p.x >= track_left);

                let mut slot_rects = Vec::with_capacity(self.placements.len());
                let mut needed_extras = Vec::with_capacity(self.placements.len());
                for p in &self.placements {
                    let (rel_y, h) = placement_vertical_span(*p, active_exp);
                    let col_w = ((track_width - COLUMN_GAP * (p.total_cols - 1) as f32)
                        / p.total_cols as f32)
                        .max(24.0);
                    let x = track_left + p.col as f32 * (col_w + COLUMN_GAP);
                    let slot_rect = Rect::from_min_size(pos2(x, track_top + rel_y), vec2(col_w, h));
                    let full_h = Self::full_item_height(ui, p.item, col_w, today, snapshot);
                    let extra = (full_h - rest_slot_height(*p)).max(0.0);
                    slot_rects.push(slot_rect);
                    needed_extras.push(extra);
                }

                let focused_idx = self.placements.iter().enumerate().find_map(|(idx, p)| {
                    let id = Self::card_focus_id(ui, p.item, selected);
                    ui.memory(|m| m.has_focus(id)).then_some(idx)
                });
                let hovered_idx = pointer_pos.filter(|p| viewport.contains(*p)).and_then(|pos| {
                    slot_rects.iter().position(|r| r.contains(pos))
                });

                if let Some(idx) = focused_idx {
                    let p = self.placements[idx];
                    next_revealed = Some(p.item);
                    next_hover_candidate = None;
                    if needed_extras[idx] > 0.5 {
                        next_target = Some((p.item, p.end_min, needed_extras[idx]));
                    }
                } else if let Some(idx) = hovered_idx {
                    let p = self.placements[idx];
                    let extra = needed_extras[idx];
                    if extra <= 0.5 {
                        next_revealed = Some(p.item);
                        next_hover_candidate = None;
                    } else if self.revealed_item == Some(p.item) {
                        next_revealed = Some(p.item);
                        next_hover_candidate = None;
                        next_target = Some((p.item, p.end_min, extra));
                    } else {
                        let since = match self.hover_candidate {
                            Some((cand, t)) if cand == p.item => t,
                            _ => now,
                        };
                        if now - since >= HOVER_INTENT_DELAY {
                            next_revealed = Some(p.item);
                            next_hover_candidate = None;
                            next_target = Some((p.item, p.end_min, extra));
                        } else {
                            next_hover_candidate = Some((p.item, since));
                            if let Some(prev_exp) = active_exp
                                && let Some(prev_idx) =
                                    self.placements.iter().position(|c| c.item == prev_exp.item)
                                && needed_extras[prev_idx] > 0.5
                            {
                                next_target = Some((
                                    prev_exp.item,
                                    self.placements[prev_idx].end_min,
                                    needed_extras[prev_idx],
                                ));
                            }
                            let remaining = (HOVER_INTENT_DELAY - (now - since)).max(0.005);
                            ui.ctx()
                                .request_repaint_after(StdDuration::from_secs_f64(remaining));
                        }
                    }
                } else {
                    next_revealed = None;
                    next_hover_candidate = None;
                }

                let hovered_half_hour = if hovered_idx.is_none() && pointer_in_viewport {
                    pointer_pos.and_then(|p| y_to_half_hour(p.y - track_top, active_exp))
                } else {
                    None
                };

                if let Some(hh) = hovered_half_hour {
                    let start_min = hh * 30;
                    let sy = track_top + minute_y(start_min, active_exp);
                    let highlight = Rect::from_min_size(
                        pos2(track_left, sy),
                        vec2(track_width, HOUR_HEIGHT * 0.5),
                    );
                    ui.painter().rect_filled(highlight, 6.0, HOVER);
                }

                let track_rect = Rect::from_min_max(
                    pos2(track_left, track_top),
                    pos2(track_right, track_top + 24.0 * HOUR_HEIGHT + extra_total),
                );
                let bg_resp = ui.interact(
                    track_rect,
                    ui.scope_id().with(("day_timeline_bg", selected)),
                    Sense::click(),
                );
                if bg_resp.clicked()
                    && hovered_idx.is_none()
                    && let Some(pos) = bg_resp.interact_pointer_pos()
                    && let Some(hh) = y_to_half_hour(pos.y - track_top, active_exp)
                {
                    let (start, end) = slot_times_for_half_hour(hh);
                    actions.push(Action::NewEventAt(selected, start, end));
                }

                for hour in 0..=24u16 {
                    let y = track_top + minute_y(hour * 60, active_exp);
                    if y < viewport.min.y - 24.0 || y > viewport.max.y + 24.0 {
                        continue;
                    }
                    ui.painter().line_segment(
                        [pos2(track_left, y), pos2(track_right, y)],
                        Stroke::new(1.0, LINE),
                    );
                    if hour < 24 {
                        paint_aligned_text(
                            ui,
                            pos2(track_left - 8.0, y),
                            Align2::RIGHT_CENTER,
                            format!("{hour:02}:00"),
                            FontId::proportional(11.0),
                            MUTED,
                        );
                    }
                }

                if selected == today {
                    let now_min = (now_time.hour() * 60 + now_time.minute()) as u16;
                    let now_y = track_top + minute_y(now_min, active_exp);
                    if now_y >= viewport.min.y - 8.0 && now_y <= viewport.max.y + 8.0 {
                        ui.painter().circle_filled(pos2(track_left, now_y), 4.0, ACCENT);
                        ui.painter().line_segment(
                            [pos2(track_left, now_y), pos2(track_right, now_y)],
                            Stroke::new(2.0, ACCENT),
                        );
                    }
                }

                for (idx, p) in self.placements.iter().enumerate() {
                    let slot_rect = slot_rects[idx];
                    if !viewport.intersects(slot_rect) {
                        continue;
                    }
                    let show_extra = next_revealed == Some(p.item);
                    ui.scope_builder(UiBuilder::new().max_rect(slot_rect), |ui| {
                        ui.set_clip_rect(ui.clip_rect().intersect(slot_rect));
                        match p.item {
                            DayItem::Event(id) => {
                                if let Some(e) = snapshot.store.events.get(&id) {
                                    draw_timeline_event(
                                        ui,
                                        e,
                                        slot_rect,
                                        selected,
                                        today,
                                        show_extra,
                                        actions,
                                    );
                                }
                            }
                            DayItem::Reminder(id) => {
                                if let Some(r) = snapshot.store.reminders.get(&id) {
                                    draw_timeline_reminder(
                                        ui,
                                        r,
                                        slot_rect,
                                        today,
                                        now_time,
                                        show_extra,
                                        actions,
                                    );
                                }
                            }
                            DayItem::Task(id) => {
                                if let Some(t) = snapshot.store.tasks.get(&id) {
                                    draw_timeline_task(
                                        ui,
                                        t,
                                        slot_rect,
                                        today,
                                        show_extra,
                                        completions.state(id),
                                        actions,
                                    );
                                }
                            }
                        }
                    });
                }
            })
        })
        .inner;

        self.revealed_item = next_revealed;
        self.hover_candidate = next_hover_candidate;
        self.set_target_expansion(ui.ctx(), now, reduced, next_target);
        self.scroll_top = result.state.clamped_offset().y;
        components::paint_scroll_edge_fades(
            ui.painter(),
            result.inner_rect,
            BASE,
            true,
            true,
            result.state.clamped_offset().y,
            result.content_size.y,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_overlapping_items_each_take_full_width() {
        let entries = vec![
            TimelineInput {
                item: DayItem::Event(1),
                start_min: 9 * 60,
                end_min: 10 * 60,
            },
            TimelineInput {
                item: DayItem::Event(2),
                start_min: 10 * 60,
                end_min: 11 * 60,
            },
        ];
        let placed = layout_timeline_entries(&entries);
        assert_eq!(placed.len(), 2);
        assert_eq!((placed[0].col, placed[0].total_cols), (0, 1));
        assert_eq!((placed[1].col, placed[1].total_cols), (0, 1));
    }

    #[test]
    fn overlapping_cluster_packs_reusable_columns_deterministically() {
        let entries = vec![
            TimelineInput {
                item: DayItem::Event(1),
                start_min: 9 * 60,
                end_min: 11 * 60,
            },
            TimelineInput {
                item: DayItem::Reminder(2),
                start_min: 9 * 60 + 30,
                end_min: 10 * 60,
            },
            TimelineInput {
                item: DayItem::Task(3),
                start_min: 10 * 60 + 30,
                end_min: 11 * 60,
            },
        ];
        let placed = layout_timeline_entries(&entries);
        assert_eq!((placed[0].col, placed[0].total_cols), (0, 2));
        assert_eq!((placed[1].col, placed[1].total_cols), (1, 2));
        assert_eq!((placed[2].col, placed[2].total_cols), (1, 2));
    }

    #[test]
    fn simultaneous_event_reminder_and_task_share_three_columns() {
        let entries = vec![
            TimelineInput {
                item: DayItem::Event(1),
                start_min: 14 * 60,
                end_min: 15 * 60,
            },
            TimelineInput {
                item: DayItem::Reminder(2),
                start_min: 14 * 60,
                end_min: 14 * 60 + 30,
            },
            TimelineInput {
                item: DayItem::Task(3),
                start_min: 14 * 60,
                end_min: 14 * 60 + 30,
            },
        ];
        let placed = layout_timeline_entries(&entries);
        assert_eq!((placed[0].col, placed[0].total_cols), (0, 3));
        assert_eq!((placed[1].col, placed[1].total_cols), (1, 3));
        assert_eq!((placed[2].col, placed[2].total_cols), (2, 3));
    }

    #[test]
    fn single_card_expansion_grows_only_hovered_card_and_pushes_lower_items_without_stretching_siblings()
    {
        let hovered = TimelinePlacement {
            item: DayItem::Event(1),
            start_min: 9 * 60,
            end_min: 10 * 60,
            col: 0,
            total_cols: 2,
        };
        let sibling = TimelinePlacement {
            item: DayItem::Event(2),
            start_min: 9 * 60,
            end_min: 12 * 60,
            col: 1,
            total_cols: 2,
        };
        let lower = TimelinePlacement {
            item: DayItem::Event(3),
            start_min: 10 * 60,
            end_min: 11 * 60,
            col: 0,
            total_cols: 2,
        };
        let exp = Some(ActiveExpansion {
            item: hovered.item,
            end_min: hovered.end_min,
            extra: 70.0,
        });
        assert_eq!(
            placement_vertical_span(hovered, exp),
            (9.0 * HOUR_HEIGHT, HOUR_HEIGHT + 70.0)
        );
        assert_eq!(
            placement_vertical_span(sibling, exp),
            (9.0 * HOUR_HEIGHT, 3.0 * HOUR_HEIGHT)
        );
        assert_eq!(
            placement_vertical_span(lower, exp),
            (10.0 * HOUR_HEIGHT + 70.0, HOUR_HEIGHT)
        );
        assert_eq!(minute_y(9 * 60, exp), 9.0 * HOUR_HEIGHT);
        assert_eq!(minute_y(10 * 60, exp), 10.0 * HOUR_HEIGHT + 70.0);
    }
}
