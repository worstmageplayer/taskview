use crate::model::Id;
use crate::{
    model::*,
    worker::{Command, SavedChange, Snapshot, Worker},
};
use chrono::{Datelike, Duration, Local, Timelike};
use eframe::egui::{self, *};
use eframe::egui::Event;
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::Arc,
};

mod components;
use components::{
    Notification, NotificationEvent, NotificationStack, TaskCompletion, TaskView, draw_event,
    draw_reminder, draw_task, draw_timeline_event, draw_timeline_reminder, draw_timeline_task,
    event_height, reminder_height, task_height,
};
mod calendar_style;
use calendar_style::{
    DateMarker, day_surface, month_day_fill, month_weekday, year_date_markers, year_month_height,
    year_month_title, year_month_weekday, year_task_badge,
};
mod day_timeline;
use day_timeline::*;
pub(crate) mod editor;
use editor::*;
mod finance;
mod finance_overview;
mod finance_sheet;
use finance::*;
pub mod gallery;
mod list;
use list::*;
mod month;
use month::*;
mod motion;
mod rows;
use rows::*;
mod sidebar_motion;
pub(crate) mod theme;
use theme::*;
mod year;
use year::*;

const OUTER_GUTTER: i8 = 12;
const MONTH_GAP: f32 = 1.0;
pub const MIN_RESIZE_SIZE: [f32; 2] = [256.0, 256.0];
pub const MIN_WINDOW_SIZE: [f32; 2] = [900.0, 500.0];
const MIN_MONTH_DAY_WIDTH: f32 = 102.0;
const MIN_CALENDAR_SIDEBAR_WIDTH: f32 = 156.0;
const SIDEBAR_WIDTH: f32 = 300.0;
const DAY_PADDING: f32 = 6.0;
const DAY_ACTION_GAP: f32 = 8.0;
const TASK_GAP: f32 = 8.0;
const PERIOD_HEADING: f32 = 66.0;
const MONTH_TASK_TOP: f32 = 44.0;

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Year,
    Month,
    Day,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Screen {
    Calendar,
    List,
    Finance,
}

impl Screen {
    fn index(self) -> usize {
        match self {
            Self::Calendar => 0,
            Self::List => 1,
            Self::Finance => 2,
        }
    }

    fn from_index(index: usize) -> Self {
        match index {
            1 => Self::List,
            2 => Self::Finance,
            _ => Self::Calendar,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ListView {
    Tasks,
    Completed,
}

impl ListView {
    fn title(self) -> &'static str {
        match self {
            Self::Tasks => "Tasks",
            Self::Completed => "Completed",
        }
    }
}

mod transition;
use transition::*;

#[derive(Clone, Copy)]
enum Action {
    New(Option<Date>),
    NewEventAt(Date, Time, Option<Time>),
    Edit(Id),
    EditEvent(Id),
    EditReminder(Id),
    EditTransaction(Id),
    Toggle(Id),
    Day(Date),
    Month(Date),
    Stage(Stage),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CalendarAnchor {
    Date,
    Period,
}

struct CalendarScroll {
    anchor: CalendarAnchor,
    motion: motion::Scroll,
}

impl CalendarScroll {
    fn starting_period(&self) -> bool {
        self.anchor == CalendarAnchor::Period
            && matches!(self.motion, motion::Scroll::Requested { .. })
    }
}

#[derive(Default)]
struct PendingCompletion {
    refresh_sidebar: bool,
}

#[derive(Default)]
struct TaskCompletions {
    pending: BTreeMap<Id, PendingCompletion>,
    failed: BTreeMap<Id, String>,
}

impl TaskCompletions {
    fn done(&self, task: &Task) -> bool {
        task.done ^ self.pending.contains_key(&task.id)
    }

    fn date_changes(&self, store: &Store) -> BTreeMap<Date, isize> {
        let mut changes = BTreeMap::new();
        for id in self.pending.keys() {
            if let Some(task) = store.tasks.get(id)
                && let Some(date) = task.due
            {
                *changes.entry(date).or_default() += if task.done { 1 } else { -1 };
            }
        }
        changes
    }

    fn state(&self, id: Id) -> TaskCompletion {
        if self.pending.contains_key(&id) {
            TaskCompletion::Pending
        } else if self.failed.contains_key(&id) {
            TaskCompletion::Failed
        } else {
            TaskCompletion::Saved
        }
    }

    fn counts(&self, snapshot: &Snapshot, today: Date) -> (usize, usize, usize) {
        let (mut unfinished, mut overdue, mut undated) = (0, 0, 0);
        for id in self.pending.keys() {
            if let Some(task) = snapshot.store.tasks.get(id) {
                let change = if task.done { 1 } else { -1 };
                unfinished += change;
                match task.due {
                    Some(date) if date < today => overdue += change,
                    None => undated += change,
                    _ => {}
                }
            }
        }
        let index = &snapshot.index;
        (
            index.unfinished.saturating_add_signed(unfinished),
            index.overdue.len().saturating_add_signed(overdue),
            index.unfinished_undated.saturating_add_signed(undated),
        )
    }
}

const UNDO_LIFETIME: std::time::Duration = std::time::Duration::from_secs(8);
const SHOW_TASK_LIFETIME: std::time::Duration = std::time::Duration::from_secs(6);

struct CancelledDraft {
    editor: Editor,
    focus: Option<egui::Id>,
    notice: Notification,
}

#[derive(Clone, Copy)]
enum TaskNoticeAction {
    UndoRemove(u64),
    UndoMove(u64),
    RecoverDraft(usize),
    RetryCalendar,
    CompletionError,
    StorageError,
    SaveWarning,
    ShowTask(Id),
}

impl TaskNoticeAction {
    fn singleton_kind(self) -> Option<u8> {
        match self {
            Self::RetryCalendar => Some(0),
            Self::StorageError => Some(1),
            Self::SaveWarning => Some(2),
            Self::UndoRemove(_)
            | Self::UndoMove(_)
            | Self::RecoverDraft(_)
            | Self::CompletionError
            | Self::ShowTask(_) => None,
        }
    }

    fn label(self) -> Option<&'static str> {
        match self {
            Self::UndoRemove(_) | Self::UndoMove(_) => Some("Undo"),
            Self::RecoverDraft(_) => Some("Recover Draft"),
            Self::RetryCalendar => Some("Retry Calendar"),
            Self::ShowTask(_) => Some("Show Task"),
            Self::CompletionError | Self::StorageError | Self::SaveWarning => None,
        }
    }
}

struct TaskNotice {
    notice: Notification,
    action: TaskNoticeAction,
}

fn sort_sidebar_rows(rows: &mut [Row], store: &Store) {
    if rows.len() <= 1 {
        return;
    }
    let mut keyed: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(idx, row)| match row {
            Row::Event(id, display_date) => {
                let e = &store.events[id];
                let span = e.day_time_span(*display_date);
                let start_min = span.map(|(s, _)| s);
                let end_min = span.and_then(|(_, end)| end).unwrap_or(u16::MAX);
                (
                    *display_date,
                    start_min,
                    0u8,
                    end_min,
                    0u32,
                    e.title.as_str(),
                    e.id,
                    idx,
                )
            }
            Row::Reminder(id) => {
                let r = &store.reminders[id];
                let (date, time) = r.effective_local_date_time();
                let start_min = time.map(|tm| (tm.hour() * 60 + tm.minute()) as u16);
                (
                    date,
                    start_min,
                    1u8,
                    u16::MAX,
                    0u32,
                    r.title.as_str(),
                    r.id,
                    idx,
                )
            }
            Row::Task(id) => {
                let t = &store.tasks[id];
                let date = t.due.unwrap_or(Date::MAX);
                let start_min = t
                    .effective_local_time()
                    .map(|tm| (tm.hour() * 60 + tm.minute()) as u16);
                (
                    date,
                    start_min,
                    2u8,
                    u16::MAX,
                    t.priority,
                    t.title.as_str(),
                    t.id,
                    idx,
                )
            }
            _ => (
                Date::MAX,
                None,
                3u8,
                u16::MAX,
                u32::MAX,
                "",
                u64::MAX,
                idx,
            ),
        })
        .collect();
    keyed.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.4.cmp(&b.4))
            .then_with(|| cmp_lowercase(a.5, b.5))
            .then_with(|| a.6.cmp(&b.6))
    });
    let snapshot: Vec<Row> = rows.to_vec();
    for (dst, entry) in rows.iter_mut().zip(keyed) {
        *dst = snapshot[entry.7].clone();
    }
}

fn notice_title(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct IcsImportDialog {
    preview: crate::ics::IcsPreview,
    duplicate_mode: crate::ics::DuplicateMode,
    event_color: EventColor,
}

pub struct CalendarApp {
    context: Context,
    return_focus: Option<egui::Id>,
    pending_range: Option<(Date, Date)>,
    failed_range_at: Option<Date>,
    failed_range_clock: Option<Date>,
    worker: Worker,
    snapshot: Option<Arc<Snapshot>>,
    today: Date,
    now_time: Time,
    #[cfg(test)]
    fixed_now_time: Option<Time>,
    selected: Date,
    stage: Stage,
    stage_zoom: Option<StageZoom>,
    target_stage: Option<Stage>,
    reveal_stage: Option<Stage>,
    calendar_paint: Option<CalendarPaint>,
    visible_cards: BTreeMap<Date, Rect>,
    list: bool,
    finance: bool,
    prev_screen: Screen,
    finance_state: FinanceState,
    list_view: ListView,
    pending: bool,
    pending_since: Option<std::time::Instant>,
    rollback_snapshot: Option<Arc<Snapshot>>,
    submitted_editor: Option<Editor>,
    recoverable_drafts: Vec<Editor>,
    cancelled_drafts: Vec<CancelledDraft>,
    notice_sequence: u64,
    banner: NotificationStack,
    submitted_deletion: Option<Notification>,
    task_notices: Vec<TaskNotice>,
    added_task: Option<Id>,
    undo_in_flight: Option<u64>,
    undo_move_in_flight: Option<u64>,
    queued_undos: VecDeque<Command>,
    can_undo: bool,
    undo_queued: bool,
    completions: TaskCompletions,
    error: Option<String>,
    save_warning: Option<String>,
    editor: Option<Editor>,
    ics_import: Option<IcsImportDialog>,
    calendar_sidebar: Rows,
    day_rows: Rows,
    day_timeline: DayTimelineState,
    list_state: ListState,
    hidden_rows_dirty: bool,
    view_switch_started: Option<f64>,
    calendar_scroll: Option<CalendarScroll>,
    sidebar_overdue: Vec<Id>,
    month_layouts: BTreeMap<Date, MonthLayout>,
    opening_month: bool,
    month_start: Date,
    month_heights: Vec<f32>,
    month_width: f32,
    month_left: f32,
    month_ppp: f32,
    calendar_offset: Option<f32>,
    month_scroll_top: f32,
    year_start: i32,
    year_offset: Option<f32>,
    year_heights: Vec<f32>,
    ensured: Date,
}
impl CalendarApp {
    pub fn new(cc: &eframe::CreationContext<'_>, path: PathBuf) -> Self {
        Self::from_context(&cc.egui_ctx, path)
    }
    pub fn from_context(ctx: &Context, path: PathBuf) -> Self {
        style(ctx);
        let today = Local::now().date_naive();
        Self::with_worker(
            ctx,
            today,
            Worker::start_optimistic(path, today, ctx.clone()),
        )
    }
    pub(crate) fn with_worker(ctx: &Context, today: Date, worker: Worker) -> Self {
        Self {
            context: ctx.clone(),
            return_focus: None,
            pending_range: None,
            failed_range_at: None,
            failed_range_clock: None,
            worker,
            snapshot: None,
            today,
            now_time: Local::now().time(),
            #[cfg(test)]
            fixed_now_time: None,
            selected: today,
            stage: Stage::Month,
            stage_zoom: None,
            target_stage: None,
            reveal_stage: None,
            calendar_paint: None,
            visible_cards: BTreeMap::new(),
            list: false,
            finance: false,
            prev_screen: Screen::Calendar,
            finance_state: FinanceState::default(),
            list_view: ListView::Tasks,
            pending: false,
            pending_since: None,
            rollback_snapshot: None,
            submitted_editor: None,
            recoverable_drafts: Vec::new(),
            cancelled_drafts: Vec::new(),
            notice_sequence: 0,
            banner: NotificationStack::default(),
            submitted_deletion: None,
            task_notices: Vec::new(),
            added_task: None,
            undo_in_flight: None,
            undo_move_in_flight: None,
            queued_undos: VecDeque::new(),
            can_undo: false,
            undo_queued: false,
            completions: TaskCompletions::default(),
            error: None,
            save_warning: None,
            editor: None,
            ics_import: None,
            calendar_sidebar: Rows::default(),
            day_rows: Rows::default(),
            day_timeline: DayTimelineState::default(),
            list_state: ListState::default(),
            hidden_rows_dirty: true,
            view_switch_started: None,
            calendar_scroll: None,
            sidebar_overdue: Vec::new(),
            opening_month: true,
            month_start: shift_month(month(today), -3).unwrap_or_else(|| month(today)),
            month_layouts: BTreeMap::new(),
            month_heights: Vec::new(),
            month_width: 0.0,
            month_left: 0.0,
            month_ppp: 0.0,
            calendar_offset: None,
            month_scroll_top: 0.0,
            year_start: (today.year() - 2).max(1),
            year_offset: None,
            year_heights: Vec::new(),
            ensured: horizon(today),
        }
    }
    fn screen(&self) -> Screen {
        if self.finance {
            Screen::Finance
        } else if self.list {
            Screen::List
        } else {
            Screen::Calendar
        }
    }
    fn is_calendar(&self) -> bool {
        !self.list && !self.finance
    }
    fn can_create_task(&self) -> bool {
        self.list || self.finance || self.visible_stage() != Stage::Year
    }
    fn resolve_pending_projected(&mut self) {
        let Some(pending) = self.finance_state.pending_projected.clone() else {
            return;
        };
        let Some(snap) = self.snapshot.clone() else {
            return;
        };
        match pending {
            PendingProjected::Task { series, index, op } => {
                if let Some((&task_id, _)) = snap.store.tasks.iter().find(|(_, task)| {
                    task.occurrence
                        .as_ref()
                        .is_some_and(|o| o.series == series && o.index == index)
                }) {
                    self.finance_state.pending_projected = None;
                    match op {
                        ProjectedOp::OpenEditor => {
                            if self.editor.is_none() {
                                self.editor =
                                    Some(Editor::edit(task_id, &snap.store, self.today));
                            }
                        }
                        ProjectedOp::InlineUpdate {
                            title,
                            date,
                            finance,
                            future,
                        } => {
                            self.apply_inline_task_update(
                                &snap.store,
                                task_id,
                                title,
                                date,
                                finance,
                                future,
                            );
                        }
                        ProjectedOp::Delete { future } => {
                            self.send(Command::Remove(task_id, future));
                        }
                    }
                }
            }
            PendingProjected::Transaction { series, index, op } => {
                if let Some((&tx_id, _)) = snap.store.transactions.iter().find(|(_, tx)| {
                    tx.occurrence
                        .as_ref()
                        .is_some_and(|o| o.series == series && o.index == index)
                }) {
                    self.finance_state.pending_projected = None;
                    match op {
                        ProjectedOp::OpenEditor => {
                            if self.editor.is_none() {
                                self.editor = Some(Editor::edit_transaction(
                                    tx_id,
                                    &snap.store,
                                    self.today,
                                ));
                            }
                        }
                        ProjectedOp::InlineUpdate {
                            title,
                            date,
                            finance,
                            future,
                        } => {
                            self.apply_inline_transaction_update(
                                &snap.store,
                                tx_id,
                                title,
                                date,
                                finance,
                                future,
                            );
                        }
                        ProjectedOp::Delete { future } => {
                            self.send(Command::RemoveTransaction(tx_id, future));
                        }
                    }
                }
            }
        }
    }

    fn apply_inline_transaction_update(
        &mut self,
        store: &Store,
        id: Id,
        title: String,
        date: Date,
        finance: FinanceEntry,
        future: bool,
    ) {
        let Some(tx) = store.transactions.get(&id) else {
            return;
        };
        let rule = if future {
            tx.occurrence.as_ref().and_then(|o| {
                store
                    .transaction_series
                    .get(&o.series)
                    .map(|s| editor::remaining_series_rule(&s.rule, s.start, o.index))
            })
        } else {
            None
        };
        let draft = TransactionDraft {
            title,
            notes: tx.notes.clone(),
            date,
            rule,
            finance,
        };
        self.send(Command::EditTransaction(id, draft, future));
    }

    fn apply_inline_task_update(
        &mut self,
        store: &Store,
        id: Id,
        title: String,
        date: Date,
        finance: FinanceEntry,
        future: bool,
    ) {
        let Some(task) = store.tasks.get(&id) else {
            return;
        };
        let rule = if future {
            task.occurrence.as_ref().and_then(|o| {
                store
                    .series
                    .get(&o.series)
                    .map(|s| editor::remaining_series_rule(&s.rule, s.start, o.index))
            })
        } else {
            None
        };
        let draft = Draft {
            title,
            notes: task.notes.clone(),
            due: Some(date),
            due_time: task.due_time,
            timezone: task.timezone.clone(),
            location: task.location.clone(),
            url: task.url.clone(),
            ics_uid: task.ics_uid.clone(),
            priority: task.priority,
            rule,
            finance: Some(finance),
        };
        self.send(Command::Edit(id, draft, future));
    }
    fn send(&mut self, command: Command) -> bool {
        if self.pending {
            return false;
        }
        let deletion_message = match &command {
            Command::Remove(_, true)
            | Command::RemoveEvent(_, true)
            | Command::RemoveReminder(_, true)
            | Command::RemoveTransaction(_, true) => {
                Some("This and Future Occurrences Deleted".to_owned())
            }
            Command::Remove(id, false) => Some(deleted_msg(
                self.snapshot
                    .as_ref()
                    .and_then(|s| s.store.tasks.get(id))
                    .map(|t| t.title.as_str()),
                "Task Deleted",
            )),
            Command::RemoveEvent(id, false) => Some(deleted_msg(
                self.snapshot
                    .as_ref()
                    .and_then(|s| s.store.events.get(id))
                    .map(|e| e.title.as_str()),
                "Event Deleted",
            )),
            Command::RemoveReminder(id, false) => Some(deleted_msg(
                self.snapshot
                    .as_ref()
                    .and_then(|s| s.store.reminders.get(id))
                    .map(|r| r.title.as_str()),
                "Reminder Deleted",
            )),
            Command::RemoveTransaction(id, false) => Some(deleted_msg(
                self.snapshot
                    .as_ref()
                    .and_then(|s| s.store.transactions.get(id))
                    .map(|tx| tx.title.as_str()),
                "Transaction Deleted",
            )),
            Command::RemoveBudget(id) => {
                match self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.store.budgets.get(id))
                {
                    Some(Budget {
                        target: BudgetTarget::Overall,
                        ..
                    }) => Some("Overall Cap Budget Deleted".to_owned()),
                    Some(Budget {
                        target: BudgetTarget::Category(cat),
                        ..
                    }) => Some(deleted_msg(Some(cat.as_str()), "Budget Deleted")),
                    None => Some("Budget Deleted".to_owned()),
                }
            }
            _ => None,
        };
        let restoring = match &command {
            Command::UndoRemove(token) => Some(*token),
            _ => None,
        };
        let undo_move = match &command {
            Command::UndoMove(token) => Some(*token),
            _ => None,
        };
        if self.worker.send.send(command).is_ok() {
            self.pending = true;
            self.pending_since = Some(std::time::Instant::now());
            self.error = None;
            self.task_notices
                .retain(|entry| !matches!(entry.action, TaskNoticeAction::StorageError));
            if let Some(message) = deletion_message {
                self.submitted_deletion = Some(self.undo_notice(message));
            }
            self.undo_in_flight = restoring;
            self.undo_move_in_flight = undo_move;
            self.context.request_repaint();
            true
        } else {
            let message = "The storage worker is unavailable. Close and reopen the app.".to_owned();
            self.error = Some(message.clone());
            self.error_notice(message, TaskNoticeAction::StorageError);
            false
        }
    }

    fn undo_notice(&mut self, message: impl Into<String>) -> Notification {
        self.new_notice(message, Some(UNDO_LIFETIME))
    }

    fn new_notice(
        &mut self,
        message: impl Into<String>,
        lifetime: Option<std::time::Duration>,
    ) -> Notification {
        self.notice_sequence += 1;
        Notification::new(self.notice_sequence, message, lifetime)
    }

    fn task_notice(
        &mut self,
        message: String,
        action: TaskNoticeAction,
        lifetime: Option<std::time::Duration>,
    ) {
        if let Some(kind) = action.singleton_kind() {
            self.task_notices
                .retain(|entry| entry.action.singleton_kind() != Some(kind));
        }
        let notice = self.new_notice(message, lifetime);
        self.task_notices.push(TaskNotice { notice, action });
    }

    fn error_notice(&mut self, message: String, action: TaskNoticeAction) {
        if let Some(kind) = action.singleton_kind() {
            self.task_notices
                .retain(|entry| entry.action.singleton_kind() != Some(kind));
        }
        self.notice_sequence += 1;
        let notice = Notification::error(self.notice_sequence, message);
        self.task_notices.push(TaskNotice { notice, action });
    }

    fn queue_or_send_undo(&mut self, command: Command) {
        if !self.pending {
            self.send(command);
            return;
        }
        let duplicate = self.queued_undos.iter().any(|existing| match (existing, &command) {
            (Command::UndoRemove(a), Command::UndoRemove(b))
            | (Command::UndoMove(a), Command::UndoMove(b)) => a == b,
            _ => false,
        });
        if !duplicate {
            self.queued_undos.push_back(command);
        }
    }

    fn take_recoverable_draft(&mut self, index: usize) -> Option<Editor> {
        if index >= self.recoverable_drafts.len() {
            return None;
        }
        let editor = self.recoverable_drafts.remove(index);
        self.task_notices.retain_mut(|entry| {
            if let TaskNoticeAction::RecoverDraft(target) = &mut entry.action {
                if *target == index {
                    return false;
                }
                *target -= usize::from(*target > index);
            }
            true
        });
        Some(editor)
    }

    fn discard_recoverable_draft(&mut self, index: usize) {
        self.take_recoverable_draft(index);
    }

    fn recover_draft_at(&mut self, index: usize) {
        if let Some(editor) = self.take_recoverable_draft(index) {
            let focus = self.context.memory(|memory| memory.focused());
            self.reopen_draft(editor, focus);
        }
    }

    fn reopen_draft(&mut self, mut editor: Editor, return_focus: Option<egui::Id>) {
        if editor.id.is_some_and(|id| {
            self.snapshot
                .as_ref()
                .is_some_and(|s| !s.store.tasks.contains_key(&id))
        }) {
            editor.id = None;
            editor.series_rule = None;
        }
        editor.focus = true;
        editor.repeat_panel_open = false;
        editor.schedule_draft = None;
        self.return_focus = return_focus;
        self.editor = Some(editor);
    }

    fn refresh_after_task_change(&mut self) {
        self.hidden_rows_dirty = true;
        self.refresh_rows(true);
        self.month_width = 0.0;
        self.month_layouts.clear();
    }

    fn poll(&mut self) {
        while let Ok(reply) = self.worker.receive.try_recv() {
            self.can_undo = reply.can_undo;
            if reply.preview {
                if let Ok(snapshot) = reply.snapshot {
                    self.rollback_snapshot = self.snapshot.replace(snapshot);
                    self.refresh_after_task_change();
                }
                continue;
            }
            let is_toggle = reply.toggle.is_some();
            let affects_later = reply.toggle.is_some_and(|id| self.affects_later(id));
            let overdue = reply.toggle.and_then(|id| self.overdue_task(id));
            let affects_overdue = overdue.is_some();
            let reopened_overdue = overdue.filter(|task| task.done).map(|task| task.id);
            let refresh_after_edit = reply.mutation && !is_toggle;
            let mut submitted = None;
            let mut undone_remove = None;
            let mut undone_move = None;
            let refresh_sidebar = if let Some(id) = reply.toggle {
                self.completions
                    .pending
                    .remove(&id)
                    .is_some_and(|completion| completion.refresh_sidebar)
            } else {
                self.pending = false;
                self.pending_since = None;
                undone_remove = self.undo_in_flight.take();
                undone_move = self.undo_move_in_flight.take();
                submitted = self.submitted_editor.take();
                false
            };
            let range = if !reply.mutation {
                self.pending_range.take()
            } else {
                None
            };
            let mut clock_changed = false;
            let previous_warning = self.save_warning.clone();
            self.save_warning = reply.warning;
            match (&previous_warning, &self.save_warning) {
                (_, Some(warning)) if previous_warning.as_deref() != Some(warning.as_str()) => {
                    self.error_notice(warning.clone(), TaskNoticeAction::SaveWarning);
                }
                (Some(_), None) => {
                    self.task_notices
                        .retain(|entry| !matches!(entry.action, TaskNoticeAction::SaveWarning));
                }
                _ => {}
            }
            match reply.snapshot {
                Ok(snapshot) => {
                    if let Some((through, clock)) = range {
                        self.ensured = through;
                        clock_changed = self.today != clock;
                        self.today = clock;
                    }
                    if !is_toggle {
                        self.error = None;
                    }
                    if refresh_after_edit {
                        self.completions
                            .failed
                            .retain(|id, _| snapshot.store.tasks.contains_key(id));
                    }
                    let has_failed_completion = !self.completions.failed.is_empty();
                    self.task_notices.retain(|entry| match entry.action {
                        TaskNoticeAction::UndoRemove(token) => Some(token) != undone_remove,
                        TaskNoticeAction::UndoMove(token) => Some(token) != undone_move,
                        TaskNoticeAction::ShowTask(id) => snapshot.store.tasks.contains_key(&id),
                        TaskNoticeAction::RecoverDraft(_) | TaskNoticeAction::SaveWarning => true,
                        TaskNoticeAction::RetryCalendar => range.is_none(),
                        TaskNoticeAction::StorageError => is_toggle,
                        TaskNoticeAction::CompletionError => has_failed_completion,
                    });
                    let mut removed_token = None;
                    match reply.saved_change {
                        Some(SavedChange::Added(id)) => self.added_task = Some(id),
                        Some(SavedChange::Removed(token)) => removed_token = Some(token),
                        Some(SavedChange::Moved { token, title, due }) => {
                            let title = notice_title(&title);
                            let message = due.map_or_else(
                                || format!("Removed the Due Date from “{title}”"),
                                |date| format!("Moved “{title}” to {}", date.format("%A, %-d %B")),
                            );
                            self.task_notice(
                                message,
                                TaskNoticeAction::UndoMove(token),
                                Some(UNDO_LIFETIME),
                            );
                        }
                        None => {}
                    }
                    if !is_toggle {
                        self.rollback_snapshot = None;
                        if let Some(notice) = self.submitted_deletion.take()
                            && let Some(token) = removed_token
                        {
                            if std::mem::take(&mut self.undo_queued) {
                                self.send(Command::UndoRemove(token));
                            } else if notice.expired() {
                                let _ = self.worker.send.send(Command::ForgetRemove(token));
                            } else {
                                self.task_notices.push(TaskNotice {
                                    notice,
                                    action: TaskNoticeAction::UndoRemove(token),
                                });
                            }
                        } else {
                            if let Some(token) = undone_move {
                            self.task_notices.retain(|entry| {
                                !matches!(entry.action, TaskNoticeAction::UndoMove(t) if t == token)
                            });
                            let _ = self.worker.send.send(Command::ForgetMove(token));
                        }
                        self.undo_queued = false;
                        }
                    }
                    let unchanged = self
                        .snapshot
                        .as_ref()
                        .is_some_and(|old| Arc::ptr_eq(old, &snapshot));

                    let completion_only = is_toggle
                        && self
                            .snapshot
                            .as_ref()
                            .is_some_and(|old| old.store.tasks.len() == snapshot.store.tasks.len());
                    if !self.list
                        && let Some(task) =
                            reopened_overdue.and_then(|id| snapshot.store.tasks.get(&id))
                        && !task.done
                        && task.due.is_some_and(|date| date < self.today)
                        && let Err(position) =
                            overdue_position(&self.sidebar_overdue, &snapshot.store, task)
                    {
                        self.sidebar_overdue.insert(position, task.id);
                    }
                    self.snapshot = Some(snapshot);
                    self.resolve_pending_projected();
                    if reopened_overdue.is_some() {
                        self.refresh_overdue();
                    }
                    if !unchanged {
                        self.hidden_rows_dirty = true;
                    }
                    if affects_later {
                        self.refresh_later();
                    }
                    let refresh = clock_changed;
                    if !refresh
                        && !refresh_sidebar
                        && (unchanged || (completion_only && !self.list))
                    {
                        continue;
                    }
                    self.refresh_rows(
                        refresh_sidebar
                            || refresh
                            || refresh_after_edit
                            || (!self.list && self.calendar_sidebar.values.is_empty()),
                    );
                    if !completion_only {
                        self.month_width = 0.0;
                        self.month_layouts.clear();
                    }
                }
                Err(error) => {
                    if let Some((_, clock)) = range {
                        self.failed_range_at = Some(self.selected);
                        self.failed_range_clock = Some(clock);
                    }
                    if let Some(id) = reply.toggle {
                        let message = format!("Could Not Save Task Completion. {error}");
                        self.completions.failed.insert(id, error);
                        self.error_notice(message, TaskNoticeAction::CompletionError);
                        if affects_overdue {
                            self.refresh_overdue();
                        }
                        self.hidden_rows_dirty = true;
                        if self.list {
                            self.rebuild_list();
                        }
                        if affects_later {
                            self.refresh_later();
                        }
                    } else {
                        if let Some(token) = undone_move {
                            self.task_notices.retain(|entry| {
                                !matches!(entry.action, TaskNoticeAction::UndoMove(t) if t == token)
                            });
                            let _ = self.worker.send.send(Command::ForgetMove(token));
                        }
                        self.undo_queued = false;
                        let save_failed = self.submitted_deletion.take().is_none();
                        if let Some(snapshot) = self.rollback_snapshot.take() {
                            self.snapshot = Some(snapshot);
                            self.resolve_pending_projected();
                            self.refresh_after_task_change();
                        }
                        let mut notified = false;
                        if range.is_some() {
                            self.error_notice(error.clone(), TaskNoticeAction::RetryCalendar);
                            notified = true;
                        }
                        if let Some(mut editor) = submitted {
                            editor.error = Some(error.clone());
                            editor.delete = false;
                            if save_failed {
                                let title = notice_title(&editor.form.title);
                                self.error_notice(
                                    format!("Couldn’t Save “{title}”"),
                                    TaskNoticeAction::RecoverDraft(self.recoverable_drafts.len()),
                                );
                                notified = true;
                            }
                            self.recoverable_drafts.push(editor);
                        }
                        if !notified {
                            self.error_notice(error.clone(), TaskNoticeAction::StorageError);
                        }
                        self.error = Some(error);
                    }
                }
            }
        }
        if !self.pending
            && let Some(command) = self.queued_undos.pop_front()
        {
            self.send(command);
        }
    }

    fn show_task(&mut self, id: Id) {
        let Some(task) = self.snapshot.as_ref().and_then(|s| s.store.tasks.get(&id)) else {
            return;
        };
        if self.list {
            let target = if self.completions.done(task) {
                ListView::Completed
            } else {
                ListView::Tasks
            };
            let same_view = self.list_view == target;
            let undated = task.due.is_none();
            if !same_view {
                self.set_list_view(target);
            }
            self.list_state.reveal_task(id, undated, same_view);
        } else if let Some(date) = task.due {
            let same_view =
                self.stage == Stage::Day && self.stage_zoom.is_none() && self.selected == date;
            self.stop_transition();
            if !same_view {
                self.selected = date;
                self.stage = Stage::Day;
                self.reset_calendar();
            } else {
                self.refresh(true);
            }
            self.day_rows.reveal_task(id, same_view);
        } else {
            self.calendar_sidebar.reveal_task(id, true);
        }
    }

    fn catch_notification(&mut self, ui: &mut Ui) {
        let modal_closed = self.editor.is_none() && self.ics_import.is_none();
        let submitted_ok = self.rollback_snapshot.is_some() && !self.undo_queued;
        let caught = self.banner.catch_flight(ui.ctx(), |id| {
            modal_closed
                && (self
                    .cancelled_drafts
                    .iter()
                    .any(|draft| draft.notice.id == id)
                    || (submitted_ok
                        && self
                            .submitted_deletion
                            .as_ref()
                            .is_some_and(|notice| notice.id == id && !notice.expired()))
                    || self.task_notices.iter().any(|entry| entry.notice.id == id))
        });
        if caught {
            ui.visuals_mut().disabled_alpha = 1.0;
            ui.disable();
        }
    }

    fn show_notification_banner(
        &mut self,
        ctx: &Context,
        bottom_edge: f32,
        modal_shown: bool,
    ) -> Option<Id> {
        let now = ctx.input(|input| input.time);
        let behind_modal = modal_shown || self.editor.is_some() || self.ics_import.is_some();
        let submitted_visible = self.rollback_snapshot.is_some() && !self.undo_queued;
        if !submitted_visible
            && let Some(notice) = &mut self.submitted_deletion
        {
            notice.pause(now);
        }
        let mut notices: Vec<(&mut Notification, Option<&str>)> = Vec::new();
        for draft in &mut self.cancelled_drafts {
            notices.push((&mut draft.notice, Some("Undo")));
        }
        if submitted_visible
            && let Some(notice) = self
                .submitted_deletion
                .as_mut()
                .filter(|notice| !notice.expired())
        {
            notices.push((notice, Some("Undo")));
        }
        for entry in &mut self.task_notices {
            let blocked = match entry.action {
                TaskNoticeAction::UndoRemove(token) => {
                    self.undo_in_flight == Some(token)
                        || self
                            .queued_undos
                            .iter()
                            .any(|cmd| matches!(cmd, Command::UndoRemove(t) if *t == token))
                }
                TaskNoticeAction::UndoMove(token) => {
                    self.undo_move_in_flight == Some(token)
                        || self
                            .queued_undos
                            .iter()
                            .any(|cmd| matches!(cmd, Command::UndoMove(t) if *t == token))
                }
                _ => false,
            };
            if blocked {
                entry.notice.pause(now);
            } else {
                notices.push((&mut entry.notice, entry.action.label()));
            }
        }
        notices.sort_by_key(|(notice, _)| notice.id);
        let events = self.banner.show(
            ctx,
            egui::Id::unique("undo_banner"),
            bottom_edge,
            behind_modal,
            &mut notices,
        );
        let mut revealed = None;
        for event in events {
            let id = match event {
                NotificationEvent::Action(id) | NotificationEvent::Dismissed(id) => id,
            };
            if let Some(index) = self
                .task_notices
                .iter()
                .position(|entry| entry.notice.id == id)
            {
                match (self.task_notices[index].action, event) {
                    (TaskNoticeAction::UndoRemove(token), NotificationEvent::Action(_)) => {
                        self.queue_or_send_undo(Command::UndoRemove(token));
                        ctx.request_repaint();
                        continue;
                    }
                    (TaskNoticeAction::UndoMove(token), NotificationEvent::Action(_)) => {
                        self.queue_or_send_undo(Command::UndoMove(token));
                        ctx.request_repaint();
                        continue;
                    }
                    _ => {}
                }
                let entry = self.task_notices.remove(index);
                match (entry.action, event) {
                    (TaskNoticeAction::UndoRemove(token), NotificationEvent::Dismissed(_)) => {
                        let _ = self.worker.send.send(Command::ForgetRemove(token));
                    }
                    (TaskNoticeAction::UndoMove(token), NotificationEvent::Dismissed(_)) => {
                        let _ = self.worker.send.send(Command::ForgetMove(token));
                    }
                    (TaskNoticeAction::RecoverDraft(index), NotificationEvent::Action(_)) => {
                        self.recover_draft_at(index);
                    }
                    (TaskNoticeAction::RecoverDraft(index), NotificationEvent::Dismissed(_)) => {
                        self.discard_recoverable_draft(index);
                    }
                    (TaskNoticeAction::RetryCalendar, NotificationEvent::Action(_)) => {
                        self.failed_range_at = None;
                        self.failed_range_clock = None;
                        self.error = None;
                    }
                    (
                        TaskNoticeAction::RetryCalendar | TaskNoticeAction::StorageError,
                        NotificationEvent::Dismissed(_),
                    ) => {
                        self.error = None;
                    }
                    (TaskNoticeAction::SaveWarning, NotificationEvent::Dismissed(_)) => {
                        self.save_warning = None;
                    }
                    (TaskNoticeAction::ShowTask(task_id), NotificationEvent::Action(_)) => {
                        self.show_task(task_id);
                        revealed = Some(task_id);
                    }
                    _ => {}
                }
                ctx.request_repaint();
                continue;
            }
            match event {
                NotificationEvent::Action(id) => {
                    if let Some(index) = self
                        .cancelled_drafts
                        .iter()
                        .position(|draft| draft.notice.id == id)
                    {
                        let draft = self.cancelled_drafts.remove(index);
                        self.reopen_draft(draft.editor, draft.focus);
                    } else if self
                        .submitted_deletion
                        .as_ref()
                        .is_some_and(|notice| notice.id == id)
                    {
                        self.undo_queued = true;
                    }
                }
                NotificationEvent::Dismissed(id) => {
                    self.cancelled_drafts.retain(|draft| draft.notice.id != id);
                    if let Some(notice) = self
                        .submitted_deletion
                        .as_mut()
                        .filter(|notice| notice.id == id)
                    {
                        notice.expire();
                    }
                }
            }
            ctx.request_repaint();
        }
        revealed
    }
    fn refresh(&mut self, sidebar: bool) {
        if sidebar {
            self.refresh_sidebar_after_pending_completions();
        }
        self.refresh_rows(sidebar);
    }

    fn refresh_sidebar_after_pending_completions(&mut self) {
        for completion in self.completions.pending.values_mut() {
            completion.refresh_sidebar = true;
        }
    }

    fn set_list_view(&mut self, view: ListView) {
        self.list_state.switch_view(self.list_view, view);
        self.list_view = view;
        self.view_switch_started = None;
        self.rebuild_list();
    }

    fn switch_screen(&mut self, list: bool, now: f64) {
        self.switch_to_screen(if list { Screen::List } else { Screen::Calendar }, now);
    }

    fn switch_to_screen(&mut self, target: Screen, now: f64) {
        let current = self.screen();
        if current == target {
            return;
        }
        if current == Screen::Calendar {
            let destination = self.target_stage.or(self.reveal_stage);
            self.stop_transition();
            if let Some(stage) = destination
                && self.stage != stage
            {
                self.stage = stage;
                self.reset_calendar();
            }
        }
        self.prev_screen = current;
        self.calendar_sidebar.sidebar_motion = None;
        self.calendar_sidebar.reveal = None;
        self.list_state.clear_motion();
        self.day_rows.reveal = None;
        self.list = target == Screen::List;
        self.finance = target == Screen::Finance;
        if target == Screen::Calendar {
            self.refresh_sidebar_after_pending_completions();
        }
        if target != Screen::Finance {
            if std::mem::take(&mut self.hidden_rows_dirty) {
                self.refresh_rows(true);
            } else if target == Screen::List
                && self.list_state.groups.is_empty()
                && self.list_view == ListView::Tasks
            {
                self.rebuild_list();
            } else if target == Screen::Calendar
                && let Some(snapshot) = &self.snapshot
                && self.sidebar_overdue != snapshot.index.overdue
            {
                self.sidebar_overdue.clone_from(&snapshot.index.overdue);
                self.refresh_overdue();
            }
        }
        self.view_switch_started = Some(now);
        self.context.request_repaint();
    }

    fn refresh_rows(&mut self, sidebar: bool) {
        if self.list {
            self.rebuild_list();
            return;
        }
        let Some(s) = self.snapshot.clone() else {
            return;
        };
        let next_sidebar = if sidebar {
            self.sidebar_overdue.clone_from(&s.index.overdue);
            let mut rows = self.overdue_rows(&s);
            let today_events = s.index.events_on(self.today);
            let today_reminders: Vec<Id> = s
                .index
                .reminders_on(self.today)
                .iter()
                .copied()
                .filter(|id| !s.store.reminders[id].is_auto_completed(self.today, self.now_time))
                .collect();
            let today_tasks = s.index.on(self.today);
            if !today_events.is_empty() || !today_reminders.is_empty() || !today_tasks.is_empty() {
                rows.push(Row::Today);
                let mut today_rows: Vec<Row> = today_events
                    .iter()
                    .copied()
                    .map(|id| Row::Event(id, self.today))
                    .chain(today_reminders.into_iter().map(Row::Reminder))
                    .chain(today_tasks.iter().copied().map(Row::Task))
                    .collect();
                sort_sidebar_rows(&mut today_rows, &s.store);
                rows.extend(today_rows);
            }
            if !s.index.undated.is_empty() {
                rows.push(Row::Undated);
                rows.extend(s.index.undated.iter().copied().map(Row::Task));
            }
            let later_events = self.later_sidebar_event_ids(&s);
            let later_reminders = self.later_sidebar_reminder_ids(&s);
            let ids = self.later_sidebar_ids(&s);
            if !later_events.is_empty() || !later_reminders.is_empty() || !ids.is_empty() {
                rows.push(Row::Later);
                let mut later_rows: Vec<Row> = later_events
                    .into_iter()
                    .map(|id| Row::Event(id, s.store.events[&id].start))
                    .chain(later_reminders.into_iter().map(Row::Reminder))
                    .chain(ids.into_iter().map(Row::Task))
                    .collect();
                sort_sidebar_rows(&mut later_rows, &s.store);
                rows.extend(later_rows);
            }
            Some(rows)
        } else {
            None
        };
        let day_items = s.index.day_items_on(self.selected);
        let next_day: Vec<Row> = day_items
            .iter()
            .copied()
            .filter(|item| item_time_span(*item, &s.store, self.selected).is_none())
            .map(|item| match item {
                DayItem::Event(id) => Row::Event(id, self.selected),
                DayItem::Reminder(id) => Row::Reminder(id),
                DayItem::Task(id) => Row::Task(id),
            })
            .collect();
        self.day_timeline
            .set_items(self.selected, &s.store, day_items);
        if let Some(rows) = next_sidebar {
            self.calendar_sidebar.set(rows);
        } else {
            self.calendar_sidebar.width = 0.0;
        }
        self.day_rows.set(next_day);
    }

    fn overdue_task(&self, id: Id) -> Option<&Task> {
        self.snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.store.tasks.get(&id))
            .filter(|task| task.due.is_some_and(|date| date < self.today))
    }

    fn current_time(&self) -> Time {
        #[cfg(test)]
        if let Some(fixed) = self.fixed_now_time {
            return fixed;
        }
        Local::now().time()
    }

    fn later_sidebar_event_ids(&self, snapshot: &Snapshot) -> Vec<Id> {
        snapshot.index.later_events(&snapshot.store, self.today)
    }

    fn later_sidebar_reminder_ids(&self, snapshot: &Snapshot) -> Vec<Id> {
        snapshot
            .index
            .later_reminders(&snapshot.store, self.today, self.now_time)
    }

    fn later_sidebar_ids(&self, snapshot: &Snapshot) -> Vec<Id> {
        snapshot
            .index
            .later_with(&snapshot.store, self.today, |task| {
                self.completions.done(task)
            })
    }

    fn has_active_overdue(&self, snapshot: &Snapshot) -> bool {
        self.completions.counts(snapshot, self.today).1 > 0
    }

    fn overdue_rows(&self, snapshot: &Snapshot) -> Vec<Row> {
        if !self.has_active_overdue(snapshot) {
            return Vec::new();
        }

        let mut ids = self.sidebar_overdue.clone();
        for id in self.completions.pending.keys() {
            if let Some(task) = snapshot.store.tasks.get(id)
                && task.done
                && task.due.is_some_and(|date| date < self.today)
                && let Err(position) = overdue_position(&ids, &snapshot.store, task)
            {
                ids.insert(position, *id);
            }
        }
        if ids.is_empty() {
            return Vec::new();
        }
        std::iter::once(Row::Heading("Overdue".into()))
            .chain(ids.into_iter().map(Row::Task))
            .collect()
    }

    fn refresh_overdue(&mut self) {
        let Some(snapshot) = self.snapshot.as_ref().filter(|_| self.is_calendar()) else {
            return;
        };
        let overdue = self.overdue_rows(snapshot);
        let sidebar = &mut self.calendar_sidebar;
        let end = if sidebar.values.first().is_some_and(s_starts_overdue) {
            1 + sidebar.values[1..]
                .iter()
                .take_while(|row| matches!(row, Row::Task(_)))
                .count()
        } else {
            0
        };
        if sidebar.values[..end] != overdue {
            sidebar.values.splice(..end, overdue);
            sidebar.width = 0.0;
        }
    }

    fn affects_later(&self, id: Id) -> bool {
        self.is_calendar()
            && self
                .snapshot
                .as_ref()
                .and_then(|s| s.store.tasks.get(&id))
                .is_some_and(|task| {
                    task.occurrence.is_some() && task.due.is_some_and(|date| date >= self.today)
                })
    }

    fn refresh_later(&mut self) {
        let Some(s) = &self.snapshot else {
            return;
        };
        let ids = self.later_sidebar_ids(s);
        let rows = &mut self.calendar_sidebar;
        let start = rows
            .values
            .iter()
            .position(|row| matches!(row, Row::Later))
            .unwrap_or(rows.values.len());
        if rows.values[start..]
            .iter()
            .skip(1)
            .map(|row| match row {
                Row::Task(id) => Some(*id),
                _ => None,
            })
            .eq(ids.iter().copied().map(Some))
        {
            return;
        }
        rows.values.truncate(start);
        if !ids.is_empty() {
            rows.values.push(Row::Later);
            rows.values.extend(ids.into_iter().map(Row::Task));
        }
        rows.width = 0.0;
    }
    fn reset_calendar(&mut self) {
        self.calendar_scroll = None;
        self.day_rows.reveal = None;
        self.month_start = shift_month(month(self.selected), -3).unwrap_or(month(self.selected));
        self.month_heights.clear();
        self.calendar_offset = None;
        self.year_start = (self.selected.year() - 2).max(1);
        self.year_offset = None;
        self.year_heights.clear();
        self.refresh(true);
    }
    fn navigate(&mut self, amount: i32) {
        if !self.is_calendar() {
            return;
        }
        let next = match self.stage {
            Stage::Day => self
                .selected
                .checked_add_signed(Duration::days(i64::from(amount))),
            Stage::Month => shift_month(self.selected, amount),
            Stage::Year => shift_month(self.selected, amount * 12),
        };
        if let Some(next) = next.filter(|d| (1..=9999).contains(&d.year())) {
            self.scroll_calendar_to(self.stage, next, CalendarAnchor::Period);
        }
    }
    fn go_to_today(&mut self) {
        if self
            .calendar_scroll
            .as_ref()
            .is_some_and(|scroll| scroll.anchor == CalendarAnchor::Date)
        {
            return;
        }
        self.scroll_calendar_to(self.visible_stage(), self.today, CalendarAnchor::Date);
    }

    fn scroll_calendar_to(&mut self, stage: Stage, date: Date, anchor: CalendarAnchor) {
        let direction = (date - self.selected).num_days().signum() as f32;
        let recenter = self.stage != stage
            || match stage {
                Stage::Month => !(0..7).contains(&months_between(self.month_start, month(date))),
                Stage::Year => !(0..5).contains(&(date.year() - self.year_start)),
                Stage::Day => true,
            };
        self.stop_transition();
        self.stage = stage;
        self.selected = date;
        if recenter {
            self.reset_calendar();
        } else {
            self.refresh(true);
        }
        if stage != Stage::Day {
            self.calendar_scroll = Some(CalendarScroll {
                anchor,
                motion: motion::Scroll::Requested {
                    approach: recenter.then_some(direction),
                },
            });
            self.context.request_repaint();
        }
    }

    fn calendar_scroll_offset(&mut self, ui: &Ui, current: f32, target: f32, extent: f32) -> f32 {
        let Some(scroll) = self.calendar_scroll.as_mut() else {
            return current;
        };
        let (offset, finished) = scroll.motion.offset(ui, current, target, extent);
        if finished {
            self.calendar_scroll = None;
        }
        offset
    }

    fn set_stage(&mut self, destination: Stage) {
        self.view_switch_started = None;
        self.calendar_scroll = None;
        if motion::reduced(&self.context) {
            self.stop_transition();
            if self.stage != destination {
                self.stage = destination;
                self.reset_calendar();
                self.context.request_repaint();
            }
            return;
        }
        self.target_stage = Some(destination);
        if self.stage_zoom.is_some() {
            return;
        }
        if self.stage == destination {
            self.target_stage = None;
            return;
        }
        let stage = match (self.stage, destination) {
            (Stage::Year, _) | (Stage::Day, _) => Stage::Month,
            (Stage::Month, stage) => stage,
        };
        let inward = (stage as u8) > (self.stage as u8);
        let anchor = if self.stage == Stage::Year {
            month(self.selected)
        } else {
            self.selected
        };
        if inward
            && self
                .calendar_paint
                .as_ref()
                .is_some_and(|paint| !paint.cards.contains_key(&anchor))
        {
            self.reveal_stage = Some(destination);
            self.reset_calendar();
            self.context.request_repaint();
            return;
        }
        self.reveal_stage = None;
        self.stage_zoom = self.calendar_paint.clone().map(|source| StageZoom {
            started: None,
            prepared_frame: None,
            source,
            middle: None,
            from_stage: self.stage,
            to_stage: destination,
            date: self.selected,
        });
        self.stage = stage;
        self.reset_calendar();
        self.context.request_repaint();
    }
    fn stop_transition(&mut self) {
        self.calendar_scroll = None;
        self.stage_zoom = None;
        self.target_stage = None;
        self.reveal_stage = None;
    }
    fn zoom(&mut self, amount: i32) {
        if !self.is_calendar() {
            return;
        }
        let stage = match (self.target_stage.unwrap_or(self.stage), amount < 0) {
            (Stage::Year, false) | (Stage::Day, true) => Stage::Month,
            (Stage::Month, true) => Stage::Year,
            (Stage::Month, false) => Stage::Day,
            (x, _) => x,
        };
        self.set_stage(stage);
    }
    fn act(&mut self, action: Action) {
        if self.editor.is_some() || self.ics_import.is_some() || self.snapshot.is_none() {
            return;
        }
        let previous_focus = self.context.memory(|m| m.focused());
        match action {
            Action::New(due) if self.can_create_task() => {
                let due = due.or_else(|| {
                    (self.is_calendar() && self.visible_stage() == Stage::Day)
                        .then_some(self.selected)
                });
                self.editor = Some(if self.finance {
                    Editor::new_transaction(due.unwrap_or(self.today), self.today)
                } else {
                    Editor::new(due, self.today)
                });
            }
            Action::NewEventAt(date, start, end) if self.can_create_task() => {
                self.editor = Some(Editor::new_event_at(date, start, end, self.today));
            }
            Action::Edit(id) => {
                if let Some(store) = self.editable_store(|s| s.tasks.contains_key(&id)) {
                    self.editor = Some(Editor::edit(id, store, self.today));
                }
            }
            Action::EditEvent(id) => {
                if let Some(store) = self.editable_store(|s| s.events.contains_key(&id)) {
                    self.editor = Some(Editor::edit_event(id, store, self.today));
                }
            }
            Action::EditReminder(id) => {
                if let Some(store) = self.editable_store(|s| s.reminders.contains_key(&id)) {
                    self.editor = Some(Editor::edit_reminder(id, store, self.today));
                }
            }
            Action::EditTransaction(id) => {
                if let Some(store) = self.editable_store(|s| s.transactions.contains_key(&id)) {
                    self.editor = Some(Editor::edit_transaction(id, store, self.today));
                }
            }
            Action::Toggle(id) => {
                if self.completions.pending.contains_key(&id)
                    || self
                        .rollback_snapshot
                        .as_ref()
                        .is_some_and(|old| !old.store.tasks.contains_key(&id))
                {
                    return;
                }
                if self.worker.send.send(Command::Toggle(id)).is_ok() {
                    let completing = self
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.store.tasks.get(&id))
                        .is_some_and(|task| !self.completions.done(task));
                    if self.list {
                        let now = self.context.input(|i| i.time);
                        self.list_state
                            .begin_toggle_animation(&self.context, id, completing, now);
                    }
                    self.completions.failed.remove(&id);
                    if self.completions.failed.is_empty() {
                        self.task_notices.retain(|entry| {
                            !matches!(entry.action, TaskNoticeAction::CompletionError)
                        });
                    }
                    self.completions
                        .pending
                        .insert(id, PendingCompletion::default());
                    if !self.list
                        && let Some(task) = self.overdue_task(id)
                        && (task.done
                            || self
                                .snapshot
                                .as_ref()
                                .is_some_and(|s| !self.has_active_overdue(s)))
                    {
                        self.refresh_overdue();
                    }
                    self.hidden_rows_dirty = true;
                    if self.list {
                        self.rebuild_list();
                    }
                    if self.affects_later(id) {
                        self.refresh_later();
                    }
                } else {
                    let error = "The storage worker is unavailable. Close and reopen the app.";
                    self.completions.failed.insert(id, error.into());
                    self.error_notice(
                        format!("Could Not Save Task Completion. {error}"),
                        TaskNoticeAction::CompletionError,
                    );
                }
                self.context.request_repaint();
            }
            Action::Stage(stage) => self.set_stage(stage),
            Action::Day(d) => {
                self.selected = d;
                self.set_stage(Stage::Day);
            }
            Action::Month(d) => {
                self.selected = d;
                self.set_stage(Stage::Month);
            }
            _ => {}
        }
        if self.editor.is_some() {
            self.return_focus = previous_focus;
        }
    }
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        let available = ui.available_size();
        if available.x < MIN_WINDOW_SIZE[0] || available.y < MIN_WINDOW_SIZE[1] {
            self.show_too_small(ui, available);
            return;
        }
        let ctx = ui.ctx().clone();
        self.catch_notification(ui);
        let required = self
            .stage_zoom
            .as_ref()
            .map_or_else(Default::default, |z| z.source.month_sections.clone());
        begin_capture(&ctx, self.selected, required);
        track_added_task(&ctx, self.added_task);
        let frame_time = ctx.input(|i| i.time);
        if let Some(zoom) = &mut self.stage_zoom
            && zoom.started.is_none()
            && zoom
                .prepared_frame
                .is_some_and(|frame| frame < ctx.cumulative_frame_nr())
        {
            zoom.started = Some(frame_time);
        }
        let ordinary_scroll = !ctx.input(|i| i.modifiers.alt) && motion::wheel_moved(&ctx);
        if ordinary_scroll || self.editor.is_some() {
            self.view_switch_started = None;
        }
        let view_progress = self.view_switch_started.map_or(1.0, |started| {
            motion::progress(&ctx, started, motion::MOVEMENT)
        });
        if view_progress >= 1.0 {
            self.view_switch_started = None;
        }
        if ordinary_scroll || !self.is_calendar() || self.editor.is_some() {
            if ordinary_scroll
                && let (Some(zoom), Some(paint)) = (&self.stage_zoom, &self.calendar_paint)
            {
                let stage = zoom.scroll_stage(paint, frame_time);
                if self.stage != stage {
                    self.stage = stage;
                    self.reset_calendar();
                }
            }
            self.stop_transition();
        } else if self.stage_zoom.as_ref().is_some_and(|z| {
            z.started
                .is_some_and(|start| frame_time - start >= z.duration())
        }) {
            self.stage_zoom = None;
        }
        if let Some(zoom) = &self.stage_zoom {
            self.selected = zoom.date;
        }
        let current_time = self.current_time();
        if current_time != self.now_time {
            let old_time = self.now_time;
            self.now_time = current_time;
            let reminder_changed = self.snapshot.as_ref().is_some_and(|s| {
                s.index.reminders_on(self.today).iter().any(|id| {
                    let r = &s.store.reminders[id];
                    r.is_auto_completed(self.today, old_time)
                        != r.is_auto_completed(self.today, current_time)
                })
            });
            if reminder_changed {
                self.hidden_rows_dirty = true;
                self.refresh_rows(true);
            }
        }
        let next_repaint = self
            .snapshot
            .as_ref()
            .and_then(|s| {
                s.index
                    .reminders_on(self.today)
                    .iter()
                    .filter_map(|id| {
                        let (_, rt) = s.store.reminders[id].effective_local_date_time();
                        rt.filter(|&t| t > self.now_time)
                            .map(|t| (t - self.now_time).num_seconds().max(1) as u64)
                    })
                    .min()
            })
            .map_or(30, |secs| secs.min(30));
        ctx.request_repaint_after(std::time::Duration::from_secs(next_repaint));
        let now = Local::now().date_naive();
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("ics"))
                })
                .collect()
        });
        if let Some(path) = dropped.first()
            && self.snapshot.is_some()
        {
            self.open_ics_path(path);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if let Some(editor) = self.editor.take_if(|editor| editor.changed()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                Popup::close_all(&ctx);
                self.dismiss_editor(&ctx, editor);
            } else if self.pending || !self.completions.pending.is_empty() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
        if self.editor.is_none()
            && self.ics_import.is_none()
            && !self.finance_state.has_modal()
            && self.snapshot.is_some()
        {
            let wheel = ctx.input(|i| {
                if self.is_calendar()
                    && i.modifiers.alt
                    && i.pointer.hover_pos().is_some_and(|p| {
                        self.calendar_paint
                            .as_ref()
                            .is_some_and(|paint| paint.bounds.contains(p))
                    })
                {
                    i.raw
                        .events
                        .iter()
                        .filter_map(|e| {
                            if let Event::MouseWheel { delta, .. } = e {
                                Some(delta.y)
                            } else {
                                None
                            }
                        })
                        .sum::<f32>()
                } else {
                    0.0
                }
            });
            if wheel != 0.0 {
                self.zoom(if wheel > 0.0 { -1 } else { 1 });
                ctx.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::N)) {
                if self.finance
                    && matches!(
                        self.finance_state.tab,
                        FinanceTab::Overview | FinanceTab::Ledger
                    )
                {
                    self.finance_state.focus_quick_entry(self.today);
                } else {
                    self.act(Action::New(None));
                }
            }
            if self.is_calendar() {
                if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowUp)) {
                    self.zoom(-1);
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowDown)) {
                    self.zoom(1);
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                    self.zoom(-1);
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft)) {
                    self.navigate(-1);
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight)) {
                    self.navigate(1);
                }
            }
        }
        let finance_saving = (self.pending
            && self
                .pending_since
                .is_some_and(|t| t.elapsed() >= std::time::Duration::from_millis(120)))
            || self.finance_state.pending_projected.is_some();
        if self.pending && !finance_saving {
            ctx.request_repaint_after(std::time::Duration::from_millis(125));
        }
        let blocked = self.editor.is_some() || self.ics_import.is_some() || self.snapshot.is_none();
        let mut actions = Vec::new();
        let mut prepare_next = None;
        let (_, overdue, undated) = self
            .snapshot
            .as_ref()
            .map_or((0, 0, 0), |s| self.completions.counts(s, self.today));
        let toolbar = Panel::top("toolbar")
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(PAPER)
                    .inner_margin(Margin::symmetric(20, 12)),
            )
            .show(ui, |ui| {
                ui.add_enabled_ui(!blocked, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(strong_text("Taskview", 13.0).color(MUTED));
                        ui.add_space(28.0);
                        let to = self.screen().index();
                        let from = if self.view_switch_started.is_some() {
                            self.prev_screen.index()
                        } else {
                            to
                        };
                        for (index, button) in components::animated_selection(
                            ui,
                            &["Calendar", "List", "Finance"],
                            from,
                            to,
                            view_progress,
                        )
                        .into_iter()
                        .enumerate()
                        {
                            if button.clicked() {
                                self.switch_to_screen(Screen::from_index(index), frame_time);
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if components::icon_action(
                                ui,
                                components::icons::Icon::Import,
                                components::ButtonKind::Quiet,
                                "Import .ics",
                            )
                            .clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .add_filter("iCalendar", &["ics"])
                                    .pick_file()
                            {
                                self.open_ics_path(&path);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if self.finance {
                            ui.label(strong_text("Finance", 30.0).color(INK));
                        } else if self.list {
                            ui.label(strong_text(self.list_view.title(), 30.0).color(INK));
                        } else {
                            self.period_heading(
                                ui,
                                self.stage_zoom.as_ref().map_or(self.stage, |z| z.to_stage),
                                30.0,
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.finance {
                                self.finance_state
                                    .render_toolbar_controls(ui, frame_time, finance_saving);
                            } else if self.list {
                                let active = self.list_view == ListView::Completed;
                                if self
                                    .list_state
                                    .completed_button(ui, active, frame_time)
                                    .clicked()
                                {
                                    self.set_list_view(if active {
                                        ListView::Tasks
                                    } else {
                                        ListView::Completed
                                    });
                                }
                            } else {
                                let stages = [Stage::Day, Stage::Month, Stage::Year];
                                let (from, to, progress) = self.stage_zoom.as_ref().map_or(
                                    (self.stage, self.stage, 1.0),
                                    |zoom| {
                                        (zoom.from_stage, zoom.to_stage, zoom.progress(frame_time))
                                    },
                                );
                                let buttons = components::animated_selection(
                                    ui,
                                    &["Day", "Month", "Year"],
                                    2 - from as usize,
                                    2 - to as usize,
                                    progress,
                                );
                                for (stage, button) in stages.into_iter().zip(buttons) {
                                    if button.clicked() {
                                        actions.push(Action::Stage(stage));
                                    }
                                }
                                ui.add_space(18.0);
                                if components::period_action(
                                    ui,
                                    components::PeriodAction::Next,
                                    components::ButtonKind::Secondary,
                                    "Next · Right Arrow",
                                )
                                .clicked()
                                {
                                    self.navigate(1);
                                }
                                if components::period_action(
                                    ui,
                                    components::PeriodAction::Today,
                                    components::ButtonKind::Secondary,
                                    "Return to Today",
                                )
                                .clicked()
                                {
                                    self.go_to_today();
                                }
                                if components::period_action(
                                    ui,
                                    components::PeriodAction::Previous,
                                    components::ButtonKind::Secondary,
                                    "Previous · Left Arrow",
                                )
                                .clicked()
                                {
                                    self.navigate(-1);
                                }
                            }
                        });
                    });
                });
            });
        let toolbar_rect = toolbar.response.rect;
        ui.painter().line_segment(
            [toolbar_rect.left_bottom(), toolbar_rect.right_bottom()],
            Stroke::new(1.0, LINE),
        );
        let mut finance_actions = Vec::new();
        if let Some(snapshot) = self.snapshot.clone() {
            let changes = self.completions.date_changes(&snapshot.store);
            let count_on = |date| {
                snapshot
                    .index
                    .counts
                    .get(&date)
                    .copied()
                    .unwrap_or(0)
                    .saturating_add_signed(changes.get(&date).copied().unwrap_or(0))
            };
            if self.finance {
                self.finance_state
                    .overview
                    .sync_prefs(&snapshot.store.finance_prefs);
            }
            let finance_overview_report =
                (self.finance && self.finance_state.tab == FinanceTab::Overview)
                    .then(|| self.finance_state.overview_report(&snapshot, self.today));
            let finance_report = (self.finance && self.finance_state.tab == FinanceTab::Trends)
                .then(|| self.finance_state.report(&snapshot, self.today));
            let finance_ledger_report =
                (self.finance && self.finance_state.tab == FinanceTab::Ledger)
                    .then(|| self.finance_state.ledger_report(&snapshot, self.today));
            if self.list {
                self.list_state.begin_frame();
            }
            let finance_undated: Option<&[Id]> = if let Some(overview) = &finance_overview_report {
                Some(&overview.undated_ids)
            } else if let Some(report) = &finance_report {
                Some(&report.undated_ids)
            } else if let Some(ledger) = &finance_ledger_report {
                Some(&ledger.undated_ids)
            } else {
                None
            };
            if let Some(undated_ids) = finance_undated
                && !undated_ids.is_empty()
            {
                let sidebar_width = self.list_sidebar_width(ui.available_width());
                show_sidebar_rail(ui, sidebar_width, blocked, |ui| {
                    self.finance_state.render_sidebar(
                        ui,
                        &snapshot.store,
                        undated_ids,
                        &mut finance_actions,
                    );
                });
            }
            if self.list && self.list_state.has_sidebar() {
                let sidebar_width = self.list_sidebar_width(ui.available_width());
                show_sidebar_rail(ui, sidebar_width, blocked, |ui| {
                    self.list_state.render_sidebar(
                        ui,
                        &snapshot,
                        self.today,
                        self.list_view,
                        &self.completions,
                        &mut actions,
                    );
                });
            }
            let is_calendar = self.is_calendar();
            let sidebar = &mut self.calendar_sidebar;
            let show_sidebar = !sidebar.values.is_empty()
                || sidebar
                    .sidebar_motion
                    .as_ref()
                    .is_some_and(|motion| motion.has_visible_rows());
            if is_calendar && !show_sidebar && sidebar.sidebar_motion.is_none() {
                sidebar.sidebar_motion =
                    Some(Box::new(sidebar_motion::SidebarMotion::empty_initialized()));
            }
            if is_calendar && show_sidebar {
                let sidebar_width = self.list_sidebar_width(ui.available_width());
                show_sidebar_rail(ui, sidebar_width, blocked, |ui| {
                    render_rows(
                        ui,
                        TaskView::Sidebar,
                        &mut self.calendar_sidebar,
                        &snapshot,
                        self.today,
                        self.now_time,
                        false,
                        overdue,
                        undated,
                        &self.completions,
                        &mut actions,
                    );
                });
            }
            CentralPanel::default()
                .frame(
                    Frame::new()
                        .fill(PAPER)
                        .inner_margin(Margin::symmetric(OUTER_GUTTER, 12)),
                )
                .show(ui, |pane| {
                    self.visible_cards.clear();
                    let pane_rect = pane.max_rect().intersect(pane.clip_rect());
                    let action_row = Rect::from_min_max(
                        pos2(
                            pane_rect.left(),
                            pane_rect.bottom() - components::ACTION_HEIGHT,
                        ),
                        pane_rect.right_bottom(),
                    );
                    let mut bounds = pane_rect;
                    if self.list {
                        bounds.max.y = action_row.top() - 8.0;
                    } else if self.stage == Stage::Day {
                        bounds.max += vec2(DAY_ACTION_GAP, DAY_ACTION_GAP);
                    }
                    let mut content = pane.new_child(
                        UiBuilder::new()
                            .id_salt((
                                "main_content",
                                self.screen(),
                                self.list.then_some(self.list_view),
                            ))
                            .max_rect(bounds),
                    );
                    content.set_clip_rect(bounds);
                    let ui = &mut content;
                    capture_enabled(&ctx, self.is_calendar());
                    let start = paint_index(ui);
                    let surface = match self.stage {
                        Stage::Month => Some(ElementId::MonthSurface(month(self.selected))),
                        Stage::Day => None,
                        Stage::Year => None,
                    };
                    if self.is_calendar()
                        && let Some(key) = surface
                    {
                        element(ui, key, |ui| ui.painter().rect_filled(bounds, 0, PAPER));
                    }
                    ui.scope(|ui| {
                        if self.stage_zoom.is_some() {
                            ui.visuals_mut().disabled_alpha = 1.0;
                            ui.disable();
                        }
                        ui.add_enabled_ui(!blocked, |ui| {
                            if self.finance {
                                let report_ref = finance_overview_report
                                    .as_deref()
                                    .map(FinanceReportRef::Overview)
                                    .or_else(|| {
                                        finance_ledger_report
                                            .as_deref()
                                            .map(FinanceReportRef::Ledger)
                                    })
                                    .or_else(|| {
                                        finance_report.as_deref().map(FinanceReportRef::Trends)
                                    });
                                self.finance_state.render_main(
                                    ui,
                                    report_ref,
                                    self.today,
                                    !self.pending,
                                    &mut finance_actions,
                                );
                            } else if self.is_calendar() && self.stage == Stage::Day {
                                self.day_panel(ui, &snapshot, &mut actions);
                            } else if self.list {
                                self.list_state.render_main(
                                    ui,
                                    &snapshot,
                                    self.today,
                                    self.now_time,
                                    self.list_view,
                                    &self.completions,
                                    &mut actions,
                                );
                            } else {
                                match self.stage {
                                    Stage::Month => self.months(ui, &snapshot, &mut actions),
                                    Stage::Year => {
                                        let today = self.today;
                                        let now_time = self.now_time;
                                        self.years(
                                            ui,
                                            &count_on,
                                            &|date| {
                                                let mut dots = [Color32::TRANSPARENT; 3];
                                                let mut len = 0usize;
                                                for id in snapshot.index.events_on(date) {
                                                    if let Some(event) = snapshot.store.events.get(id)
                                                    {
                                                        let color = theme::event_color(event.color);
                                                        if !dots[..len].contains(&color) {
                                                            dots[len] = color;
                                                            len += 1;
                                                            if len == 3 {
                                                                break;
                                                            }
                                                        }
                                                    }
                                                }
                                                if len < 3
                                                    && snapshot.index.has_active_reminders_on(
                                                        &snapshot.store,
                                                        date,
                                                        today,
                                                        now_time,
                                                    )
                                                {
                                                    dots[len] = ACCENT;
                                                    len += 1;
                                                }
                                                (dots, len)
                                            },
                                            &mut actions,
                                        );
                                    }
                                    Stage::Day => {}
                                }
                            }
                        });
                    });
                    if self.is_calendar() {
                        capture_span(ui, start);
                    }
                    capture_enabled(&ctx, false);
                    if self.is_calendar() {
                        let mut paint =
                            CalendarPaint::capture(&ctx, bounds, self.visible_cards.clone());
                        let required = self
                            .stage_zoom
                            .as_ref()
                            .map_or_else(Default::default, |z| z.source.month_sections.clone());
                        paint.complete_year_months(ui, &required, &count_on, self.today);
                        if let Some(zoom) = &mut self.stage_zoom {
                            zoom.source.complete_year_months(
                                ui,
                                &paint.month_sections,
                                &count_on,
                                self.today,
                            );
                            if zoom.prepare(self.stage, &paint, ctx.cumulative_frame_nr()) {
                                prepare_next = Some(zoom.to_stage);
                            }
                            zoom.paint(ui, &paint, frame_time);
                        }
                        self.calendar_paint = Some(paint);
                    }
                    if self.new_task_action(pane, action_row, frame_time, blocked) {
                        actions.push(Action::New(None));
                    }
                });
        } else {
            CentralPanel::default()
                .frame(Frame::new().fill(PAPER))
                .show(ui, |ui| {
                    if self.error.is_none() {
                        ui.centered_and_justified(|ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.add(Spinner::new().size(16.0).color(MUTED));
                                ui.label(RichText::new("Opening Your Calendar…").color(MUTED));
                            });
                        });
                    }
                });
        }
        if self.list {
            self.list_state.paint_flights(&ctx, frame_time);
        }
        let ics_import_shown = self.ics_import.is_some();
        self.show_ics_import_modal(&ctx);
        for action in finance_actions {
            match action {
                FinanceAction::EditTask(id) => actions.push(Action::Edit(id)),
                FinanceAction::EditTransaction(id) => actions.push(Action::EditTransaction(id)),
                FinanceAction::EditProjectedTask {
                    series,
                    index,
                    date,
                } => self.schedule_projected_edit(
                    PendingProjected::Task {
                        series,
                        index,
                        op: ProjectedOp::OpenEditor,
                    },
                    date,
                ),
                FinanceAction::EditProjectedTransaction {
                    series,
                    index,
                    date,
                } => self.schedule_projected_edit(
                    PendingProjected::Transaction {
                        series,
                        index,
                        op: ProjectedOp::OpenEditor,
                    },
                    date,
                ),
                FinanceAction::ToggleTask(id) => actions.push(Action::Toggle(id)),
                FinanceAction::QuickAddTransaction {
                    title,
                    date,
                    finance,
                } => {
                    self.send(Command::AddTransaction(TransactionDraft {
                        title,
                        notes: String::new(),
                        date,
                        rule: None,
                        finance,
                    }));
                }
                FinanceAction::InlineUpdateTransaction {
                    id,
                    title,
                    date,
                    finance,
                    future,
                } => {
                    if let Some(snap) = self.snapshot.clone() {
                        self.apply_inline_transaction_update(
                            &snap.store,
                            id,
                            title,
                            date,
                            finance,
                            future,
                        );
                    }
                }
                FinanceAction::InlineUpdateTask {
                    id,
                    title,
                    date,
                    finance,
                    future,
                } => {
                    if let Some(snap) = self.snapshot.clone() {
                        self.apply_inline_task_update(
                            &snap.store,
                            id,
                            title,
                            date,
                            finance,
                            future,
                        );
                    }
                }
                FinanceAction::InlineUpdateProjectedTransaction {
                    series,
                    index,
                    orig_date,
                    title,
                    date,
                    finance,
                    future,
                } => self.schedule_projected_edit(
                    PendingProjected::Transaction {
                        series,
                        index,
                        op: ProjectedOp::InlineUpdate {
                            title,
                            date,
                            finance,
                            future,
                        },
                    },
                    orig_date,
                ),
                FinanceAction::InlineUpdateProjectedTask {
                    series,
                    index,
                    orig_date,
                    title,
                    date,
                    finance,
                    future,
                } => self.schedule_projected_edit(
                    PendingProjected::Task {
                        series,
                        index,
                        op: ProjectedOp::InlineUpdate {
                            title,
                            date,
                            finance,
                            future,
                        },
                    },
                    orig_date,
                ),
                FinanceAction::DeleteTransaction { id, future } => {
                    self.send(Command::RemoveTransaction(id, future));
                }
                FinanceAction::DeleteTask { id, future } => {
                    self.send(Command::Remove(id, future));
                }
                FinanceAction::DeleteProjectedTransaction {
                    series,
                    index,
                    orig_date,
                    future,
                } => self.schedule_projected_edit(
                    PendingProjected::Transaction {
                        series,
                        index,
                        op: ProjectedOp::Delete { future },
                    },
                    orig_date,
                ),
                FinanceAction::DeleteProjectedTask {
                    series,
                    index,
                    orig_date,
                    future,
                } => self.schedule_projected_edit(
                    PendingProjected::Task {
                        series,
                        index,
                        op: ProjectedOp::Delete { future },
                    },
                    orig_date,
                ),
                FinanceAction::AddBudget(draft) => {
                    self.send(Command::AddBudget(draft));
                }
                FinanceAction::EditBudget(id, draft) => {
                    self.send(Command::EditBudget(id, draft));
                }
                FinanceAction::RemoveBudget(id) => {
                    self.send(Command::RemoveBudget(id));
                }
                FinanceAction::SetFinancePrefs(prefs) => {
                    self.send(Command::SetFinancePrefs(prefs));
                }
                FinanceAction::OpenLedgerFiltered { period, category } => {
                    self.finance_state.tab = FinanceTab::Ledger;
                    self.finance_state
                        .sheet
                        .apply_external_filter(period, category);
                }
            }
        }
        for action in actions {
            self.act(action);
        }
        if let Some(stage) = prepare_next
            && self.stage_zoom.is_some()
        {
            self.stage = stage;
            self.reset_calendar();
        }
        if self.stage_zoom.is_none()
            && self.is_calendar()
            && !blocked
            && let Some(stage) = self.reveal_stage.take().or(self.target_stage)
        {
            self.set_stage(stage);
        }
        let clock = if self.editor.is_some() {
            self.today
        } else {
            now
        };
        if self
            .failed_range_at
            .is_some_and(|date| date != self.selected)
            || self
                .failed_range_clock
                .is_some_and(|failed_clock| failed_clock != clock)
        {
            self.failed_range_at = None;
            self.failed_range_clock = None;
        }
        let through = horizon(self.selected).max(horizon(clock)).max(self.ensured);
        if !self.pending
            && self.completions.pending.is_empty()
            && self.snapshot.is_some()
            && self.failed_range_at != Some(self.selected)
            && (through > self.ensured || clock != self.today)
            && self.send(Command::Ensure(through, clock))
        {
            self.pending_range = Some((through, clock));
            self.failed_range_at = None;
            self.failed_range_clock = None;
        }
        if let Some(id) = self.added_task.take()
            && !added_task_visible(&ctx)
            && let Some(task) = self.snapshot.as_ref().and_then(|s| s.store.tasks.get(&id))
        {
            let title = notice_title(&task.title);
            let message = task.due.map_or_else(
                || format!("Added “{title}” with No Due Date"),
                |date| format!("Added “{title}” for {}", date.format("%-d %B")),
            );
            self.task_notice(
                message,
                TaskNoticeAction::ShowTask(id),
                Some(SHOW_TASK_LIFETIME),
            );
        }
        self.show_notification_banner(&ctx, ctx.content_rect().bottom(), ics_import_shown);
        self.show_editor(&ctx);
        components::focus_feedback(&ctx);
    }

    fn new_task_action(&self, pane: &mut Ui, row: Rect, now: f64, blocked: bool) -> bool {
        if self.finance {
            return false;
        }
        let visibility = if let Some(zoom) = &self.stage_zoom {
            let elapsed = zoom
                .started
                .map_or(0.0, |start| (now - start) / zoom.duration());
            let reveal = |progress: f64| motion::ease_out(((progress - 0.55) / 0.45) as f32);
            match (zoom.from_stage, zoom.to_stage) {
                (Stage::Year, _) => reveal(elapsed),
                (_, Stage::Year) => reveal(1.0 - elapsed),
                _ => 1.0,
            }
        } else if self.can_create_task() {
            1.0
        } else {
            0.0
        };
        if visibility == 0.0 {
            return false;
        }
        let mut ui = pane.new_child(
            UiBuilder::new()
                .id_salt("new_task_action")
                .max_rect(row.translate(vec2(0.0, (1.0 - visibility) * row.height())))
                .layout(Layout::right_to_left(Align::Center)),
        );
        ui.set_clip_rect(row);
        if !blocked {
            ui.visuals_mut().disabled_alpha = 1.0;
        }
        if blocked || visibility < 1.0 || !self.can_create_task() {
            ui.disable();
        }
        components::action_with_icon(
            &mut ui,
            components::Icon::Plus,
            "New Task",
            components::ButtonKind::Primary,
        )
        .clicked()
    }

    fn day_panel(&mut self, ui: &mut Ui, snapshot: &Snapshot, actions: &mut Vec<Action>) {
        let panel = ui.max_rect().intersect(ui.clip_rect());
        self.visible_cards.insert(self.selected, panel);
        element(ui, ElementId::DaySurface(self.selected), |ui| {
            ui.painter().add(day_surface(panel, BASE, Stage::Day))
        });
        let inner = panel.shrink(16.0);
        let marker = Rect::from_min_size(inner.min, DateMarker::DAY.size);
        DateMarker::DAY.paint(
            ui,
            self.selected,
            marker,
            self.selected == self.today,
            false,
        );
        let day_overdue = self.selected < self.today
            && snapshot
                .index
                .counts
                .get(&self.selected)
                .copied()
                .unwrap_or(0)
                > 0;
        paint_aligned_text(
            ui,
            pos2(marker.right() + 10.0, marker.center().y),
            Align2::LEFT_CENTER,
            relative_label(self.selected, self.today),
            if day_overdue {
                strong_font(14.0)
            } else {
                FontId::proportional(14.0)
            },
            if day_overdue { RED } else { MUTED },
        );
        let content = Rect::from_min_max(pos2(inner.left(), marker.bottom() + 12.0), inner.max);
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(content));
            self.day_timeline.render(
                ui,
                content,
                &day_timeline::DayRenderCtx {
                    selected: self.selected,
                    today: self.today,
                    now_time: self.now_time,
                    snapshot,
                    completions: &self.completions,
                },
                &mut self.day_rows,
                actions,
            );
        });
    }
    fn visible_stage(&self) -> Stage {
        self.stage_zoom
            .as_ref()
            .map_or(self.stage, |z| z.from_stage)
    }
    fn period_heading(&self, ui: &mut Ui, stage: Stage, size: f32) {
        if ui.layout().is_vertical() {
            ui.horizontal(|ui| self.period_heading(ui, stage, size));
            return;
        }

        let date = self.selected;
        let month_key = ElementId::MonthName(month(date));
        let weekday = ElementId::Weekday(month(date), date.weekday().num_days_from_monday());
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let text = |ui: &mut Ui, key, value: String| {
                element(ui, key, |ui| ui.label(strong_text(value, size).color(INK)))
            };
            match stage {
                Stage::Year => {
                    text(ui, ElementId::Year(date.year()), date.year().to_string());
                }
                Stage::Month => {
                    text(ui, month_key, date.format("%B").to_string());
                    ui.label(RichText::new(" ").size(size));
                    text(ui, ElementId::Year(date.year()), date.year().to_string());
                }
                Stage::Day => {
                    text(ui, weekday, date.format("%A, ").to_string());
                    let number = text(ui, ElementId::DayNumber(date), date.day().to_string());
                    if date == self.today {
                        element(ui, ElementId::Highlight(date), |ui| {
                            ui.painter()
                                .rect_filled(number.rect, 0, Color32::TRANSPARENT)
                        });
                    }
                    ui.label(RichText::new(" ").size(size));
                    text(ui, month_key, date.format("%B").to_string());
                    ui.label(RichText::new(" ").size(size));
                    text(ui, ElementId::Year(date.year()), date.year().to_string());
                }
            }
        });
    }
    fn show_too_small(&self, ui: &mut Ui, available: Vec2) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, PAPER);

        let reduced = motion::reduced(&ctx);
        if !reduced {
            ctx.request_repaint();
        }
        let time = if reduced { 0.0 } else { ctx.input(|i| i.time) };
        let (outer_gap, squish) = corner_push_pose(time);
        let short_side = rect.width().min(rect.height());
        let base_len = (short_side * 0.08).clamp(16.0, 26.0);
        let arm_len = base_len * (1.0 + 0.40 * squish);
        let thick = 6.0 * (1.0 - 0.35 * squish);

        let inset = outer_gap + thick * 0.5;
        let bracket_color = ACCENT;
        for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let corner = pos2(
                if sx < 0.0 {
                    rect.left() + inset
                } else {
                    rect.right() - inset
                },
                if sy < 0.0 {
                    rect.top() + inset
                } else {
                    rect.bottom() - inset
                },
            );
            let h_tip = corner + vec2(-sx * arm_len, 0.0);
            let v_tip = corner + vec2(0.0, -sy * arm_len);
            ui.painter().add(epaint::PathShape::line(
                vec![h_tip, corner, v_tip],
                Stroke::new(thick, bracket_color),
            ));
        }

        let w = available.x.round() as u32;
        let h = available.y.round() as u32;
        let w_color = hot_cold_color(available.x, MIN_RESIZE_SIZE[0], MIN_WINDOW_SIZE[0]);
        let h_color = hot_cold_color(available.y, MIN_RESIZE_SIZE[1], MIN_WINDOW_SIZE[1]);
        let title_size = (short_side * 0.075).clamp(16.0, 22.0);
        let size_text_size = (short_side * 0.055).clamp(13.0, 16.0);

        let title = ui.painter().layout_no_wrap(
            "Window Too Small".to_owned(),
            FontId::new(title_size, FontFamily::Name("semibold".into())),
            INK,
        );
        let mut job = egui::text::LayoutJob::default();
        let size_font = FontId::new(size_text_size, FontFamily::Name("semibold".into()));
        job.append(
            &w.to_string(),
            0.0,
            egui::TextFormat::simple(size_font.clone(), w_color),
        );
        job.append(
            " × ",
            0.0,
            egui::TextFormat::simple(size_font.clone(), MUTED),
        );
        job.append(
            &h.to_string(),
            0.0,
            egui::TextFormat::simple(size_font, h_color),
        );
        let size_galley = ui.painter().layout_job(job);

        let gap = 8.0;
        let total_h = title.size().y + gap + size_galley.size().y;
        let center = rect.center();
        let title_pos = pos2(center.x - title.size().x * 0.5, center.y - total_h * 0.5);
        let size_pos = pos2(
            center.x - size_galley.size().x * 0.5,
            title_pos.y + title.size().y + gap,
        );
        ui.painter().galley(title_pos, title, INK);
        ui.painter().galley(size_pos, size_galley, INK);
    }
}

fn corner_push_pose(time: f64) -> (f32, f32) {
    const CYCLE: f64 = 2.30;
    let t = time.rem_euclid(CYCLE) as f32;
    let rest = 18.0_f32;
    let rebound = 4.5_f32;
    if t < 0.40 {
        (rest, 0.0)
    } else if t < 0.76 {
        let u = (t - 0.40) / 0.36;
        let ease = u * u * u;
        (rest * (1.0 - ease), 0.0)
    } else if t < 0.84 {
        let u = (t - 0.76) / 0.08;
        let ease = 1.0 - (1.0 - u).powi(3);
        (0.0, ease)
    } else if t < 0.89 {
        (0.0, 1.0)
    } else if t < 1.07 {
        let u = (t - 0.89) / 0.18;
        let sponge = 1.0 - (1.0 - u) * (1.0 - u) * (1.0 + 0.45 * u);
        (0.0, (1.0 - sponge).max(0.0))
    } else if t < 1.27 {
        let u = (t - 1.07) / 0.20;
        let gap = if u < 0.45 {
            let v = u / 0.45;
            rebound * (3.0 * v * v - 2.0 * v * v * v)
        } else {
            let v = (u - 0.45) / 0.55;
            rebound * (1.0 - v * v)
        };
        (gap, 0.0)
    } else if t < 1.34 {
        let u = (t - 1.27) / 0.07;
        let ease = 1.0 - (1.0 - u).powi(3);
        (0.0, 0.85 * ease)
    } else if t < 1.39 {
        (0.0, 0.85)
    } else if t < 1.58 {
        let u = (t - 1.39) / 0.19;
        let sponge = 1.0 - (1.0 - u) * (1.0 - u) * (1.0 + 0.45 * u);
        (0.0, (0.85 * (1.0 - sponge)).max(0.0))
    } else if t < 1.90 {
        let u = (t - 1.58) / 0.32;
        let ease = 1.0 - (1.0 - u).powi(2);
        (rest * ease, 0.0)
    } else {
        (rest, 0.0)
    }
}
impl CalendarApp {
    fn open_ics_path(&mut self, path: &std::path::Path) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("calendar.ics")
            .to_owned();
        match std::fs::read_to_string(path) {
            Ok(content) => match crate::ics::parse_ics(&content, name, EventColor::default()) {
                Ok(preview) => {
                    self.ics_import = Some(IcsImportDialog {
                        preview,
                        duplicate_mode: crate::ics::DuplicateMode::Skip,
                        event_color: EventColor::default(),
                    });
                }
                Err(err) => {
                    self.error = Some(err);
                }
            },
            Err(err) => {
                self.error = Some(format!("Could not read .ics file: {err}"));
            }
        }
    }

    fn show_ics_import_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.ics_import.take() else {
            return;
        };
        let duplicates = self
            .snapshot
            .as_ref()
            .map_or(0, |s| crate::ics::count_duplicates(&s.store, &dialog.preview));
        let mut keep_open = true;
        let mut confirmed = false;

        if self.editor.is_none()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            keep_open = false;
        }

        let screen = ctx.content_rect();
        #[allow(deprecated)]
        egui::Area::new(egui::Id::new("ics_import_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, modal_backdrop(1.0));
            });

        #[allow(deprecated)]
        egui::Area::new(egui::Id::new("ics_import_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(BASE)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(DIALOG_RADIUS)
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_width(440.0);
                        ui.label(
                            RichText::new("Import .ics Calendar")
                                .size(18.0)
                                .strong()
                                .color(INK),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new(&dialog.preview.file_name).color(MUTED));
                        ui.add_space(12.0);

                        let ev_count = dialog.preview.events.len();
                        let task_count = dialog.preview.tasks.len();
                        ui.label(
                            RichText::new(format!(
                                "Found {ev_count} events and {task_count} tasks."
                            ))
                            .color(INK),
                        );
                        if dialog.preview.cancelled_skipped > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "Skipped {} cancelled items.",
                                    dialog.preview.cancelled_skipped
                                ))
                                .color(MUTED),
                            );
                        }
                        if duplicates > 0 {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "{duplicates} items match existing UIDs:"
                                ))
                                .color(INK),
                            );
                            ui.horizontal(|ui| {
                                selectable_value(
                                    ui,
                                    &mut dialog.duplicate_mode,
                                    crate::ics::DuplicateMode::Skip,
                                    "Skip Existing",
                                );
                                selectable_value(
                                    ui,
                                    &mut dialog.duplicate_mode,
                                    crate::ics::DuplicateMode::Update,
                                    "Update Existing",
                                );
                            });
                        }

                        if ev_count > 0 {
                            ui.add_space(10.0);
                            ui.label(RichText::new("Event Color").color(MUTED));
                            ui.horizontal_wrapped(|ui| {
                                for color in EventColor::ALL {
                                    selectable_value(
                                        ui,
                                        &mut dialog.event_color,
                                        color,
                                        color.label(),
                                    );
                                }
                            });
                        }

                        if !dialog.preview.warnings.is_empty() {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(format!(
                                    "Warnings ({}):",
                                    dialog.preview.warnings.len()
                                ))
                                .color(RED),
                            );
                            egui::ScrollArea::vertical()
                                .max_height(100.0)
                                .show(ui, |ui| {
                                    for w in &dialog.preview.warnings {
                                        ui.label(RichText::new(w).size(12.0).color(MUTED));
                                    }
                                });
                        }

                        ui.add_space(16.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary(ui, "Import").clicked() {
                                confirmed = true;
                                keep_open = false;
                            }
                            if components::action(ui, "Cancel", components::ButtonKind::Secondary)
                                .clicked()
                            {
                                keep_open = false;
                            }
                        });
                    });
            });

        if confirmed {
            self.send(Command::ImportIcs(
                dialog.preview,
                dialog.duplicate_mode,
                dialog.event_color,
            ));
        } else if keep_open {
            self.ics_import = Some(dialog);
        }
    }
    fn editable_store(&self, exists: impl Fn(&Store) -> bool) -> Option<&Store> {
        let snapshot = self.snapshot.as_ref()?;
        if exists(&snapshot.store)
            && self
                .rollback_snapshot
                .as_ref()
                .is_none_or(|old| exists(&old.store))
        {
            Some(&snapshot.store)
        } else {
            None
        }
    }

    fn schedule_projected_edit(&mut self, pending: PendingProjected, date: Date) {
        self.finance_state.pending_projected = Some(pending);
        let target = self.ensured.max(date);
        self.ensured = target;
        self.send(Command::Ensure(target, self.today));
    }
}

fn deleted_msg(title: Option<&str>, fallback: &str) -> String {
    title.map_or_else(
        || fallback.to_owned(),
        |title| format!("Deleted “{}”", notice_title(title)),
    )
}

fn show_sidebar_rail(ui: &mut Ui, width: f32, blocked: bool, add_contents: impl FnOnce(&mut Ui)) {
    Panel::right("sidebar_rail")
        .exact_size(width)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(RAIL).inner_margin(16))
        .show(ui, |ui| {
            ui.add_enabled_ui(!blocked, add_contents);
        });
}

impl eframe::App for CalendarApp {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
}

pub(crate) fn style(ctx: &Context) {
    components::configure(ctx);
}
fn selectable_value<'a, T: PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    value: T,
    text: impl IntoAtoms<'a>,
) -> Response {
    let mut response = components::selectable(ui, *current == value, text);
    if response.clicked() && *current != value {
        *current = value;
        response.mark_changed();
    }
    response
}

fn occurrence_scope(ui: &mut Ui, future: &mut bool) {
    ui.horizontal_wrapped(|ui| {
        for (scope, label) in [
            (false, "Only This Occurrence"),
            (true, "This and Future Occurrences"),
        ] {
            selectable_value(ui, future, scope, label);
        }
    });
}

fn primary(ui: &mut Ui, text: &str) -> Response {
    components::action(ui, text, components::ButtonKind::Primary)
}

fn aligned_galley(at: Pos2, anchor: Align2, text: Arc<egui::Galley>, color: Color32) -> Shape {
    let bounds = if text.mesh_bounds.is_finite() && text.mesh_bounds.is_positive() {
        text.mesh_bounds
    } else {
        text.rect
    };
    let placed = anchor.anchor_size(at, bounds.size());
    Shape::galley(placed.min - bounds.min.to_vec2(), text, color)
}
fn paint_aligned_text(
    ui: &Ui,
    at: Pos2,
    anchor: Align2,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
) -> Rect {
    let text = ui.painter().layout_no_wrap(text.into(), font, color);
    let shape = aligned_galley(at, anchor, text, color);
    let bounds = shape.visual_bounding_rect();
    ui.painter().add(shape);
    bounds
}
fn galley(ui: &Ui, text: String, size: f32, color: Color32, width: f32) -> Arc<egui::Galley> {
    components::balanced_text(
        ui,
        text::LayoutJob::simple(text, FontId::proportional(size), color, width.max(15.0)),
    )
}

#[cfg(test)]
impl CalendarApp {
    pub(crate) fn is_idle_with_snapshot(&self) -> bool {
        self.snapshot.is_some() && !self.pending && self.completions.pending.is_empty()
    }

    pub(crate) fn last_error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

#[cfg(test)]
mod tests;
