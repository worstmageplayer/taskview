use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Heading(String),
    Today,
    Later,
    Event(Id, Date),
    Reminder(Id),
    Task(Id),
    Undated,
}

impl Row {
    pub(super) fn height_in_ctx(
        &self,
        ctx: &Context,
        snapshot: &Snapshot,
        width: f32,
        today: Date,
        details: bool,
        view: TaskView,
    ) -> f32 {
        match self {
            Self::Event(id, display_date) => {
                snapshot.store.events.get(id).map_or(0.0, |e| {
                    components::event_height_in_ctx(
                        ctx,
                        e,
                        width,
                        today,
                        view == TaskView::Sidebar && *display_date != today,
                        details,
                        view,
                    )
                }) + TASK_GAP
            }
            Self::Reminder(id) => {
                snapshot.store.reminders.get(id).map_or(0.0, |r| {
                    components::reminder_height_in_ctx(
                        ctx,
                        r,
                        width,
                        today,
                        view == TaskView::Sidebar && r.effective_date() != today,
                        details,
                        view,
                    )
                }) + TASK_GAP
            }
            Self::Task(id) => {
                snapshot.store.tasks.get(id).map_or(0.0, |t| {
                    components::task_height_in_ctx(
                        ctx,
                        t,
                        width,
                        today,
                        view == TaskView::Sidebar && t.due != Some(today),
                        details,
                        view,
                    )
                }) + TASK_GAP
            }
            Self::Heading(_) | Self::Today | Self::Undated => 45.0,
            Self::Later => 60.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn height_with_measurer(
        &self,
        measurer: &mut components::TextMeasurer,
        fonts: &mut epaint::FontsView<'_>,
        snapshot: &Snapshot,
        width: f32,
        today: Date,
        details: bool,
        view: TaskView,
    ) -> f32 {
        match self {
            Self::Event(id, display_date) => {
                snapshot.store.events.get(id).map_or(0.0, |e| {
                    components::event_height_with_measurer(
                        measurer,
                        fonts,
                        e,
                        width,
                        today,
                        view == TaskView::Sidebar && *display_date != today,
                        details,
                        view,
                    )
                }) + TASK_GAP
            }
            Self::Reminder(id) => {
                snapshot.store.reminders.get(id).map_or(0.0, |r| {
                    components::reminder_height_with_measurer(
                        measurer,
                        fonts,
                        r,
                        width,
                        today,
                        view == TaskView::Sidebar && r.effective_date() != today,
                        details,
                        view,
                    )
                }) + TASK_GAP
            }
            Self::Task(id) => {
                snapshot.store.tasks.get(id).map_or(0.0, |t| {
                    components::task_height_with_measurer(
                        measurer,
                        fonts,
                        t,
                        width,
                        today,
                        view == TaskView::Sidebar && t.due != Some(today),
                        details,
                        view,
                    )
                }) + TASK_GAP
            }
            Self::Heading(_) | Self::Today | Self::Undated => 45.0,
            Self::Later => 60.0,
        }
    }

    pub(super) fn height(
        &self,
        ui: &Ui,
        snapshot: &Snapshot,
        width: f32,
        today: Date,
        details: bool,
        view: TaskView,
    ) -> f32 {
        self.height_in_ctx(ui.ctx(), snapshot, width, today, details, view)
    }
}

#[derive(Default)]
pub(super) struct Rows {
    pub(super) reveal: Option<TaskReveal>,
    pub(super) scroll_top: f32,
    pub(super) sidebar_motion: Option<Box<sidebar_motion::SidebarMotion>>,
    pub(super) sidebar_heights: sidebar_motion::SidebarHeights,
    pub(super) values: Vec<Row>,
    pub(super) offsets: Vec<f32>,
    pub(super) width: f32,
}

impl Rows {
    pub(super) fn reveal_task(&mut self, id: Id, animate: bool) {
        self.reveal = Some(TaskReveal {
            id,
            index: None,
            motion: animate.then_some(motion::Scroll::Requested { approach: None }),
        });
    }

    pub(super) fn record_scroll(
        &mut self,
        ui: &Ui,
        state: scroll_area::State,
        reveal: Option<(f32, Option<Id>)>,
    ) {
        self.scroll_top = state.clamped_offset().y;
        if let Some((offset, None)) = reveal
            && ui.input(|input| input.pointer.primary_down())
            && (state.unclamped_offset().y - offset).abs() > 0.5
        {
            self.reveal = None;
        }
    }

    pub(super) fn set(&mut self, values: Vec<Row>) {
        self.values = values;
        self.width = 0.0;
    }

    pub(super) fn layout(
        &mut self,
        ui: &Ui,
        snapshot: &Snapshot,
        width: f32,
        today: Date,
        details: bool,
        view: TaskView,
    ) {
        if (self.width - width).abs() < 0.5 && self.offsets.len() == self.values.len() + 1 {
            return;
        }
        self.width = width;
        self.offsets.clear();
        self.offsets.reserve(self.values.len() + 1);
        let mut y = 0.0;
        self.offsets.push(y);
        let mut measurer = components::TextMeasurer::new(ui.ctx().pixels_per_point());
        ui.fonts_mut(|fonts| {
            for row in &self.values {
                y += row.height_with_measurer(&mut measurer, fonts, snapshot, width, today, details, view);
                self.offsets.push(y);
            }
        });
    }
}

pub(super) struct TaskReveal {
    pub(super) id: Id,
    pub(super) index: Option<usize>,
    pub(super) motion: Option<motion::Scroll>,
}

impl TaskReveal {
    pub(super) fn offset(
        pending: &mut Option<Self>,
        ui: &Ui,
        rows: &[Row],
        current: f32,
        extent: f32,
        row_top: impl FnOnce(usize) -> f32,
    ) -> Option<(f32, Option<Id>)> {
        let mut reveal = pending.take()?;
        if !ui.is_enabled()
            || (ui.rect_contains_pointer(ui.max_rect()) && motion::wheel_moved(ui.ctx()))
        {
            return None;
        }
        let row = Row::Task(reveal.id);
        let index = reveal
            .index
            .filter(|&index| rows.get(index) == Some(&row))
            .or_else(|| rows.iter().position(|candidate| *candidate == row))?;
        let target = row_top(index);
        if let Some(scroll) = &mut reveal.motion {
            let (offset, finished) = scroll.offset(ui, current, target, extent);
            if !finished {
                reveal.index = Some(index);
                *pending = Some(reveal);
                return Some((offset, None));
            }
            return Some((offset, Some(reveal.id)));
        }
        Some((target, Some(reveal.id)))
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_rows(
    ui: &mut Ui,
    view: TaskView,
    rows: &mut Rows,
    snapshot: &Snapshot,
    today: Date,
    now_time: Time,
    details: bool,
    overdue: usize,
    undated: usize,
    completions: &TaskCompletions,
    actions: &mut Vec<Action>,
) {
    if view == TaskView::Sidebar {
        let width = ui.available_width() - 12.0;
        sidebar_motion::render(
            ui,
            rows,
            snapshot,
            today,
            now_time,
            overdue,
            undated,
            completions,
            actions,
            width,
        );
        return;
    }
    let width = ui.available_width();
    rows.layout(ui, snapshot, width, today, details, view);
    let extent = rows.offsets.last().copied().unwrap_or(0.0) + components::ACTION_HEIGHT;
    let reveal = TaskReveal::offset(
        &mut rows.reveal,
        ui,
        &rows.values,
        rows.scroll_top,
        extent,
        |index| rows.offsets[index],
    );
    let mut scroll = ScrollArea::vertical()
        .id_salt(view.salt())
        .auto_shrink([false, false]);
    if let Some((offset, _)) = reveal {
        scroll = scroll.vertical_scroll_offset(offset);
    }
    let result = scroll.show_viewport(ui, |ui, viewport| {
        ui.set_min_height(extent);
        let origin = ui.min_rect().min;
        let start = rows
            .offsets
            .partition_point(|y| *y < viewport.min.y - 12.0)
            .saturating_sub(1);
        for n in start..rows.values.len() {
            if rows.offsets[n] > viewport.max.y + 12.0 {
                break;
            }
            let top = rows.offsets[n];
            let bottom = rows.offsets[n + 1];
            let rect = Rect::from_min_size(
                origin + vec2(0.0, top),
                vec2(width, bottom - top - TASK_GAP),
            );
            draw_row(
                ui,
                &rows.values[n],
                rect,
                snapshot,
                today,
                now_time,
                overdue,
                undated,
                false,
                details,
                view,
                reveal.and_then(|(_, focus)| focus),
                completions,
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
    rows.record_scroll(ui, result.state, reveal);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_row(
    ui: &mut Ui,
    row: &Row,
    rect: Rect,
    snapshot: &Snapshot,
    today: Date,
    now_time: Time,
    overdue: usize,
    undated: usize,
    show_dates: bool,
    details: bool,
    view: TaskView,
    focus: Option<Id>,
    completions: &TaskCompletions,
    actions: &mut Vec<Action>,
) {
    match row {
        Row::Event(id, display_date) => {
            if let Some(e) = snapshot.store.events.get(id) {
                draw_event(
                    ui,
                    e,
                    rect,
                    *display_date,
                    today,
                    show_dates && *display_date != today,
                    details,
                    view,
                    actions,
                );
            }
        }
        Row::Reminder(id) => {
            if let Some(r) = snapshot.store.reminders.get(id) {
                draw_reminder(
                    ui,
                    r,
                    rect,
                    today,
                    now_time,
                    show_dates && r.effective_date() != today,
                    details,
                    view,
                    actions,
                );
            }
        }
        Row::Task(id) => {
            if let Some(t) = snapshot.store.tasks.get(id) {
                if focus == Some(*id) && ui.is_rect_visible(rect) {
                    ui.memory_mut(|memory| {
                        memory.request_focus(ui.scope_id().with((view.salt(), *id)))
                    });
                }
                draw_task(
                    ui,
                    t,
                    rect,
                    today,
                    show_dates && t.due != Some(today),
                    details,
                    view,
                    completions.state(*id),
                    actions,
                );
            }
        }
        Row::Heading(s) => {
            let overdue_heading = s_starts_overdue(row);
            let (text_x, label_text) = if s == "Overdue" {
                components::icons::paint(
                    ui.painter(),
                    components::Icon::OverdueAlert,
                    pos2(rect.left() + 6.5, rect.center().y),
                    components::IconWeight::Semibold,
                    RED,
                );
                (rect.left() + 18.0, format!("Overdue · {overdue}"))
            } else {
                (rect.left(), s.clone())
            };
            paint_aligned_text(
                ui,
                pos2(text_x, rect.center().y),
                Align2::LEFT_CENTER,
                label_text,
                strong_font(13.0),
                if overdue_heading { RED } else { MUTED },
            );
        }
        Row::Later => {
            ui.painter().text(
                rect.min + vec2(0.0, 10.0),
                Align2::LEFT_TOP,
                "Later",
                strong_font(13.0),
                SIDEBAR_LATER,
            );
            ui.painter().text(
                rect.min + vec2(0.0, 32.0),
                Align2::LEFT_TOP,
                "From Tomorrow",
                FontId::proportional(12.0),
                MUTED,
            );
        }
        Row::Today => {
            paint_aligned_text(
                ui,
                rect.left_center(),
                Align2::LEFT_CENTER,
                "Today",
                strong_font(13.0),
                SIDEBAR_TODAY,
            );
        }
        Row::Undated => {
            paint_aligned_text(
                ui,
                rect.left_center(),
                Align2::LEFT_CENTER,
                format!("Undated · {undated}"),
                strong_font(13.0),
                SIDEBAR_UNDATED,
            );
        }
    }
}

pub(super) fn s_starts_overdue(row: &Row) -> bool {
    matches!(row, Row::Heading(s) if s == "Overdue")
}
