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
    UndoRemove,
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
    Moved {
        token: u64,
        title: String,
        due: Option<Date>,
    },
}

#[derive(Clone)]
struct Deletion {
    tasks: Vec<Task>,
    schedule: Option<(Id, Option<u32>)>,
    events: Vec<Event>,
    event_schedule: Option<(Id, Option<u32>)>,
    reminders: Vec<Reminder>,
    reminder_schedule: Option<(Id, Option<u32>)>,
    transactions: Vec<Transaction>,
    transaction_schedule: Option<(Id, Option<u32>)>,
}

struct SavedMove {
    token: u64,
    change: MoveUndo,
    deletion_before: Option<Arc<Deletion>>,
    deletion_after: Option<Arc<Deletion>>,
}

enum MoveUndo {
    Date {
        before: Task,
        after: Task,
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
                before: original.clone(),
                after: after.tasks[&id].clone(),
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

    fn restore(&self, store: &mut Store, through: Date, deletion: Option<&Deletion>) -> Result<()> {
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
                if deletion.is_some_and(|entry| {
                    entry
                        .tasks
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

impl Deletion {
    fn between(before: &Store, after: &Store, id: Id, future: bool) -> Self {
        let schedule = if future {
            before.tasks[&id].occurrence.as_ref().map(|occurrence| {
                let series = &before.series[&occurrence.series];
                (series.id, series.stopped_before)
            })
        } else {
            None
        };
        let tasks = if schedule.is_some() {
            before
                .tasks
                .iter()
                .filter(|(id, _)| !after.tasks.contains_key(id))
                .map(|(_, task)| task.clone())
                .collect()
        } else {
            vec![before.tasks[&id].clone()]
        };
        Self {
            tasks,
            schedule,
            events: Vec::new(),
            event_schedule: None,
            reminders: Vec::new(),
            reminder_schedule: None,
            transactions: Vec::new(),
            transaction_schedule: None,
        }
    }

    fn between_event(before: &Store, after: &Store, id: Id, future: bool) -> Self {
        let event_schedule = if future {
            before.events[&id].occurrence.as_ref().map(|o| {
                let series = &before.event_series[&o.series];
                (series.id, series.stopped_before)
            })
        } else {
            None
        };
        let events = if event_schedule.is_some() {
            before
                .events
                .iter()
                .filter(|(eid, _)| !after.events.contains_key(eid))
                .map(|(_, ev)| ev.clone())
                .collect()
        } else {
            vec![before.events[&id].clone()]
        };
        Self {
            tasks: Vec::new(),
            schedule: None,
            events,
            event_schedule,
            reminders: Vec::new(),
            reminder_schedule: None,
            transactions: Vec::new(),
            transaction_schedule: None,
        }
    }

    fn between_reminder(before: &Store, after: &Store, id: Id, future: bool) -> Self {
        let reminder_schedule = if future {
            before.reminders[&id].occurrence.as_ref().map(|o| {
                let series = &before.reminder_series[&o.series];
                (series.id, series.stopped_before)
            })
        } else {
            None
        };
        let reminders = if reminder_schedule.is_some() {
            before
                .reminders
                .iter()
                .filter(|(rid, _)| !after.reminders.contains_key(rid))
                .map(|(_, rem)| rem.clone())
                .collect()
        } else {
            vec![before.reminders[&id].clone()]
        };
        Self {
            tasks: Vec::new(),
            schedule: None,
            events: Vec::new(),
            event_schedule: None,
            reminders,
            reminder_schedule,
            transactions: Vec::new(),
            transaction_schedule: None,
        }
    }

    fn between_transaction(before: &Store, after: &Store, id: Id, future: bool) -> Self {
        let transaction_schedule = if future {
            before.transactions[&id].occurrence.as_ref().map(|o| {
                let series = &before.transaction_series[&o.series];
                (series.id, series.stopped_before)
            })
        } else {
            None
        };
        let transactions = if transaction_schedule.is_some() {
            before
                .transactions
                .iter()
                .filter(|(tid, _)| !after.transactions.contains_key(tid))
                .map(|(_, tx)| tx.clone())
                .collect()
        } else {
            vec![before.transactions[&id].clone()]
        };
        Self {
            tasks: Vec::new(),
            schedule: None,
            events: Vec::new(),
            event_schedule: None,
            reminders: Vec::new(),
            reminder_schedule: None,
            transactions,
            transaction_schedule,
        }
    }

    fn restore(&self, store: &mut Store) {
        if let Some((id, stopped_before)) = self.schedule
            && let Some(series) = store.series.get_mut(&id)
        {
            series.stopped_before = stopped_before;
        }
        store
            .tasks
            .extend(self.tasks.iter().map(|task| (task.id, task.clone())));
        if let Some((id, stopped_before)) = self.event_schedule
            && let Some(series) = store.event_series.get_mut(&id)
        {
            series.stopped_before = stopped_before;
        }
        store
            .events
            .extend(self.events.iter().map(|ev| (ev.id, ev.clone())));
        if let Some((id, stopped_before)) = self.reminder_schedule
            && let Some(series) = store.reminder_series.get_mut(&id)
        {
            series.stopped_before = stopped_before;
        }
        store
            .reminders
            .extend(self.reminders.iter().map(|rem| (rem.id, rem.clone())));
        if let Some((id, stopped_before)) = self.transaction_schedule
            && let Some(series) = store.transaction_series.get_mut(&id)
        {
            series.stopped_before = stopped_before;
        }
        store
            .transactions
            .extend(self.transactions.iter().map(|tx| (tx.id, tx.clone())));
    }

    fn preserve_later_edit(&mut self, occurrence: &Occurrence) {
        if let Some((id, stop)) = &mut self.schedule
            && *id == occurrence.series
        {
            *stop = Some(stop.unwrap_or(u32::MAX).min(occurrence.index));
        }
        self.tasks.retain(|task| {
            task.done
                || task.occurrence.as_ref().is_none_or(|deleted| {
                    deleted.modified
                        || deleted.series != occurrence.series
                        || deleted.index < occurrence.index
                })
        });
    }

    fn preserve_later_event_edit(&mut self, occurrence: &Occurrence) {
        if let Some((id, stop)) = &mut self.event_schedule
            && *id == occurrence.series
        {
            *stop = Some(stop.unwrap_or(u32::MAX).min(occurrence.index));
        }
        self.events.retain(|ev| {
            ev.occurrence.as_ref().is_none_or(|deleted| {
                deleted.modified
                    || deleted.series != occurrence.series
                    || deleted.index < occurrence.index
            })
        });
    }

    fn preserve_later_reminder_edit(&mut self, occurrence: &Occurrence) {
        if let Some((id, stop)) = &mut self.reminder_schedule
            && *id == occurrence.series
        {
            *stop = Some(stop.unwrap_or(u32::MAX).min(occurrence.index));
        }
        self.reminders.retain(|rem| {
            rem.occurrence.as_ref().is_none_or(|deleted| {
                deleted.modified
                    || deleted.series != occurrence.series
                    || deleted.index < occurrence.index
            })
        });
    }

    fn preserve_later_transaction_edit(&mut self, occurrence: &Occurrence) {
        if let Some((id, stop)) = &mut self.transaction_schedule
            && *id == occurrence.series
        {
            *stop = Some(stop.unwrap_or(u32::MAX).min(occurrence.index));
        }
        self.transactions.retain(|tx| {
            tx.occurrence.as_ref().is_none_or(|deleted| {
                deleted.modified
                    || deleted.series != occurrence.series
                    || deleted.index < occurrence.index
            })
        });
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
            let mut deletion: Option<Arc<Deletion>> = None;
            let mut move_sequence = 0;
            let mut last_move: Option<SavedMove> = None;
            while let Ok(command) = commands.recv() {
                if let Command::ForgetMove(token) = command {
                    if last_move.as_ref().is_some_and(|entry| entry.token == token) {
                        last_move = None;
                    }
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
                            can_undo: deletion.is_some(),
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
                let mut later_event_edit = None;
                let mut later_reminder_edit = None;
                let mut later_tx_edit = None;
                let mut added = None;
                let mut moved = None;
                let mut saved_change = None;
                let undo = matches!(&command, Command::UndoRemove);
                let undo_move = matches!(&command, Command::UndoMove(_));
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
                                .and_then(|task| task.occurrence.clone());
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
                            later_event_edit = current
                                .store
                                .events
                                .get(&id)
                                .and_then(|ev| ev.occurrence.clone());
                        }
                        candidate
                            .edit_event_with_replacement(id, &d, future, through)
                            .map(|_| ())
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
                            later_reminder_edit = current
                                .store
                                .reminders
                                .get(&id)
                                .and_then(|rem| rem.occurrence.clone());
                        }
                        candidate
                            .edit_reminder_with_replacement(id, &d, future, through)
                            .map(|_| ())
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
                                .and_then(|task| task.occurrence.clone());
                        }
                        candidate
                            .convert_task_to_event(id, &d, future, through)
                            .map(|_| ())
                    }
                    Command::ConvertEventToTask(id, d, future) => {
                        if future {
                            later_event_edit = current
                                .store
                                .events
                                .get(&id)
                                .and_then(|ev| ev.occurrence.clone());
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
                            later_tx_edit = current
                                .store
                                .transactions
                                .get(&id)
                                .and_then(|tx| tx.occurrence.clone());
                        }
                        candidate
                            .edit_transaction_with_replacement(id, &d, future, through)
                            .map(|_| ())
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
                                .and_then(|task| task.occurrence.clone());
                        }
                        candidate
                            .convert_task_to_transaction(id, &d, future, through)
                            .map(|_| ())
                    }
                    Command::ConvertTransactionToTask(id, d, future) => {
                        if future {
                            later_tx_edit = current
                                .store
                                .transactions
                                .get(&id)
                                .and_then(|tx| tx.occurrence.clone());
                        }
                        candidate
                            .convert_transaction_to_task(id, &d, future, through)
                            .map(|_| ())
                    }
                    Command::UndoRemove => deletion
                        .as_ref()
                        .ok_or_else(|| "There is no deletion to undo.".to_owned())
                        .map(|deleted| deleted.restore(&mut candidate)),
                    Command::UndoMove(token) => last_move
                        .as_ref()
                        .filter(|entry| entry.token == token)
                        .ok_or_else(|| "There is no move to undo.".to_owned())
                        .and_then(|entry| {
                            entry
                                .change
                                .restore(&mut candidate, through, deletion.as_deref())
                        }),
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
                            can_undo: removed.is_some() || !undo && deletion.is_some(),
                            saved_change: None,
                        });
                        wake.request_repaint();
                    }
                    if changed {
                        warning = save(&file, &next.store)?.warning;
                    }
                    let mut deletion_before_edit = None;
                    if let Some(removed) = removed {
                        deletion = Some(Arc::new(removed));
                    } else if undo {
                        deletion = None;
                    } else if undo_move {
                        if let Some(entry) = last_move.take()
                            && let Some(after) = entry.deletion_after
                            && deletion
                                .as_ref()
                                .is_some_and(|entry| Arc::ptr_eq(entry, &after))
                        {
                            deletion = entry.deletion_before;
                        }
                    } else if let (Some(deleted), Some(occurrence)) = (&mut deletion, later_edit) {
                        if moved.is_some() {
                            deletion_before_edit = Some(deleted.clone());
                        }
                        Arc::make_mut(deleted).preserve_later_edit(&occurrence);
                    } else if let (Some(deleted), Some(occurrence)) =
                        (&mut deletion, later_event_edit)
                    {
                        Arc::make_mut(deleted).preserve_later_event_edit(&occurrence);
                    } else if let (Some(deleted), Some(occurrence)) =
                        (&mut deletion, later_reminder_edit)
                    {
                        Arc::make_mut(deleted).preserve_later_reminder_edit(&occurrence);
                    } else if let (Some(deleted), Some(occurrence)) = (&mut deletion, later_tx_edit)
                    {
                        Arc::make_mut(deleted).preserve_later_transaction_edit(&occurrence);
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
                        last_move = Some(SavedMove {
                            token: move_sequence,
                            change: MoveUndo::between(&current.store, &next.store, id, replacement),
                            deletion_after: deletion_before_edit
                                .as_ref()
                                .and_then(|_| deletion.clone()),
                            deletion_before: deletion_before_edit,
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
                        can_undo: deletion.is_some(),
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
