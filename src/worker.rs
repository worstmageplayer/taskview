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
mod tests {
    use super::*;
    fn draft(title: &str) -> Draft {
        Draft {
            title: title.into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        }
    }
    fn receive(worker: &Worker) -> Reply {
        worker
            .receive
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
    }

    #[test]
    fn optimistic_snapshot_precedes_the_write_and_failed_state_is_never_committed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let (finish, waits) = mpsc::channel();
        let worker = Worker::start_with_save(
            path.clone(),
            "2026-11-18".parse().unwrap(),
            Default::default(),
            true,
            move |file, store| match waits.recv_timeout(std::time::Duration::from_secs(5)) {
                Ok(true) => file.save(store),
                _ => Err("Write failed before replacement".into()),
            },
        );
        let empty = receive(&worker).snapshot.unwrap();
        worker
            .send
            .send(Command::Add(draft("Unsaved task")))
            .unwrap();
        let opening = receive(&worker);
        assert!(opening.preview && !path.exists());
        assert_eq!(opening.snapshot.unwrap().store.tasks.len(), 1);
        finish.send(false).unwrap();
        assert!(receive(&worker).snapshot.is_err());
        assert!(!path.exists());
        worker
            .send
            .send(Command::Add(draft("Retried task")))
            .unwrap();
        let preview = receive(&worker).snapshot.unwrap();
        assert_eq!(
            preview.store.tasks[&empty.store.next_id].title,
            "Retried task"
        );
        finish.send(true).unwrap();
        let committed = receive(&worker);
        assert!(
            matches!(committed.saved_change, Some(SavedChange::Added(id)) if id == empty.store.next_id)
        );
        assert!(!committed.preview && Arc::ptr_eq(&preview, &committed.snapshot.unwrap()));
    }

    #[test]
    fn undo_recurring_move_restores_the_schedule_and_preserves_other_saved_work() {
        let dir = tempfile::tempdir().unwrap();
        let today = "2026-11-18".parse().unwrap();
        let mut fail_undo = false;
        let worker = Worker::start_with_save(
            dir.path().join("tasks.json"),
            today,
            Default::default(),
            false,
            move |file, store| {
                if store.series.len() == 1
                    && !fail_undo
                    && store
                        .tasks
                        .values()
                        .any(|task| task.title == "Unrelated task")
                {
                    fail_undo = true;
                    return Err("Undo write failed before replacement".into());
                }
                file.save(store)
            },
        );
        receive(&worker).snapshot.unwrap();
        let rule = Rule {
            frequency: Frequency::Days,
            interval: 1,
            ending: Ending::Count(5),
        };
        let original = Draft {
            due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            rule: Some(rule.clone()),
            ..draft("Daily task")
        };
        worker.send.send(Command::Add(original.clone())).unwrap();
        let added = receive(&worker);
        let Some(SavedChange::Added(first)) = added.saved_change else {
            panic!("missing initial occurrence")
        };
        let added = added.snapshot.unwrap();
        assert_eq!(added.store.tasks[&first].due, Some(today));
        let ids: Vec<_> = added.store.tasks.keys().copied().collect();
        worker.send.send(Command::Toggle(ids[2])).unwrap();
        receive(&worker).snapshot.unwrap();

        let due = today + chrono::Duration::days(10);
        let moved_draft = Draft {
            due: Some(due),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            rule: Some(Rule {
                ending: Ending::Count(4),
                ..rule
            }),
            ..original
        };
        worker
            .send
            .send(Command::Edit(ids[1], moved_draft, true))
            .unwrap();
        let moved = receive(&worker);
        let Some(SavedChange::Moved {
            token,
            due: Some(saved_due),
            ..
        }) = moved.saved_change
        else {
            panic!("missing move notice");
        };
        assert_eq!(saved_due, due);
        let moved = moved.snapshot.unwrap();
        let replacement = moved.index.on(due)[0];
        assert!(!moved.store.tasks.contains_key(&ids[1]));
        assert!(moved.store.tasks[&ids[2]].done);
        worker.send.send(Command::Toggle(replacement)).unwrap();
        receive(&worker).snapshot.unwrap();
        worker
            .send
            .send(Command::Add(draft("Unrelated task")))
            .unwrap();
        let unrelated = receive(&worker);
        let Some(SavedChange::Added(unrelated_id)) = unrelated.saved_change else {
            panic!("missing added task")
        };
        unrelated.snapshot.unwrap();

        worker.send.send(Command::UndoMove(token)).unwrap();
        assert!(receive(&worker).snapshot.is_err());
        worker.send.send(Command::UndoMove(token)).unwrap();
        let restored = receive(&worker).snapshot.unwrap();
        assert_eq!(restored.store.series, added.store.series);
        assert_eq!(
            restored.store.tasks[&ids[1]].due,
            added.store.tasks[&ids[1]].due
        );
        assert!(restored.store.tasks[&ids[1]].done && restored.store.tasks[&ids[2]].done);
        assert_eq!(restored.store.tasks[&unrelated_id].title, "Unrelated task");
        assert!(!restored.store.tasks.contains_key(&replacement));
        restored.store.validate().unwrap();
    }

    #[test]
    fn undo_bulk_deletion_restores_occurrences_without_replacing_other_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let today = "2026-11-18".parse().unwrap();
        let (file, mut store) = TaskFile::open(&path).unwrap();
        let series = store
            .add(&Draft {
                due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                rule: Some(Rule {
                    frequency: Frequency::Days,
                    interval: 1,
                    ending: Ending::Count(5),
                }),
                ..draft("Daily task")
            })
            .unwrap();
        store.ensure(horizon(today)).unwrap();
        let ids: Vec<_> = store.tasks.keys().copied().collect();
        store.toggle(ids[2]).unwrap();
        let mut edited = Draft::from(&store.tasks[&ids[3]]);
        edited.title = "An exception".into();
        store.edit(ids[3], &edited, false, horizon(today)).unwrap();
        file.save(&store).unwrap();
        drop(file);

        let mut fail_restore_once = true;
        let worker = Worker::start_with_save(
            path.clone(),
            today,
            Default::default(),
            false,
            move |file, store| {
                if store.tasks.len() == 6 && std::mem::take(&mut fail_restore_once) {
                    return Err("Undo write failed before replacement".into());
                }
                file.save(store)
            },
        );
        receive(&worker).snapshot.unwrap();
        worker.send.send(Command::Remove(ids[1], true)).unwrap();
        let removed = receive(&worker);
        assert!(removed.can_undo);
        let removed = removed.snapshot.unwrap();
        assert!(
            !removed.store.tasks.contains_key(&ids[1])
                && !removed.store.tasks.contains_key(&ids[4])
        );
        assert!(
            removed.store.tasks.contains_key(&ids[2]) && removed.store.tasks.contains_key(&ids[3])
        );
        worker
            .send
            .send(Command::Add(draft("Added after deletion")))
            .unwrap();
        assert!(receive(&worker).can_undo);
        worker.send.send(Command::UndoRemove).unwrap();
        let failed = receive(&worker);
        assert!(failed.can_undo && failed.snapshot.is_err());
        worker.send.send(Command::UndoRemove).unwrap();
        let done = receive(&worker);
        assert!(!done.can_undo);
        let restored = done.snapshot.unwrap();
        for id in ids {
            assert_eq!(restored.store.tasks[&id], store.tasks[&id]);
        }
        assert_eq!(restored.store.series[&series], store.series[&series]);
        assert_eq!(
            restored.store.tasks[&store.next_id].title,
            "Added after deletion"
        );
        let disk: Store = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(restored.store, disk);
    }

    #[test]
    fn committed_warning_publishes_snapshot_survives_noop_and_clears_after_durable_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let mut warned = false;
        let worker = Worker::start_with_save(
            path.clone(),
            "2026-11-18".parse().unwrap(),
            Default::default(),
            false,
            move |file, store| {
                let mut outcome = file.save(store)?;
                if !warned {
                    outcome.warning = Some("Committed directory-sync warning".into());
                    warned = true;
                }
                Ok(outcome)
            },
        );
        receive(&worker).snapshot.unwrap();
        worker.send.send(Command::Add(draft("First"))).unwrap();
        let reply = receive(&worker);
        assert!(reply.warning.is_some());
        let first = reply.snapshot.unwrap();
        assert_eq!(first.store.tasks.len(), 1);
        let disk: Store = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(disk, first.store);
        let today: Date = "2026-11-18".parse().unwrap();
        worker
            .send
            .send(Command::Ensure(horizon(today), today))
            .unwrap();
        let noop = receive(&worker);
        assert!(noop.warning.is_some());
        assert!(Arc::ptr_eq(&first, &noop.snapshot.unwrap()));
        worker.send.send(Command::Add(draft("Second"))).unwrap();
        let next = receive(&worker);
        assert!(next.warning.is_none());
        let snapshot = next.snapshot.unwrap();
        assert_eq!(snapshot.store.tasks.len(), 2);
        assert!(
            snapshot
                .store
                .tasks
                .values()
                .any(|task| task.title == "First")
        );
        let disk: Store = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(disk, snapshot.store);
    }

    #[test]
    fn startup_generation_publishes_committed_warning() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let today: Date = "2026-11-18".parse().unwrap();
        let (file, mut store) = TaskFile::open(&path).unwrap();
        store
            .add(&Draft {
                due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                rule: Some(Rule {
                    frequency: Frequency::Days,
                    interval: 1,
                    ending: Ending::Count(2),
                }),
                ..draft("Recurring")
            })
            .unwrap();
        file.save(&store).unwrap();
        drop(file);
        let worker = Worker::start_with_save(
            path.clone(),
            today,
            Default::default(),
            false,
            |file, store| {
                file.save(store)?;
                Ok(SaveOutcome {
                    warning: Some("Startup directory-sync warning".into()),
                })
            },
        );
        let reply = receive(&worker);
        assert!(reply.warning.is_some());
        let snapshot = reply.snapshot.unwrap();
        assert_eq!(snapshot.store.tasks.len(), 2);
        let disk: Store = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(disk, snapshot.store);
    }

    #[test]
    fn worker_handles_transaction_lifecycle_undo_and_conversion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let today: Date = "2026-12-01".parse().unwrap();
        let worker = Worker::start(path, today, Default::default());
        let initial = receive(&worker).snapshot.unwrap();
        assert!(initial.store.transactions.is_empty());

        worker
            .send
            .send(Command::AddTransaction(TransactionDraft {
                title: "Groceries".into(),
                notes: String::new(),
                date: today,
                rule: None,
                finance: FinanceEntry {
                    kind: FlowKind::Expense,
                    cents: 6_450,
                    category: Some("Groceries".into()),
                },
            }))
            .unwrap();
        let after_add = receive(&worker).snapshot.unwrap();
        assert_eq!(after_add.store.transactions.len(), 1);
        assert!(after_add.store.tasks.is_empty());
        let tx_id = *after_add.store.transactions.keys().next().unwrap();

        worker
            .send
            .send(Command::RemoveTransaction(tx_id, false))
            .unwrap();
        let after_remove = receive(&worker);
        assert!(after_remove.can_undo);
        assert!(after_remove.snapshot.unwrap().store.transactions.is_empty());

        worker.send.send(Command::UndoRemove).unwrap();
        let after_undo = receive(&worker).snapshot.unwrap();
        assert!(after_undo.store.transactions.contains_key(&tx_id));

        worker
            .send
            .send(Command::ConvertTransactionToTask(
                tx_id,
                Draft {
                    title: "Pay Groceries".into(),
                    notes: String::new(),
                    due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                    priority: 5,
                    rule: None,
                    finance: Some(FinanceEntry {
                        kind: FlowKind::Expense,
                        cents: 6_450,
                        category: Some("Groceries".into()),
                    }),
                },
                false,
            ))
            .unwrap();
        let after_convert = receive(&worker).snapshot.unwrap();
        assert!(after_convert.store.transactions.is_empty());
        assert_eq!(after_convert.store.tasks.len(), 1);
        assert_eq!(after_convert.index.unfinished, 1);
    }

    #[test]
    fn yearly_recurrence_clamps_leap_days_and_multi_day_events_index_and_persist() {
        let leap: Date = "2024-02-29".parse().unwrap();
        let rule = Rule {
            frequency: Frequency::Years,
            interval: 1,
            ending: Ending::Count(5),
        };
        let dates: Vec<Date> = (0..6).filter_map(|i| rule.at(leap, i)).collect();
        assert_eq!(
            dates,
            vec![
                "2024-02-29".parse::<Date>().unwrap(),
                "2025-02-28".parse::<Date>().unwrap(),
                "2026-02-28".parse::<Date>().unwrap(),
                "2027-02-28".parse::<Date>().unwrap(),
                "2028-02-29".parse::<Date>().unwrap(),
            ]
        );

        let today: Date = "2026-12-03".parse().unwrap();
        let mut store = Store::default();
        let cny_start: Date = "2027-02-06".parse().unwrap();
        let cny_end: Date = "2027-02-10".parse().unwrap();
        let cny_id = store
            .add_event(&EventDraft {
                title: "Chinese New Year".into(),
                notes: "Family celebrations".into(),
                start: cny_start,
                end: Some(cny_end),
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                color: EventColor::Coral,
                rule: None,
            })
            .unwrap();
        let xmas_start: Date = "2026-12-25".parse().unwrap();
        let xmas_series = store
            .add_event(&EventDraft {
                title: "Christmas".into(),
                notes: String::new(),
                start: xmas_start,
                end: None,
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                color: EventColor::Sage,
                rule: Some(Rule {
                    frequency: Frequency::Years,
                    interval: 1,
                    ending: Ending::Never,
                }),
            })
            .unwrap();
        store.ensure("2028-12-31".parse().unwrap()).unwrap();
        assert_eq!(store.events.len(), 4);
        assert!(store.event_series.contains_key(&xmas_series));
        assert_eq!(store.events[&cny_id].color, EventColor::Coral);
        assert!(
            store
                .events
                .values()
                .filter(|e| e.title == "Christmas")
                .all(|e| e.color == EventColor::Sage)
        );

        let invalid_order = EventDraft {
            title: "Bad".into(),
            notes: String::new(),
            start: cny_end,
            end: Some(cny_start),
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            color: EventColor::default(),
            rule: None,
        };
        assert!(invalid_order.validate().is_err());

        let index = Index::new(&store, today);
        assert_eq!(index.unfinished, 0);
        assert!(index.overdue.is_empty());
        assert!(index.counts.is_empty());
        assert_eq!(index.events_on(cny_start), &[cny_id]);
        assert_eq!(index.events_on("2027-02-08".parse().unwrap()), &[cny_id]);
        assert_eq!(index.events_on(cny_end), &[cny_id]);
        assert_eq!(index.event_colors_on(&store, cny_start), vec![EventColor::Coral]);
        assert_eq!(
            store.events[&cny_id].day_index("2027-02-08".parse().unwrap()),
            Some((3, 5))
        );
        let later = index.later_events(&store, today);
        assert_eq!(later.len(), 2);
        assert_eq!(store.events[&later[0]].title, "Christmas");
        assert_eq!(store.events[&later[0]].start, xmas_start);
        assert_eq!(later[1], cny_id);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let (file, _) = TaskFile::open(&path).unwrap();
        file.save(&store).unwrap();
        drop(file);
        let (_, loaded) = TaskFile::open(&path).unwrap();
        assert_eq!(loaded, store);
    }

    #[test]
    fn worker_handles_event_lifecycle_undo_and_conversion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let today: Date = "2026-12-03".parse().unwrap();
        let worker = Worker::start(path, today, Default::default());
        let initial = receive(&worker).snapshot.unwrap();
        assert!(initial.store.events.is_empty());

        worker
            .send
            .send(Command::AddEvent(EventDraft {
                title: "Christmas".into(),
                notes: String::new(),
                start: "2026-12-25".parse().unwrap(),
                end: Some("2026-12-26".parse().unwrap()),
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                color: EventColor::Amber,
                rule: Some(Rule {
                    frequency: Frequency::Years,
                    interval: 1,
                    ending: Ending::Count(3),
                }),
            }))
            .unwrap();
        let after_add = receive(&worker).snapshot.unwrap();
        assert_eq!(after_add.store.events.len(), 2);
        assert!(after_add.store.tasks.is_empty());
        assert_eq!(after_add.index.unfinished, 0);
        let first_id = *after_add.store.events.keys().next().unwrap();
        assert_eq!(after_add.store.events[&first_id].span_days(), 2);
        assert_eq!(after_add.store.events[&first_id].color, EventColor::Amber);

        worker
            .send
            .send(Command::RemoveEvent(first_id, true))
            .unwrap();
        let after_remove = receive(&worker);
        assert!(after_remove.can_undo);
        assert!(after_remove.snapshot.unwrap().store.events.is_empty());

        worker.send.send(Command::UndoRemove).unwrap();
        let after_undo = receive(&worker).snapshot.unwrap();
        assert_eq!(after_undo.store.events.len(), 2);

        worker
            .send
            .send(Command::ConvertEventToTask(
                first_id,
                Draft {
                    title: "Buy Christmas Gifts".into(),
                    notes: String::new(),
                    due: Some("2026-12-25".parse().unwrap()),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                    priority: 2,
                    rule: None,
                    finance: None,
                },
                false,
            ))
            .unwrap();
        let after_convert = receive(&worker).snapshot.unwrap();
        assert_eq!(after_convert.store.events.len(), 1);
        assert_eq!(after_convert.store.tasks.len(), 1);
        assert_eq!(after_convert.index.unfinished, 1);
        let task_id = *after_convert.store.tasks.keys().next().unwrap();

        worker
            .send
            .send(Command::ConvertTaskToEvent(
                task_id,
                EventDraft {
                    title: "Boxing Day".into(),
                    notes: String::new(),
                    start: "2026-12-26".parse().unwrap(),
                    end: None,
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
                    color: EventColor::Sky,
                    rule: None,
                },
                false,
            ))
            .unwrap();
        let back_to_event = receive(&worker).snapshot.unwrap();
        assert!(back_to_event.store.tasks.is_empty());
        assert_eq!(back_to_event.store.events.len(), 2);
        assert_eq!(back_to_event.index.unfinished, 0);
    }
}
