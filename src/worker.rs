use crate::{
    model::*,
    persistence::{SaveOutcome, TaskFile},
};
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
};

#[derive(Clone)]
pub struct Snapshot {
    pub store: Store,
    pub index: Index,
}
impl Snapshot {
    pub fn new(store: Store, today: Date) -> Self {
        let index = Index::new(&store, today);
        Self { store, index }
    }
}
pub enum Command {
    Add(Draft),
    Edit(Id, Draft, bool),
    Remove(Id, bool),
    AddEvent(EventDraft),
    EditEvent(Id, EventDraft, bool),
    RemoveEvent(Id, bool),
    AddReminder(ReminderDraft),
    EditReminder(Id, ReminderDraft, bool),
    RemoveReminder(Id, bool),
    ConvertTaskToEvent(Id, EventDraft, bool),
    ConvertEventToTask(Id, Draft, bool),
    AddTransaction(TransactionDraft),
    EditTransaction(Id, TransactionDraft, bool),
    RemoveTransaction(Id, bool),
    ConvertTaskToTransaction(Id, TransactionDraft, bool),
    ConvertTransactionToTask(Id, Draft, bool),
    UndoRemove(u64),
    ForgetRemove(u64),
    UndoMove(u64),
    ForgetMove(u64),
    Toggle(Id),
    Ensure(Date, Date),
    ImportIcs(
        crate::ics::IcsPreview,
        crate::ics::DuplicateMode,
        EventColor,
    ),
}
pub struct Reply {
    pub snapshot: std::result::Result<Arc<Snapshot>, String>,
    pub mutation: bool,
    pub toggle: Option<Id>,
    pub warning: Option<String>,
    pub preview: bool,
    pub can_undo: bool,
    pub saved_change: Option<SavedChange>,
}

pub enum SavedChange {
    Added(Id),
    Removed(u64),
    Moved {
        token: u64,
        title: String,
        due: Option<Date>,
    },
}

#[derive(Clone, Copy)]
struct DeletedSchedule {
    series: Id,
    previous_stop: Option<u32>,
    stopped_at: u32,
}

#[derive(Clone)]
enum Deletion {
    Tasks {
        items: Vec<Task>,
        schedule: Option<DeletedSchedule>,
    },
    Events {
        items: Vec<Event>,
        schedule: Option<DeletedSchedule>,
    },
    Reminders {
        items: Vec<Reminder>,
        schedule: Option<DeletedSchedule>,
    },
    Transactions {
        items: Vec<Transaction>,
        schedule: Option<DeletedSchedule>,
    },
}

enum LaterEdit {
    Task(Occurrence),
    Event(Occurrence),
    Reminder(Occurrence),
    Transaction(Occurrence),
}

struct SavedDeletion {
    token: u64,
    deletion: Arc<Deletion>,
}

struct SavedMove {
    token: u64,
    change: MoveUndo,
    deletion_snapshots: Vec<(u64, Arc<Deletion>, Arc<Deletion>)>,
}

enum MoveUndo {
    Date {
        before: Box<Task>,
        after: Box<Task>,
    },
    Schedule {
        tasks: Vec<(Id, Option<Task>, Option<Task>)>,
        previous_stop: Option<(Id, Option<u32>, u32)>,
        selected: Id,
        replacement: Id,
    },
}

impl MoveUndo {
    fn between(before: &Store, after: &Store, id: Id, replacement: Option<Id>) -> Self {
        let original = &before.tasks[&id];
        let Some(replacement) = replacement else {
            return Self::Date {
                before: Box::new(original.clone()),
                after: Box::new(after.tasks[&id].clone()),
            };
        };
        let previous_stop = original.occurrence.as_ref().map(|occurrence| {
            let series = &before.series[&occurrence.series];
            (
                series.id,
                series.stopped_before,
                series
                    .stopped_before
                    .unwrap_or(u32::MAX)
                    .min(occurrence.index),
            )
        });
        let mut tasks: Vec<_> = before
            .tasks
            .iter()
            .filter_map(|(&id, task)| {
                let edited = after.tasks.get(&id);
                (Some(task) != edited).then(|| (id, Some(task.clone()), edited.cloned()))
            })
            .collect();
        tasks.extend(
            after
                .tasks
                .range(replacement..)
                .filter(|&(&id, task)| id == replacement || Self::in_series(task, replacement))
                .map(|(&id, task)| (id, None, Some(task.clone()))),
        );
        Self::Schedule {
            tasks,
            previous_stop,
            selected: id,
            replacement,
        }
    }

    fn in_series(task: &Task, series: Id) -> bool {
        task.occurrence.as_ref().is_some_and(|o| o.series == series)
    }

    fn same_except_done(a: &Task, b: &Task) -> bool {
        a.id == b.id
            && a.title == b.title
            && a.notes == b.notes
            && a.due == b.due
            && a.priority == b.priority
            && a.occurrence == b.occurrence
            && a.finance == b.finance
    }

    fn restore(
        &self,
        store: &mut Store,
        through: Date,
        deletions: &[SavedDeletion],
    ) -> Result<()> {
        let conflict =
            || "The move can no longer be undone because the task or schedule changed.".to_owned();
        match self {
            Self::Date { before, after } => {
                let task = store.tasks.get_mut(&before.id).ok_or_else(conflict)?;
                if task.due != after.due || task.occurrence != after.occurrence {
                    return Err(conflict());
                }
                let date_only = task.title == before.title
                    && task.notes == before.notes
                    && task.priority == before.priority;
                task.due = before.due;
                if date_only {
                    task.occurrence.clone_from(&before.occurrence);
                }
            }
            Self::Schedule {
                tasks,
                previous_stop,
                selected,
                replacement,
            } => {
                if deletions.iter().any(|entry| {
                    entry
                        .deletion
                        .deleted_tasks()
                        .iter()
                        .any(|task| task.id == *replacement || Self::in_series(task, *replacement))
                }) {
                    return Err(conflict());
                }
                let mut selected_done = None;
                for (id, before, after) in tasks {
                    let current = store.tasks.get(id);
                    match (current, after) {
                        (Some(current), Some(after)) => {
                            if !Self::same_except_done(current, after) {
                                return Err(conflict());
                            }
                        }
                        (None, None) => {}
                        _ => return Err(conflict()),
                    }
                    if before.is_none() {
                        let task = current.ok_or_else(conflict)?;
                        if *id == *replacement
                            || task.occurrence.as_ref().is_some_and(|o| o.index == 0)
                        {
                            selected_done = Some(task.done);
                        } else if task.done {
                            return Err(conflict());
                        }
                    }
                }
                if let Some((id, previous, expected)) = previous_stop {
                    let series = store.series.get_mut(id).ok_or_else(conflict)?;
                    if series.stopped_before != Some(*expected) {
                        return Err(conflict());
                    }
                    series.stopped_before = *previous;
                }
                let replacement_is_series = store.series.remove(replacement);
                if let Some(series) = replacement_is_series {
                    if series.stopped_before.is_some() {
                        return Err(conflict());
                    }
                    let mut dependent_change = false;
                    store.tasks.retain(|id, task| {
                        if !Self::in_series(task, *replacement)
                            || tasks.binary_search_by_key(id, |entry| entry.0).is_ok()
                        {
                            return true;
                        }
                        dependent_change |=
                            task.done || task.occurrence.as_ref().is_some_and(|o| o.modified);
                        false
                    });
                    if dependent_change {
                        return Err(conflict());
                    }
                }
                for (id, before, _) in tasks {
                    if let Some(before) = before {
                        let mut task = before.clone();
                        if let Some(current) = store.tasks.get(id) {
                            task.done = current.done;
                        } else if id == selected {
                            task.done = selected_done.unwrap_or(task.done);
                        }
                        store.tasks.insert(*id, task);
                    } else {
                        store.tasks.remove(id);
                    }
                }
                store.ensure(through)?;
            }
        }
        Ok(())
    }
}

fn diff_deleted<T: Clone, S>(
    before: &std::collections::BTreeMap<Id, T>,
    after: &std::collections::BTreeMap<Id, T>,
    series: &std::collections::BTreeMap<Id, S>,
    id: Id,
    future: bool,
    occurrence: impl Fn(&T) -> Option<&Occurrence>,
    series_stop: impl Fn(&S) -> (Id, Option<u32>),
) -> (Vec<T>, Option<DeletedSchedule>) {
    let schedule = if future {
        occurrence(&before[&id]).map(|o| {
            let (series_id, previous_stop) = series_stop(&series[&o.series]);
            DeletedSchedule {
                series: series_id,
                previous_stop,
                stopped_at: o.index,
            }
        })
    } else {
        None
    };
    let items = if schedule.is_some() {
        before
            .iter()
            .filter(|(item_id, _)| !after.contains_key(item_id))
            .map(|(_, item)| item.clone())
            .collect()
    } else {
        vec![before[&id].clone()]
    };
    (items, schedule)
}

fn would_clamp_or_drop<T>(
    schedule: Option<DeletedSchedule>,
    items: &[T],
    occurrence: &Occurrence,
    keep_extra: impl Fn(&T) -> bool,
    item_occurrence: impl Fn(&T) -> Option<&Occurrence>,
) -> bool {
    let clamps = schedule.is_some_and(|s| {
        s.series == occurrence.series
            && s.previous_stop.is_none_or(|stop| stop > occurrence.index)
    });
    clamps
        || items.iter().any(|item| {
            !keep_extra(item)
                && item_occurrence(item).is_some_and(|deleted| {
                    !deleted.modified
                        && deleted.series == occurrence.series
                        && deleted.index >= occurrence.index
                })
        })
}

fn clamp_schedule_and_retain<T>(
    schedule: &mut Option<DeletedSchedule>,
    items: &mut Vec<T>,
    occurrence: &Occurrence,
    keep_extra: impl Fn(&T) -> bool,
    item_occurrence: impl Fn(&T) -> Option<&Occurrence>,
) {
    if let Some(schedule) = schedule
        && schedule.series == occurrence.series
    {
        schedule.previous_stop =
            Some(schedule.previous_stop.unwrap_or(u32::MAX).min(occurrence.index));
    }
    items.retain(|item| {
        keep_extra(item)
            || item_occurrence(item).is_none_or(|deleted| {
                deleted.modified
                    || deleted.series != occurrence.series
                    || deleted.index < occurrence.index
            })
    });
}

fn restore_deleted<T: Clone, S>(
    items: &[T],
    schedule: Option<DeletedSchedule>,
    map: &mut std::collections::BTreeMap<Id, T>,
    series_map: &mut std::collections::BTreeMap<Id, S>,
    item_id: impl Fn(&T) -> Id,
    get_stop: impl Fn(&S) -> Option<u32>,
    set_stop: impl Fn(&mut S, Option<u32>),
) {
    if let Some(schedule) = schedule
        && let Some(series) = series_map.get_mut(&schedule.series)
        && get_stop(series) == Some(schedule.stopped_at)
    {
        set_stop(series, schedule.previous_stop);
    }
    map.extend(items.iter().map(|item| (item_id(item), item.clone())));
}

impl Deletion {
    fn deleted_tasks(&self) -> &[Task] {
        match self {
            Self::Tasks { items, .. } => items,
            _ => &[],
        }
    }

    fn between(before: &Store, after: &Store, id: Id, future: bool) -> Self {
        let (items, schedule) = diff_deleted(
            &before.tasks,
            &after.tasks,
            &before.series,
            id,
            future,
            |t| t.occurrence.as_ref(),
            |s| (s.id, s.stopped_before),
        );
        Self::Tasks { items, schedule }
    }

    fn between_event(before: &Store, after: &Store, id: Id, future: bool) -> Self {
        let (items, schedule) = diff_deleted(
            &before.events,
            &after.events,
            &before.event_series,
            id,
            future,
            |e| e.occurrence.as_ref(),
            |s| (s.id, s.stopped_before),
        );
        Self::Events { items, schedule }
    }

    fn between_reminder(before: &Store, after: &Store, id: Id, future: bool) -> Self {
        let (items, schedule) = diff_deleted(
            &before.reminders,
            &after.reminders,
            &before.reminder_series,
            id,
            future,
            |r| r.occurrence.as_ref(),
            |s| (s.id, s.stopped_before),
        );
        Self::Reminders { items, schedule }
    }

    fn between_transaction(before: &Store, after: &Store, id: Id, future: bool) -> Self {
        let (items, schedule) = diff_deleted(
            &before.transactions,
            &after.transactions,
            &before.transaction_series,
            id,
            future,
            |t| t.occurrence.as_ref(),
            |s| (s.id, s.stopped_before),
        );
        Self::Transactions { items, schedule }
    }

    fn restore(&self, store: &mut Store) {
        match self {
            Self::Tasks { items, schedule } => restore_deleted(
                items,
                *schedule,
                &mut store.tasks,
                &mut store.series,
                |t| t.id,
                |s| s.stopped_before,
                |s, stop| s.stopped_before = stop,
            ),
            Self::Events { items, schedule } => restore_deleted(
                items,
                *schedule,
                &mut store.events,
                &mut store.event_series,
                |e| e.id,
                |s| s.stopped_before,
                |s, stop| s.stopped_before = stop,
            ),
            Self::Reminders { items, schedule } => restore_deleted(
                items,
                *schedule,
                &mut store.reminders,
                &mut store.reminder_series,
                |r| r.id,
                |s| s.stopped_before,
                |s, stop| s.stopped_before = stop,
            ),
            Self::Transactions { items, schedule } => restore_deleted(
                items,
                *schedule,
                &mut store.transactions,
                &mut store.transaction_series,
                |t| t.id,
                |s| s.stopped_before,
                |s, stop| s.stopped_before = stop,
            ),
        }
    }

    fn same_kind_schedule(&self, other: &Self) -> Option<DeletedSchedule> {
        match (self, other) {
            (Self::Tasks { schedule: Some(s), .. }, Self::Tasks { .. })
            | (Self::Events { schedule: Some(s), .. }, Self::Events { .. })
            | (Self::Reminders { schedule: Some(s), .. }, Self::Reminders { .. })
            | (Self::Transactions { schedule: Some(s), .. }, Self::Transactions { .. }) => Some(*s),
            _ => None,
        }
    }

    fn reconcile_undone_schedule(&mut self, undone: &Self) {
        let Some(undone_schedule) = undone.same_kind_schedule(self) else {
            return;
        };
        let schedule = match self {
            Self::Tasks { schedule, .. }
            | Self::Events { schedule, .. }
            | Self::Reminders { schedule, .. }
            | Self::Transactions { schedule, .. } => schedule,
        };
        if let Some(schedule) = schedule
            && schedule.series == undone_schedule.series
            && schedule.previous_stop == Some(undone_schedule.stopped_at)
        {
            schedule.previous_stop = undone_schedule.previous_stop;
        }
    }

    fn needs_reconcile_from(&self, undone: &Self) -> bool {
        let Some(undone_schedule) = undone.same_kind_schedule(self) else {
            return false;
        };
        let schedule = match self {
            Self::Tasks { schedule, .. }
            | Self::Events { schedule, .. }
            | Self::Reminders { schedule, .. }
            | Self::Transactions { schedule, .. } => *schedule,
        };
        schedule.is_some_and(|s| {
            s.series == undone_schedule.series
                && s.previous_stop == Some(undone_schedule.stopped_at)
        })
    }

    fn affected_by(&self, edit: &LaterEdit) -> bool {
        match (self, edit) {
            (Self::Tasks { items, schedule }, LaterEdit::Task(occurrence)) => {
                would_clamp_or_drop(*schedule, items, occurrence, |t| t.done, |t| {
                    t.occurrence.as_ref()
                })
            }
            (Self::Events { items, schedule }, LaterEdit::Event(occurrence)) => {
                would_clamp_or_drop(*schedule, items, occurrence, |_| false, |e| {
                    e.occurrence.as_ref()
                })
            }
            (Self::Reminders { items, schedule }, LaterEdit::Reminder(occurrence)) => {
                would_clamp_or_drop(*schedule, items, occurrence, |_| false, |r| {
                    r.occurrence.as_ref()
                })
            }
            (Self::Transactions { items, schedule }, LaterEdit::Transaction(occurrence)) => {
                would_clamp_or_drop(*schedule, items, occurrence, |_| false, |t| {
                    t.occurrence.as_ref()
                })
            }
            _ => false,
        }
    }

    fn preserve_later(&mut self, edit: &LaterEdit) {
        match (self, edit) {
            (Self::Tasks { items, schedule }, LaterEdit::Task(occurrence)) => {
                clamp_schedule_and_retain(
                    schedule,
                    items,
                    occurrence,
                    |t| t.done,
                    |t| t.occurrence.as_ref(),
                );
            }
            (Self::Events { items, schedule }, LaterEdit::Event(occurrence)) => {
                clamp_schedule_and_retain(
                    schedule,
                    items,
                    occurrence,
                    |_| false,
                    |e| e.occurrence.as_ref(),
                );
            }
            (Self::Reminders { items, schedule }, LaterEdit::Reminder(occurrence)) => {
                clamp_schedule_and_retain(
                    schedule,
                    items,
                    occurrence,
                    |_| false,
                    |r| r.occurrence.as_ref(),
                );
            }
            (Self::Transactions { items, schedule }, LaterEdit::Transaction(occurrence)) => {
                clamp_schedule_and_retain(
                    schedule,
                    items,
                    occurrence,
                    |_| false,
                    |t| t.occurrence.as_ref(),
                );
            }
            _ => {}
        }
    }
}
pub struct Worker {
    pub send: mpsc::Sender<Command>,
    pub receive: mpsc::Receiver<Reply>,
}
impl Worker {
    pub fn start(path: PathBuf, today: Date, wake: eframe::egui::Context) -> Self {
        Self::start_with_save(path, today, wake, false, TaskFile::save)
    }

    pub(crate) fn start_optimistic(
        path: PathBuf,
        today: Date,
        wake: eframe::egui::Context,
    ) -> Self {
        Self::start_with_save(path, today, wake, true, TaskFile::save)
    }

    fn start_with_save(
        path: PathBuf,
        today: Date,
        wake: eframe::egui::Context,
        optimistic: bool,
        save: impl FnMut(&TaskFile, &Store) -> Result<SaveOutcome> + Send + 'static,
    ) -> Self {
        Self::start_with_storage(today, wake, optimistic, move || TaskFile::open(&path), save)
    }

    pub(crate) fn start_sample(store: Store, today: Date, wake: eframe::egui::Context) -> Self {
        Self::start_with_storage(
            today,
            wake,
            true,
            move || Ok(((), store)),
            |_, _| Ok(SaveOutcome { warning: None }),
        )
    }

    fn start_with_storage<S>(
        today: Date,
        wake: eframe::egui::Context,
        optimistic: bool,
        open: impl FnOnce() -> Result<(S, Store)> + Send + 'static,
        mut save: impl FnMut(&S, &Store) -> Result<SaveOutcome> + Send + 'static,
    ) -> Self {
        let (send, commands) = mpsc::channel();
        let (replies, receive) = mpsc::channel();
        thread::spawn(move || {
            let opened = open().and_then(|(file, mut store)| {
                let generated = store.ensure(horizon(today))?;
                let warning = if store.ensure_next(today)? || generated {
                    save(&file, &store)?.warning
                } else {
                    None
                };
                Ok((file, store, warning))
            });
            let (file, store, mut warning) = match opened {
                Ok(value) => value,
                Err(error) => {
                    let _ = replies.send(Reply {
                        snapshot: Err(error),
                        mutation: false,
                        toggle: None,
                        warning: None,
                        preview: false,
                        can_undo: false,
                        saved_change: None,
                    });
                    wake.request_repaint();
                    return;
                }
            };

            let mut current = Arc::new(Snapshot::new(store, today));
            let _ = replies.send(Reply {
                snapshot: Ok(current.clone()),
                mutation: false,
                toggle: None,
                warning: warning.clone(),
                preview: false,
                can_undo: false,
                saved_change: None,
            });
            wake.request_repaint();
            let mut through = horizon(today);
            let mut clock = today;
            let mut deletion_sequence = 0;
            let mut deletions: Vec<SavedDeletion> = Vec::new();
            let mut move_sequence = 0;
            let mut moves: Vec<SavedMove> = Vec::new();
            while let Ok(command) = commands.recv() {
                if let Command::ForgetRemove(token) = command {
                    deletions.retain(|entry| entry.token != token);
                    continue;
                }
                if let Command::ForgetMove(token) = command {
                    moves.retain(|entry| entry.token != token);
                    continue;
                }
                let mutation = !matches!(command, Command::Ensure(..));
                let toggle = if let Command::Toggle(id) = &command {
                    Some(*id)
                } else {
                    None
                };
                let (next_through, next_clock) = match &command {
                    Command::Ensure(end, today) => (through.max(*end), *today),
                    _ => (through, clock),
                };

                if !mutation && next_clock == clock && !current.store.needs_ensure(next_through) {
                    through = next_through;
                    if replies
                        .send(Reply {
                            snapshot: Ok(current.clone()),
                            mutation,
                            toggle,
                            warning: warning.clone(),
                            preview: false,
                            can_undo: !deletions.is_empty(),
                            saved_change: None,
                        })
                        .is_err()
                    {
                        break;
                    }
                    wake.request_repaint();
                    continue;
                }
                let mut candidate = current.store.clone();
                let mut removed = None;
                let mut later_edit = None;
                let mut added = None;
                let mut moved = None;
                let mut saved_change = None;
                let undo = match &command {
                    Command::UndoRemove(token) => Some(*token),
                    _ => None,
                };
                let undo_move = match &command {
                    Command::UndoMove(token) => Some(*token),
                    _ => None,
                };
                let snapshot = match command {
                    Command::Add(d) => candidate.add(&d).and_then(|id| {
                        if d.rule.is_some() {
                            candidate.generate_new_series(id, through, false)?;
                        }
                        let first = d
                            .rule
                            .as_ref()
                            .zip(d.due)
                            .and_then(|(rule, due)| rule.at(due, 0));
                        added = Some((id, first));
                        Ok(())
                    }),
                    Command::Edit(id, d, future) => {
                        if future {
                            later_edit = current
                                .store
                                .tasks
                                .get(&id)
                                .and_then(|task| task.occurrence.clone())
                                .map(LaterEdit::Task);
                        }
                        candidate
                            .edit_with_replacement(id, &d, future, through)
                            .map(|replacement| {
                                let due = if let (Some(_), Some(rule), Some(date)) =
                                    (replacement, &d.rule, d.due)
                                {
                                    rule.at(date, 0)
                                } else {
                                    d.due
                                };
                                if current.store.tasks[&id].due != due {
                                    moved = Some((id, replacement, d.title, due));
                                }
                            })
                    }
                    Command::Remove(id, future) => candidate.remove(id, future).map(|()| {
                        removed = Some(Deletion::between(&current.store, &candidate, id, future));
                    }),
                    Command::AddEvent(d) => candidate.add_event(&d).and_then(|id| {
                        if d.rule.is_some() {
                            candidate.generate_new_event_series(id, through)?;
                        }
                        Ok(())
                    }),
                    Command::ImportIcs(preview, mode, color) => {
                        crate::ics::apply_import(&mut candidate, &preview, mode, color, through)
                            .map(|_| ())
                    }
                    Command::EditEvent(id, d, future) => {
                        if future {
                            later_edit = current
                                .store
                                .events
                                .get(&id)
                                .and_then(|ev| ev.occurrence.clone())
                                .map(LaterEdit::Event);
                        }
                        candidate.edit_event(id, &d, future, through)
                    }
                    Command::RemoveEvent(id, future) => {
                        candidate.remove_event(id, future).map(|()| {
                            removed = Some(Deletion::between_event(
                                &current.store,
                                &candidate,
                                id,
                                future,
                            ));
                        })
                    }
                    Command::AddReminder(d) => candidate.add_reminder(&d).and_then(|id| {
                        if d.rule.is_some() {
                            candidate.generate_new_reminder_series(id, through)?;
                        }
                        Ok(())
                    }),
                    Command::EditReminder(id, d, future) => {
                        if future {
                            later_edit = current
                                .store
                                .reminders
                                .get(&id)
                                .and_then(|rem| rem.occurrence.clone())
                                .map(LaterEdit::Reminder);
                        }
                        candidate.edit_reminder(id, &d, future, through)
                    }
                    Command::RemoveReminder(id, future) => {
                        candidate.remove_reminder(id, future).map(|()| {
                            removed = Some(Deletion::between_reminder(
                                &current.store,
                                &candidate,
                                id,
                                future,
                            ));
                        })
                    }
                    Command::ConvertTaskToEvent(id, d, future) => {
                        if future {
                            later_edit = current
                                .store
                                .tasks
                                .get(&id)
                                .and_then(|task| task.occurrence.clone())
                                .map(LaterEdit::Task);
                        }
                        candidate
                            .convert_task_to_event(id, &d, future, through)
                            .map(|_| ())
                    }
                    Command::ConvertEventToTask(id, d, future) => {
                        if future {
                            later_edit = current
                                .store
                                .events
                                .get(&id)
                                .and_then(|ev| ev.occurrence.clone())
                                .map(LaterEdit::Event);
                        }
                        candidate
                            .convert_event_to_task(id, &d, future, through)
                            .map(|_| ())
                    }
                    Command::AddTransaction(d) => candidate.add_transaction(&d).and_then(|id| {
                        if d.rule.is_some() {
                            candidate.generate_new_transaction_series(id, through)?;
                        }
                        Ok(())
                    }),
                    Command::EditTransaction(id, d, future) => {
                        if future {
                            later_edit = current
                                .store
                                .transactions
                                .get(&id)
                                .and_then(|tx| tx.occurrence.clone())
                                .map(LaterEdit::Transaction);
                        }
                        candidate.edit_transaction(id, &d, future, through)
                    }
                    Command::RemoveTransaction(id, future) => {
                        candidate.remove_transaction(id, future).map(|()| {
                            removed = Some(Deletion::between_transaction(
                                &current.store,
                                &candidate,
                                id,
                                future,
                            ));
                        })
                    }
                    Command::ConvertTaskToTransaction(id, d, future) => {
                        if future {
                            later_edit = current
                                .store
                                .tasks
                                .get(&id)
                                .and_then(|task| task.occurrence.clone())
                                .map(LaterEdit::Task);
                        }
                        candidate
                            .convert_task_to_transaction(id, &d, future, through)
                            .map(|_| ())
                    }
                    Command::ConvertTransactionToTask(id, d, future) => {
                        if future {
                            later_edit = current
                                .store
                                .transactions
                                .get(&id)
                                .and_then(|tx| tx.occurrence.clone())
                                .map(LaterEdit::Transaction);
                        }
                        candidate
                            .convert_transaction_to_task(id, &d, future, through)
                            .map(|_| ())
                    }
                    Command::UndoRemove(token) => deletions
                        .iter()
                        .find(|entry| entry.token == token)
                        .ok_or_else(|| "There is no deletion to undo.".to_owned())
                        .map(|entry| entry.deletion.restore(&mut candidate)),
                    Command::ForgetRemove(_) => Ok(()),
                    Command::UndoMove(token) => moves
                        .iter()
                        .find(|entry| entry.token == token)
                        .ok_or_else(|| "There is no move to undo.".to_owned())
                        .and_then(|entry| entry.change.restore(&mut candidate, through, &deletions)),
                    Command::ForgetMove(_) => Ok(()),
                    Command::Toggle(id) => candidate.toggle(id),
                    Command::Ensure(..) => candidate.ensure(next_through).map(|_| ()),
                }
                .and_then(|_| {
                    if toggle.is_none_or(|id| candidate.tasks[&id].occurrence.is_some()) {
                        candidate.ensure_next(next_clock)?;
                    }
                    let changed = toggle.is_some() || candidate != current.store;
                    let index = if let Some(id) = toggle
                        && candidate.tasks.len() == current.store.tasks.len()
                    {
                        current.index.after_toggle(&candidate, id, next_clock)
                    } else {
                        Index::new(&candidate, next_clock)
                    };
                    let next = Arc::new(Snapshot {
                        store: candidate,
                        index,
                    });
                    if optimistic && mutation && toggle.is_none() && changed {
                        let _ = replies.send(Reply {
                            snapshot: Ok(next.clone()),
                            mutation,
                            toggle,
                            warning: warning.clone(),
                            preview: true,
                            can_undo: removed.is_some()
                                || undo.map_or(!deletions.is_empty(), |token| {
                                    deletions.iter().any(|entry| entry.token != token)
                                }),
                            saved_change: None,
                        });
                        wake.request_repaint();
                    }
                    if changed {
                        warning = save(&file, &next.store)?.warning;
                    }
                    let mut deletion_snapshots = Vec::new();
                    if let Some(removed) = removed {
                        deletion_sequence += 1;
                        deletions.push(SavedDeletion {
                            token: deletion_sequence,
                            deletion: Arc::new(removed),
                        });
                        saved_change = Some(SavedChange::Removed(deletion_sequence));
                    } else if let Some(token) = undo {
                        if let Some(index) =
                            deletions.iter().position(|entry| entry.token == token)
                        {
                            let undone = deletions.remove(index);
                            for saved in &mut deletions {
                                if saved.deletion.needs_reconcile_from(&undone.deletion) {
                                    Arc::make_mut(&mut saved.deletion)
                                        .reconcile_undone_schedule(&undone.deletion);
                                }
                            }
                        }
                    } else if let Some(token) = undo_move {
                        if let Some(index) = moves.iter().position(|entry| entry.token == token) {
                            let entry = moves.remove(index);
                            for (del_token, before, after) in entry.deletion_snapshots {
                                if let Some(saved) =
                                    deletions.iter_mut().find(|d| d.token == del_token)
                                    && Arc::ptr_eq(&saved.deletion, &after)
                                {
                                    saved.deletion = before;
                                }
                            }
                        }
                    } else if let Some(edit) = later_edit {
                        for saved in &mut deletions {
                            if !saved.deletion.affected_by(&edit) {
                                continue;
                            }
                            let before = if moved.is_some() && matches!(edit, LaterEdit::Task(_)) {
                                Some(saved.deletion.clone())
                            } else {
                                None
                            };
                            Arc::make_mut(&mut saved.deletion).preserve_later(&edit);
                            if let Some(before) = before {
                                deletion_snapshots.push((
                                    saved.token,
                                    before,
                                    saved.deletion.clone(),
                                ));
                            }
                        }
                    }
                    if let Some((id, date)) = added {
                        let id = date.map_or(Some(id), |date| {
                            next.index
                                .on(date)
                                .iter()
                                .copied()
                                .find(|task| MoveUndo::in_series(&next.store.tasks[task], id))
                        });
                        saved_change = id.map(SavedChange::Added);
                    }
                    if let Some((id, replacement, title, due)) = moved {
                        move_sequence += 1;
                        moves.push(SavedMove {
                            token: move_sequence,
                            change: MoveUndo::between(&current.store, &next.store, id, replacement),
                            deletion_snapshots,
                        });
                        saved_change = Some(SavedChange::Moved {
                            token: move_sequence,
                            title: title.trim().to_owned(),
                            due,
                        });
                    }
                    current = next;
                    through = next_through;
                    clock = next_clock;
                    Ok(current.clone())
                });
                if replies
                    .send(Reply {
                        snapshot,
                        mutation,
                        toggle,
                        warning: warning.clone(),
                        preview: false,
                        can_undo: !deletions.is_empty(),
                        saved_change,
                    })
                    .is_err()
                {
                    break;
                }
                wake.request_repaint();
            }
        });
        Self { send, receive }
    }
}

#[cfg(test)]
mod tests;
