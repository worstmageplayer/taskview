use super::theme::*;
use super::{
    Action, CalendarApp, DateMarker, ListView, MIN_CALENDAR_SIDEBAR_WIDTH, MIN_MONTH_DAY_WIDTH,
    MONTH_GAP, OUTER_GUTTER, SIDEBAR_WIDTH, TASK_GAP, TaskCompletions, TaskView, components,
    draw_event, draw_reminder, draw_task, galley, motion, paint_aligned_text,
    transition::paint_index,
};
use crate::model::{Date, DayItem, Id, Time, label, sort_day_items};
use crate::worker::Snapshot;
use eframe::egui::*;
use std::collections::BTreeMap;

pub(super) const LIST_MAX_WIDTH: f32 = 860.0;
const GROUP_INSET: f32 = 16.0;
const GROUP_GAP: f32 = 12.0;
const HEADER_HEIGHT: f32 = 24.0;
const TODAY_HEADER_HEIGHT: f32 = 28.0;
const HEADER_CONTENT_GAP: f32 = 10.0;
const EMPTY_HEIGHT: f32 = 22.0;
const SIDEBAR_HEADING_HEIGHT: f32 = 45.0;
const FLIGHT_DURATION: f32 = 0.34;
const PULSE_DURATION: f32 = 0.24;
const SHIFT_DURATION: f32 = 0.18;
const TODAY_PILL_SIZE: Vec2 = vec2(36.0, 26.0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DateGroup {
    pub(super) date: Date,
    pub(super) items: Vec<DayItem>,
}

#[derive(Clone)]
struct PaintedCard {
    rect: Rect,
    shapes: Vec<epaint::ClippedShape>,
}

struct FlyingCard {
    started: f64,
    from: Rect,
    to: Rect,
    shapes: Vec<epaint::ClippedShape>,
    to_completed: bool,
    pulsed: bool,
}

struct RowShift {
    started: f64,
    group_tops: BTreeMap<Date, f32>,
    task_tops: BTreeMap<Id, f32>,
    undated_tops: BTreeMap<Id, f32>,
}

pub(super) struct ListReveal {
    pub(super) id: Id,
    pub(super) motion: Option<motion::Scroll>,
}

#[derive(Default)]
pub(super) struct ListState {
    pub(super) groups: Vec<DateGroup>,
    group_offsets: Vec<f32>,
    group_task_offsets: Vec<Vec<f32>>,
    width: f32,
    pub(super) scroll_top: f32,
    pub(super) tasks_scroll_top: f32,
    restore_scroll: Option<f32>,
    pub(super) reveal: Option<ListReveal>,

    pub(super) undated: Vec<Id>,
    undated_offsets: Vec<f32>,
    undated_width: f32,
    pub(super) undated_scroll_top: f32,
    pub(super) undated_reveal: Option<ListReveal>,

    pub(super) completed_button_rect: Option<Rect>,
    completed_pulse_started: Option<f64>,
    painted_cards: BTreeMap<Id, PaintedCard>,
    last_group_tops: BTreeMap<Date, f32>,
    last_task_tops: BTreeMap<Id, f32>,
    last_undated_tops: BTreeMap<Id, f32>,
    flights: Vec<FlyingCard>,
    row_shift: Option<RowShift>,
}

impl ListState {
    pub(super) fn set_data(&mut self, groups: Vec<DateGroup>, undated: Vec<Id>) {
        self.groups = groups;
        self.undated = undated;
        self.width = 0.0;
        self.undated_width = 0.0;
    }

    pub(super) fn has_sidebar(&self) -> bool {
        !self.undated.is_empty()
    }

    #[cfg(test)]
    pub(super) fn has_active_flights(&self) -> bool {
        !self.flights.is_empty()
    }

    pub(super) fn clear_motion(&mut self) {
        self.flights.clear();
        self.row_shift = None;
        self.completed_pulse_started = None;
        self.reveal = None;
        self.undated_reveal = None;
    }

    pub(super) fn switch_view(&mut self, from: ListView, to: ListView) {
        if from == to {
            return;
        }
        if from == ListView::Tasks {
            self.tasks_scroll_top = self.scroll_top;
        }
        if to == ListView::Tasks {
            self.restore_scroll = Some(self.tasks_scroll_top);
        } else {
            self.restore_scroll = Some(0.0);
        }
        self.row_shift = None;
        self.reveal = None;
        self.undated_reveal = None;
    }

    pub(super) fn reveal_task(&mut self, id: Id, undated: bool, animate: bool) {
        let reveal = ListReveal {
            id,
            motion: animate.then_some(motion::Scroll::Requested { approach: None }),
        };
        if undated {
            self.undated_reveal = Some(reveal);
        } else {
            self.reveal = Some(reveal);
        }
    }

    pub(super) fn begin_toggle_animation(
        &mut self,
        ctx: &Context,
        id: Id,
        completing: bool,
        now: f64,
    ) {
        if motion::reduced(ctx) {
            return;
        }
        if let Some(card) = self.painted_cards.get(&id).cloned() {
            let mut shapes = card.shapes;
            for entry in &mut shapes {
                continuous_corners(&mut entry.shape);
            }
            let target = if completing {
                self.completed_button_rect.unwrap_or_else(|| {
                    let screen = ctx.content_rect();
                    Rect::from_center_size(
                        pos2(screen.right() - 80.0, screen.top() + 80.0),
                        vec2(96.0, 38.0),
                    )
                })
            } else {
                card.rect.translate(vec2(-44.0, -14.0))
            };
            self.flights.push(FlyingCard {
                started: now,
                from: card.rect,
                to: target,
                shapes,
                to_completed: completing,
                pulsed: false,
            });
            ctx.request_repaint();
        }
        if !self.last_group_tops.is_empty()
            || !self.last_task_tops.is_empty()
            || !self.last_undated_tops.is_empty()
        {
            self.row_shift = Some(RowShift {
                started: now,
                group_tops: self.last_group_tops.clone(),
                task_tops: self.last_task_tops.clone(),
                undated_tops: self.last_undated_tops.clone(),
            });
            ctx.request_repaint();
        }
    }

    pub(super) fn completed_button(&mut self, ui: &mut Ui, active: bool, now: f64) -> Response {
        let pulse = self.completed_pulse_started.map_or(0.0, |started| {
            let elapsed = (now - started).max(0.0) as f32;
            if elapsed >= PULSE_DURATION {
                0.0
            } else {
                ui.ctx().request_repaint();
                let t = elapsed / PULSE_DURATION;
                (t * std::f32::consts::PI).sin()
            }
        });
        if pulse == 0.0 {
            self.completed_pulse_started = None;
        }
        let rest_fill = if active {
            SELECTION
        } else if pulse > 0.0 {
            Color32::TRANSPARENT.lerp_to_gamma(SELECTION, pulse)
        } else {
            Color32::TRANSPARENT
        };
        let response = components::surface(ui, rest_fill, |ui| {
            ui.add(
                components::selection_button(active, "Completed")
                    .min_size(vec2(36.0, components::ACTION_HEIGHT))
                    .fill(Color32::TRANSPARENT),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
        });
        if pulse > 0.0 {
            ui.painter().rect_stroke(
                response.rect,
                CONTROL_RADIUS,
                Stroke::new(1.5, ACCENT.gamma_multiply(pulse)),
                StrokeKind::Inside,
            );
        }
        self.completed_button_rect = Some(response.rect);
        response
    }

    fn shift_remaining(&mut self, ctx: &Context) -> f32 {
        if motion::reduced(ctx) {
            self.row_shift = None;
            return 0.0;
        }
        let Some(shift) = &self.row_shift else {
            return 0.0;
        };
        let progress = motion::progress(ctx, shift.started, SHIFT_DURATION);
        if progress >= 1.0 {
            self.row_shift = None;
            0.0
        } else {
            1.0 - progress
        }
    }

    fn layout_main(
        &mut self,
        ui: &Ui,
        snapshot: &Snapshot,
        width: f32,
        today: Date,
        view: ListView,
    ) {
        if (self.width - width).abs() < 0.5 && self.group_offsets.len() == self.groups.len() + 1 {
            return;
        }
        self.width = width;
        self.group_offsets.clear();
        self.group_task_offsets.clear();
        self.group_offsets.push(0.0);
        let card_width = (width - 2.0 * GROUP_INSET).max(60.0);
        let mut measurer = components::TextMeasurer::new(ui.ctx().pixels_per_point());
        ui.fonts_mut(|fonts| {
            for group in &self.groups {
                let header_height = if group.date == today && view == ListView::Tasks {
                    TODAY_HEADER_HEIGHT
                } else {
                    HEADER_HEIGHT
                };
                let mut task_offsets = Vec::with_capacity(group.items.len() + 1);
                task_offsets.push(0.0);
                for item in &group.items {
                    let h = match *item {
                        DayItem::Event(id) => snapshot.store.events.get(&id).map_or(0.0, |e| {
                            components::event_height_with_measurer(
                                &mut measurer,
                                fonts,
                                e,
                                card_width,
                                today,
                                false,
                                true,
                                TaskView::List,
                            ) + TASK_GAP
                        }),
                        DayItem::Reminder(id) => {
                            snapshot.store.reminders.get(&id).map_or(0.0, |r| {
                                components::reminder_height_with_measurer(
                                    &mut measurer,
                                    fonts,
                                    r,
                                    card_width,
                                    today,
                                    false,
                                    true,
                                    TaskView::List,
                                ) + TASK_GAP
                            })
                        }
                        DayItem::Task(id) => snapshot.store.tasks.get(&id).map_or(0.0, |t| {
                            components::task_height_with_measurer(
                                &mut measurer,
                                fonts,
                                t,
                                card_width,
                                today,
                                false,
                                true,
                                TaskView::List,
                            ) + TASK_GAP
                        }),
                    };
                    task_offsets.push(task_offsets.last().unwrap() + h);
                }
                let content_height = if group.items.is_empty() {
                    EMPTY_HEIGHT
                } else {
                    (*task_offsets.last().unwrap() - TASK_GAP).max(0.0)
                };
                let panel_height =
                    GROUP_INSET + header_height + HEADER_CONTENT_GAP + content_height + GROUP_INSET;
                self.group_task_offsets.push(task_offsets);
                self.group_offsets
                    .push(self.group_offsets.last().unwrap() + panel_height + GROUP_GAP);
            }
        });
    }

    fn layout_undated(&mut self, ui: &Ui, snapshot: &Snapshot, width: f32, today: Date) {
        if (self.undated_width - width).abs() < 0.5
            && self.undated_offsets.len() == self.undated.len() + 1
        {
            return;
        }
        self.undated_width = width;
        self.undated_offsets.clear();
        self.undated_offsets.push(0.0);
        let mut measurer = components::TextMeasurer::new(ui.ctx().pixels_per_point());
        ui.fonts_mut(|fonts| {
            for id in &self.undated {
                let h = snapshot.store.tasks.get(id).map_or(0.0, |t| {
                    components::task_height_with_measurer(
                        &mut measurer,
                        fonts,
                        t,
                        width,
                        today,
                        false,
                        true,
                        TaskView::Sidebar,
                    ) + TASK_GAP
                });
                self.undated_offsets
                    .push(self.undated_offsets.last().unwrap() + h);
            }
        });
    }

    fn find_main_task_top(
        groups: &[DateGroup],
        group_offsets: &[f32],
        group_task_offsets: &[Vec<f32>],
        id: Id,
        today: Date,
        view: ListView,
    ) -> Option<f32> {
        for (g_idx, group) in groups.iter().enumerate() {
            if let Some(item_idx) = group
                .items
                .iter()
                .position(|candidate| *candidate == DayItem::Task(id))
            {
                let header_height = if group.date == today && view == ListView::Tasks {
                    TODAY_HEADER_HEIGHT
                } else {
                    HEADER_HEIGHT
                };
                return Some(
                    group_offsets[g_idx]
                        + GROUP_INSET
                        + header_height
                        + HEADER_CONTENT_GAP
                        + group_task_offsets[g_idx][item_idx],
                );
            }
        }
        None
    }

    pub(super) fn begin_frame(&mut self) {
        self.painted_cards.clear();
    }

    pub(super) fn render_sidebar(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        today: Date,
        view: ListView,
        completions: &TaskCompletions,
        actions: &mut Vec<Action>,
    ) {
        let width = (ui.available_width() - 12.0).max(60.0);
        self.layout_undated(ui, snapshot, width, today);
        let shift_remaining = self.shift_remaining(ui.ctx());
        let heading = format!("Undated · {}", self.undated.len());
        let extent = SIDEBAR_HEADING_HEIGHT + self.undated_offsets.last().copied().unwrap_or(0.0);
        let reveal = Self::resolve_reveal(
            &mut self.undated_reveal,
            ui,
            self.undated_scroll_top,
            extent,
            |id| {
                self.undated
                    .iter()
                    .position(|candidate| *candidate == id)
                    .map(|idx| {
                        if idx == 0 {
                            0.0
                        } else {
                            SIDEBAR_HEADING_HEIGHT + self.undated_offsets[idx]
                        }
                    })
            },
        );
        let mut scroll = ScrollArea::vertical()
            .id_salt(("list_undated", view))
            .auto_shrink([false, false]);
        if let Some((offset, _)) = reveal {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let mut next_tops = BTreeMap::new();
        let result = scroll.show_viewport(ui, |ui, viewport| {
            ui.set_min_height(extent);
            let origin = ui.min_rect().min;
            let heading_rect =
                Rect::from_min_size(origin, vec2(width, SIDEBAR_HEADING_HEIGHT - TASK_GAP));
            if ui.is_rect_visible(heading_rect) {
                paint_aligned_text(
                    ui,
                    heading_rect.left_center(),
                    Align2::LEFT_CENTER,
                    heading,
                    strong_font(13.0),
                    SIDEBAR_UNDATED,
                );
            }
            let cards_top = origin.y + SIDEBAR_HEADING_HEIGHT;
            let start = self
                .undated_offsets
                .partition_point(|y| SIDEBAR_HEADING_HEIGHT + *y < viewport.min.y - 48.0)
                .saturating_sub(1);
            let focus = reveal.and_then(|(_, focus)| focus);
            for idx in start..self.undated.len() {
                if SIDEBAR_HEADING_HEIGHT + self.undated_offsets[idx] > viewport.max.y + 48.0 {
                    break;
                }
                let id = self.undated[idx];
                let Some(task) = snapshot.store.tasks.get(&id) else {
                    continue;
                };
                let natural_top = cards_top + self.undated_offsets[idx];
                let height = self.undated_offsets[idx + 1] - self.undated_offsets[idx] - TASK_GAP;
                let top = if shift_remaining > 0.0
                    && let Some(prev) = self
                        .row_shift
                        .as_ref()
                        .and_then(|s| s.undated_tops.get(&id))
                        .copied()
                {
                    lerp(natural_top..=prev, shift_remaining)
                } else {
                    natural_top
                };
                let rect = Rect::from_min_size(pos2(origin.x, top), vec2(width, height));
                next_tops.insert(id, top);
                if focus == Some(id) && ui.is_rect_visible(rect) {
                    ui.memory_mut(|m| {
                        m.request_focus(ui.scope_id().with((TaskView::Sidebar.salt(), id)))
                    });
                }
                let paint_start = paint_index(ui);
                draw_task(
                    ui,
                    task,
                    rect,
                    today,
                    false,
                    true,
                    TaskView::Sidebar,
                    completions.state(id),
                    actions,
                );
                if ui.is_rect_visible(rect) {
                    self.record_card(ui, id, rect, paint_start);
                }
            }
        });
        components::paint_scroll_edge_fades(
            ui.painter(),
            result.inner_rect,
            RAIL,
            true,
            false,
            result.state.clamped_offset().y,
            result.content_size.y,
        );
        self.last_undated_tops = next_tops;
        self.undated_scroll_top = result.state.clamped_offset().y;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_main(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        today: Date,
        now_time: Time,
        view: ListView,
        completions: &TaskCompletions,
        actions: &mut Vec<Action>,
    ) {
        let scroll_width = (ui.available_width() - 12.0).max(120.0);
        let feed_width = scroll_width.min(LIST_MAX_WIDTH);
        self.layout_main(ui, snapshot, feed_width, today, view);
        let shift_remaining = self.shift_remaining(ui.ctx());
        let end_padding = 12.0;
        let extent = if self.groups.is_empty() {
            96.0
        } else {
            self.group_offsets.last().copied().unwrap_or(0.0) + end_padding
        };
        let reveal = Self::resolve_reveal(&mut self.reveal, ui, self.scroll_top, extent, |id| {
            Self::find_main_task_top(
                &self.groups,
                &self.group_offsets,
                &self.group_task_offsets,
                id,
                today,
                view,
            )
        });
        let mut scroll = ScrollArea::vertical()
            .id_salt(("list_feed", view))
            .auto_shrink([false, false]);
        if let Some((offset, _)) = reveal {
            self.restore_scroll = None;
            scroll = scroll.vertical_scroll_offset(offset);
        } else if let Some(offset) = self.restore_scroll.take() {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let mut next_group_tops = BTreeMap::new();
        let mut next_task_tops = BTreeMap::new();
        let result = scroll.show_viewport(ui, |ui, viewport| {
            ui.set_min_height(extent);
            let origin = ui.min_rect().min;
            let feed_left = origin.x + ((scroll_width - feed_width) * 0.5).max(0.0);
            if self.groups.is_empty() {
                let message = if view == ListView::Completed {
                    "No completed tasks yet."
                } else {
                    "Nothing scheduled."
                };
                let panel = Rect::from_min_size(pos2(feed_left, origin.y), vec2(feed_width, 64.0));
                ui.painter().rect(
                    panel,
                    PANEL_RADIUS,
                    BASE,
                    Stroke::new(1.0, LINE),
                    StrokeKind::Inside,
                );
                paint_aligned_text(
                    ui,
                    pos2(panel.left() + GROUP_INSET, panel.center().y),
                    Align2::LEFT_CENTER,
                    message,
                    FontId::proportional(14.0),
                    MUTED,
                );
                return;
            }
            let start = self
                .group_offsets
                .partition_point(|y| *y < viewport.min.y - 64.0)
                .saturating_sub(1);
            let focus = reveal.and_then(|(_, focus)| focus);
            let card_width = (feed_width - 2.0 * GROUP_INSET).max(60.0);
            for g_idx in start..self.groups.len() {
                if self.group_offsets[g_idx] > viewport.max.y + 64.0 {
                    break;
                }
                let group_date = self.groups[g_idx].date;
                let natural_top = origin.y + self.group_offsets[g_idx];
                let panel_height =
                    self.group_offsets[g_idx + 1] - self.group_offsets[g_idx] - GROUP_GAP;
                let group_top = if shift_remaining > 0.0
                    && let Some(prev) = self
                        .row_shift
                        .as_ref()
                        .and_then(|s| s.group_tops.get(&group_date))
                        .copied()
                {
                    lerp(natural_top..=prev, shift_remaining)
                } else {
                    natural_top
                };
                next_group_tops.insert(group_date, group_top);
                let panel =
                    Rect::from_min_size(pos2(feed_left, group_top), vec2(feed_width, panel_height));
                if !ui.is_rect_visible(panel) {
                    continue;
                }
                ui.painter().rect(
                    panel,
                    PANEL_RADIUS,
                    BASE,
                    Stroke::new(1.0, LINE),
                    StrokeKind::Inside,
                );
                let is_today = group_date == today && view == ListView::Tasks;
                let header_height = if is_today {
                    TODAY_HEADER_HEIGHT
                } else {
                    HEADER_HEIGHT
                };
                let header_rect = Rect::from_min_size(
                    panel.min + Vec2::splat(GROUP_INSET),
                    vec2(card_width, header_height),
                );
                Self::paint_group_header(ui, header_rect, group_date, today, view);
                let content_top = header_rect.bottom() + HEADER_CONTENT_GAP;
                let total_count = self.groups[g_idx].items.len();
                if total_count == 0 {
                    let text = galley(
                        ui,
                        "Nothing scheduled today.".into(),
                        13.0,
                        MUTED,
                        card_width,
                    );
                    ui.painter()
                        .galley(pos2(header_rect.left(), content_top), text, MUTED);
                    continue;
                }
                let first_item = self.group_task_offsets[g_idx]
                    .partition_point(|y| content_top + *y < ui.clip_rect().min.y - 48.0)
                    .saturating_sub(1);
                for item_idx in first_item..total_count {
                    let item_offset = self.group_task_offsets[g_idx][item_idx];
                    if content_top + item_offset > ui.clip_rect().max.y + 48.0 {
                        break;
                    }
                    let natural_card_top = content_top + item_offset;
                    let card_height =
                        self.group_task_offsets[g_idx][item_idx + 1] - item_offset - TASK_GAP;
                    match self.groups[g_idx].items[item_idx] {
                        DayItem::Event(id) => {
                            let Some(event) = snapshot.store.events.get(&id) else {
                                continue;
                            };
                            let card_rect = Rect::from_min_size(
                                pos2(header_rect.left(), natural_card_top),
                                vec2(card_width, card_height),
                            );
                            draw_event(
                                ui,
                                event,
                                card_rect,
                                group_date,
                                today,
                                false,
                                true,
                                TaskView::List,
                                actions,
                            );
                        }
                        DayItem::Reminder(id) => {
                            let Some(reminder) = snapshot.store.reminders.get(&id) else {
                                continue;
                            };
                            let card_rect = Rect::from_min_size(
                                pos2(header_rect.left(), natural_card_top),
                                vec2(card_width, card_height),
                            );
                            draw_reminder(
                                ui,
                                reminder,
                                card_rect,
                                today,
                                now_time,
                                false,
                                true,
                                TaskView::List,
                                actions,
                            );
                        }
                        DayItem::Task(id) => {
                            let Some(task) = snapshot.store.tasks.get(&id) else {
                                continue;
                            };
                            let card_top = if shift_remaining > 0.0
                                && let Some(prev) = self
                                    .row_shift
                                    .as_ref()
                                    .and_then(|s| s.task_tops.get(&id))
                                    .copied()
                            {
                                lerp(natural_card_top..=prev, shift_remaining)
                            } else {
                                natural_card_top
                            };
                            next_task_tops.insert(id, card_top);
                            let card_rect = Rect::from_min_size(
                                pos2(header_rect.left(), card_top),
                                vec2(card_width, card_height),
                            );
                            if focus == Some(id) && ui.is_rect_visible(card_rect) {
                                ui.memory_mut(|m| {
                                    m.request_focus(ui.scope_id().with((TaskView::List.salt(), id)))
                                });
                            }
                            let paint_start = paint_index(ui);
                            draw_task(
                                ui,
                                task,
                                card_rect,
                                today,
                                false,
                                true,
                                TaskView::List,
                                completions.state(id),
                                actions,
                            );
                            if ui.is_rect_visible(card_rect) {
                                self.record_card(ui, id, card_rect, paint_start);
                            }
                        }
                    }
                }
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
        self.last_group_tops = next_group_tops;
        self.last_task_tops = next_task_tops;
        self.scroll_top = result.state.clamped_offset().y;
        if let Some((offset, None)) = reveal
            && ui.input(|input| input.pointer.primary_down())
            && (result.state.unclamped_offset().y - offset).abs() > 0.5
        {
            self.reveal = None;
        }
    }

    fn paint_group_header(ui: &Ui, rect: Rect, date: Date, today: Date, view: ListView) {
        if date == today && view == ListView::Tasks {
            let pill = Rect::from_min_size(
                pos2(rect.left(), rect.center().y - TODAY_PILL_SIZE.y * 0.5),
                TODAY_PILL_SIZE,
            );
            ui.painter().add(DateMarker::highlight(pill, true));
            ui.painter()
                .add(DateMarker::MONTH.number(ui, date, pill, true));
            let today_bounds = paint_aligned_text(
                ui,
                pos2(pill.right() + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                "Today",
                strong_font(15.0),
                INK,
            );
            let context = date.format("%A, %B %Y").to_string();
            paint_aligned_text(
                ui,
                pos2(today_bounds.right() + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                context,
                FontId::proportional(13.0),
                MUTED,
            );
            return;
        }
        let overdue = view == ListView::Tasks && date < today;
        let heading = if view == ListView::Completed {
            date.format("%A, %-d %b %Y").to_string()
        } else {
            label(date, today)
        };
        paint_aligned_text(
            ui,
            rect.left_center(),
            Align2::LEFT_CENTER,
            heading,
            strong_font(14.0),
            if overdue { RED } else { INK },
        );
    }

    fn resolve_reveal(
        pending: &mut Option<ListReveal>,
        ui: &Ui,
        current: f32,
        extent: f32,
        find_top: impl FnOnce(Id) -> Option<f32>,
    ) -> Option<(f32, Option<Id>)> {
        let mut reveal = pending.take()?;
        if !ui.is_enabled()
            || (ui.rect_contains_pointer(ui.max_rect()) && motion::wheel_moved(ui.ctx()))
        {
            return None;
        }
        let target = find_top(reveal.id)?;
        if let Some(scroll) = &mut reveal.motion {
            let (offset, finished) = scroll.offset(ui, current, target, extent);
            if !finished {
                *pending = Some(reveal);
                return Some((offset, None));
            }
            return Some((offset, Some(reveal.id)));
        }
        Some((target, Some(reveal.id)))
    }

    fn record_card(&mut self, ui: &Ui, id: Id, rect: Rect, start: usize) {
        let end = paint_index(ui);
        if start == end {
            return;
        }
        let shapes = ui.ctx().graphics(|graphics| {
            graphics.get(ui.layer_id()).map_or_else(Vec::new, |list| {
                list.all_entries()
                    .skip(start)
                    .take(end - start)
                    .filter(|entry| !matches!(entry.shape, Shape::Noop))
                    .cloned()
                    .collect()
            })
        });
        if !shapes.is_empty() {
            self.painted_cards.insert(id, PaintedCard { rect, shapes });
        }
    }

    pub(super) fn paint_flights(&mut self, ctx: &Context, now: f64) {
        if self.flights.is_empty() {
            return;
        }
        if motion::reduced(ctx) {
            self.flights.clear();
            return;
        }
        let layer = LayerId::new(
            Order::Foreground,
            eframe::egui::Id::unique("list_completion_flights"),
        );
        let painter = ctx.layer_painter(layer);
        let screen = ctx.content_rect();
        let mut pulsed = false;
        self.flights.retain_mut(|flight| {
            let elapsed = (now - flight.started).max(0.0) as f32;
            let raw = (elapsed / FLIGHT_DURATION).clamp(0.0, 1.0);
            if raw >= 1.0 {
                if flight.to_completed && !flight.pulsed {
                    pulsed = true;
                }
                return false;
            }
            let (center, scale, opacity, strike) = if flight.to_completed {
                if raw < 0.22 {
                    let s = motion::ease_out(raw / 0.22);
                    (flight.from.center(), 1.0 + 0.025 * s, 1.0, s)
                } else {
                    let u = ease_in_out((raw - 0.22) / 0.78);
                    let p0 = flight.from.center();
                    let p2 = flight.to.center();
                    let p1 = pos2(lerp(p0.x..=p2.x, 0.42), p0.y.min(p2.y) - 52.0);
                    let inv = 1.0 - u;
                    let pos = pos2(
                        inv * inv * p0.x + 2.0 * inv * u * p1.x + u * u * p2.x,
                        inv * inv * p0.y + 2.0 * inv * u * p1.y + u * u * p2.y,
                    );
                    if u >= 0.72 && !flight.pulsed {
                        flight.pulsed = true;
                        pulsed = true;
                    }
                    let scale = lerp(1.025..=0.26, u);
                    let opacity = if u < 0.72 {
                        1.0
                    } else {
                        1.0 - (u - 0.72) / 0.28
                    };
                    (pos, scale, opacity, 1.0)
                }
            } else {
                let u = motion::ease_out(raw);
                let pos = flight.from.center().lerp(flight.to.center(), u);
                (pos, lerp(1.0..=0.92, u), 1.0 - u, 0.0)
            };
            let transform = emath::TSTransform::new(
                center.to_vec2() - flight.from.center().to_vec2() * scale,
                scale,
            );
            for entry in &flight.shapes {
                let mut shape = entry.shape.clone();
                shape.transform(transform);
                if opacity < 1.0 {
                    apply_opacity(&mut shape, opacity);
                }
                painter.with_clip_rect(screen).add(shape);
            }
            if strike > 0.0 && opacity > 0.05 {
                let left = flight.from.left() + 10.0;
                let right = (flight.from.right() - 46.0).max(left + 20.0);
                let y = flight.from.top() + 20.0;
                let p0 = transform * pos2(left, y);
                let p1 = transform * pos2(lerp(left..=right, strike), y);
                painter.with_clip_rect(screen).line_segment(
                    [p0, p1],
                    Stroke::new(1.5 * scale.max(0.5), MUTED.gamma_multiply(opacity)),
                );
            }
            true
        });
        if pulsed {
            self.completed_pulse_started = Some(now);
        }
        if !self.flights.is_empty() {
            ctx.request_repaint();
        }
    }
}

fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn apply_opacity(shape: &mut Shape, opacity: f32) {
    match shape {
        Shape::Vec(shapes) => shapes
            .iter_mut()
            .for_each(|child| apply_opacity(child, opacity)),
        Shape::Text(text) => text.opacity_factor *= opacity,
        other => {
            epaint::shape_transform::adjust_colors(other, move |color| {
                if *color != Color32::PLACEHOLDER {
                    *color = color.gamma_multiply(opacity);
                }
            });
        }
    }
}

impl CalendarApp {
    pub(super) fn list_sidebar_width(&self, available: f32) -> f32 {
        let main_min = 7.0 * MIN_MONTH_DAY_WIDTH + 6.0 * MONTH_GAP + 2.0 * f32::from(OUTER_GUTTER);
        (available - main_min).clamp(MIN_CALENDAR_SIDEBAR_WIDTH, SIDEBAR_WIDTH)
    }

    pub(super) fn rebuild_list(&mut self) {
        let Some(s) = &self.snapshot else {
            return;
        };
        let want_done = self.list_view == ListView::Completed;
        let undated: Vec<Id> = s
            .index
            .undated
            .iter()
            .copied()
            .filter(|id| self.completions.done(&s.store.tasks[id]) == want_done)
            .collect();
        let mut groups = Vec::new();
        if want_done {
            for (&date, ids) in s.index.dates.iter().rev() {
                let tasks: Vec<Id> = ids
                    .iter()
                    .copied()
                    .filter(|id| self.completions.done(&s.store.tasks[id]))
                    .collect();
                if !tasks.is_empty() {
                    let mut items: Vec<DayItem> = tasks.into_iter().map(DayItem::Task).collect();
                    sort_day_items(&mut items, &s.store, date);
                    groups.push(DateGroup { date, items });
                }
            }
        } else {
            let mut all_dates: std::collections::BTreeSet<Date> =
                s.index.dates.keys().copied().collect();
            all_dates.insert(self.today);
            for &date in s.index.event_dates.range(self.today..).map(|(d, _)| d) {
                all_dates.insert(date);
            }
            for &date in s.index.reminder_dates.range(self.today..).map(|(d, _)| d) {
                all_dates.insert(date);
            }
            let mut shown_event_series: BTreeMap<Id, Id> = BTreeMap::new();
            let mut shown_reminder_series: BTreeMap<Id, Id> = BTreeMap::new();
            for date in all_dates {
                let events: Vec<Id> = if date >= self.today {
                    s.index
                        .events_on(date)
                        .iter()
                        .copied()
                        .filter(|id| {
                            let Some(occurrence) = &s.store.events[id].occurrence else {
                                return true;
                            };
                            *shown_event_series.entry(occurrence.series).or_insert(*id) == *id
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let reminders: Vec<Id> = if date >= self.today {
                    s.index
                        .reminders_on(date)
                        .iter()
                        .copied()
                        .filter(|id| {
                            let reminder = &s.store.reminders[id];
                            if reminder.is_auto_completed(self.today, self.now_time) {
                                return false;
                            }
                            let Some(occurrence) = &reminder.occurrence else {
                                return true;
                            };
                            *shown_reminder_series
                                .entry(occurrence.series)
                                .or_insert(*id)
                                == *id
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let tasks: Vec<Id> = s
                    .index
                    .on(date)
                    .iter()
                    .copied()
                    .filter(|id| !self.completions.done(&s.store.tasks[id]))
                    .collect();
                if events.is_empty() && reminders.is_empty() && tasks.is_empty() && date != self.today
                {
                    continue;
                }
                let mut items = Vec::with_capacity(events.len() + reminders.len() + tasks.len());
                items.extend(events.into_iter().map(DayItem::Event));
                items.extend(reminders.into_iter().map(DayItem::Reminder));
                items.extend(tasks.into_iter().map(DayItem::Task));
                sort_day_items(&mut items, &s.store, date);
                groups.push(DateGroup { date, items });
            }
        }
        self.list_state.set_data(groups, undated);
    }
}
