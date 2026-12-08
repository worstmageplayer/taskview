mod common;

use common::{check_index, command, date, draft_with_date as draft, event_draft, receive};
use std::sync::Arc;
use taskview::{
    model::*,
    persistence::TaskFile,
    worker::{Command, SavedChange, Worker},
};

fn today() -> Date {
    date("2026-11-18")
}

#[test]
fn worker_toggles_match_fresh_indexes_and_preserve_old_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let (file, mut store) = TaskFile::open(&path).unwrap();
    for due in [
        None,
        Some(today()),
        Some(today() - chrono::Duration::days(1)),
        Some(today() + chrono::Duration::days(1)),
    ] {
        for title in ["alpha", "ALPHA", "Éclair", "éclair", "Beta"] {
            for priority in [1, 5, 9] {
                store
                    .add(&Draft {
                        priority,
                        ..draft(title, due)
                    })
                    .unwrap();
            }
        }
    }
    file.save(&store).unwrap();
    drop(file);
    let worker = Worker::start(path.clone(), today(), Default::default());
    let original = receive(&worker).snapshot.unwrap();
    for id in store.tasks.keys().rev() {
        let snapshot = command(&worker, Command::Toggle(*id));
        assert!(snapshot.store.tasks[id].done);
        check_index(&snapshot, today());
    }
    for id in store.tasks.keys() {
        let snapshot = command(&worker, Command::Toggle(*id));
        assert!(!snapshot.store.tasks[id].done);
        check_index(&snapshot, today());
    }
    assert_eq!(original.store, store);
    let saved: Store = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(saved, store);
}

#[test]
fn worker_ensure_handles_horizons_rollover_and_sparse_completion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let (file, mut store) = TaskFile::open(&path).unwrap();
    store
        .add(&Draft {
            rule: Some(Rule {
                frequency: Frequency::Months,
                interval: 60,
                ending: Ending::Count(4),
            }),
            ..draft("Sparse", Some(today()))
        })
        .unwrap();
    store.add(&draft("One-off", Some(today()))).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let worker = Worker::start(path.clone(), today(), Default::default());
    let original = receive(&worker).snapshot.unwrap();
    let id = original
        .store
        .tasks
        .values()
        .find(|t| t.occurrence.is_some())
        .unwrap()
        .id;
    let completed = command(&worker, Command::Toggle(id));
    assert_eq!(completed.store.tasks.len(), original.store.tasks.len() + 1);
    check_index(&completed, today());
    let tomorrow = today() + chrono::Duration::days(1);
    let advanced = command(&worker, Command::Ensure(horizon(today()), tomorrow));
    check_index(&advanced, tomorrow);
    assert_eq!(advanced.index.overdue.len(), 1);
    let end = date("2045-12-31");
    let extended = command(&worker, Command::Ensure(end, tomorrow));
    assert_eq!(extended.store.tasks.len(), 5);
    check_index(&extended, tomorrow);
    let saved = std::fs::read(&path).unwrap();
    let unchanged = command(&worker, Command::Ensure(end, tomorrow));
    assert_eq!(unchanged.store, extended.store);
    assert!(Arc::ptr_eq(&unchanged, &extended));
    assert_eq!(std::fs::read(path).unwrap(), saved);
}

#[test]
fn ensure_persists_excluded_slot_progress_and_retries_failed_expansion() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active");
    let moved = dir.path().join("moved");
    let path = active.join("tasks.json");
    let (file, mut store) = TaskFile::open(&path).unwrap();
    let series = store
        .add(&Draft {
            rule: Some(Rule {
                frequency: Frequency::Months,
                interval: 1,
                ending: Ending::Never,
            }),
            ..draft("Monthly", Some(today()))
        })
        .unwrap();
    store.ensure(horizon(today())).unwrap();
    let schedule = store.series.get_mut(&series).unwrap();
    let excluded = schedule.next_index;
    schedule.excluded.insert(excluded);
    let excluded_date = schedule.rule.at(schedule.start, excluded).unwrap();
    let next_date = schedule.rule.at(schedule.start, excluded + 1).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let worker = Worker::start(path.clone(), today(), Default::default());
    let original = receive(&worker).snapshot.unwrap();
    let skipped = command(&worker, Command::Ensure(excluded_date, today()));
    assert_eq!(skipped.store.tasks.len(), original.store.tasks.len());
    assert_eq!(skipped.store.series[&series].next_index, excluded + 1);
    let saved: Store = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved, skipped.store);

    std::fs::rename(&active, &moved).unwrap();
    worker
        .send
        .send(Command::Ensure(next_date, today()))
        .unwrap();
    assert!(receive(&worker).snapshot.is_err());
    std::fs::rename(&moved, &active).unwrap();
    let retry = command(&worker, Command::Ensure(next_date, today()));
    assert_eq!(retry.store.tasks.len(), skipped.store.tasks.len() + 1);
    assert_eq!(retry.store.series[&series].next_index, excluded + 2);
    check_index(&retry, today());
    let saved: Store = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(saved, retry.store);
}

#[test]
fn failed_worker_save_keeps_snapshot_and_allows_retry() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active");
    let moved = dir.path().join("moved");
    let path = active.join("tasks.json");
    let (file, mut store) = TaskFile::open(&path).unwrap();
    let id = store.add(&draft("Keep me", Some(today()))).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let worker = Worker::start(path.clone(), today(), Default::default());
    let original = receive(&worker).snapshot.unwrap();
    let bytes = std::fs::read(&path).unwrap();

    std::fs::rename(&active, &moved).unwrap();
    worker.send.send(Command::Toggle(id)).unwrap();
    assert!(receive(&worker).snapshot.is_err());
    std::fs::rename(&moved, &active).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(original.store, store);
    let retry = command(&worker, Command::Toggle(id));
    assert!(retry.store.tasks[&id].done);
    check_index(&retry, today());
    let saved: Store = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(saved, retry.store);
}

#[test]
fn adding_a_distant_task_only_generates_its_own_series() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(dir.path().join("tasks.json"), today(), Default::default());
    receive(&worker).snapshot.unwrap();
    let daily = Rule {
        frequency: Frequency::Days,
        interval: 1,
        ending: Ending::Never,
    };
    let base = command(
        &worker,
        Command::Add(Draft {
            rule: Some(daily.clone()),
            ..draft("Daily", Some(today()))
        }),
    );
    let distant = draft("Distant", Some(date("2050-01-01")));
    let one_off = command(&worker, Command::Add(distant.clone()));
    assert_eq!(one_off.store.tasks.len(), base.store.tasks.len() + 1);
    assert_eq!(one_off.store.series, base.store.series);
    let recurring = command(
        &worker,
        Command::Add(Draft {
            rule: Some(daily),
            ..distant
        }),
    );
    assert_eq!(recurring.store.tasks.len(), one_off.store.tasks.len() + 1);
    assert_eq!(recurring.index.on(date("2050-01-01")).len(), 2);
}

#[test]
fn replacement_preserves_completion_on_first_matching_weekday_beyond_horizon() {
    for recurring in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let worker = Worker::start(path.clone(), today(), Default::default());
        receive(&worker).snapshot.unwrap();
        let original = command(
            &worker,
            Command::Add(Draft {
                rule: recurring.then_some(Rule {
                    frequency: Frequency::Days,
                    interval: 1,
                    ending: Ending::Count(3),
                }),
                ..draft("Completed", Some(today()))
            }),
        );
        let id = original.index.on(today())[0];
        command(&worker, Command::Toggle(id));
        let edited = command(
            &worker,
            Command::Edit(
                id,
                Draft {
                    rule: Some(Rule {
                        frequency: Frequency::Weeks {
                            weekdays: [4].into(),
                        },
                        interval: 1,
                        ending: Ending::Count(3),
                    }),
                    ..draft("Completed", Some(date("2030-01-04")))
                },
                recurring,
            ),
        );
        let first = edited.index.on(date("2030-01-04"))[0];
        let next = edited.index.on(date("2030-01-11"))[0];
        assert!(edited.store.tasks[&first].done);
        assert!(!edited.store.tasks[&next].done);
        assert_eq!(
            serde_json::from_slice::<Store>(&std::fs::read(path).unwrap()).unwrap(),
            edited.store
        );
    }
}

#[test]
fn worker_handles_transaction_lifecycle_undo_and_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = date("2026-12-01");
    let worker = Worker::start(path, today, Default::default());
    let initial = receive(&worker).snapshot.unwrap();
    assert!(initial.store.transactions.is_empty());

    let after_add = command(
        &worker,
        Command::AddTransaction(TransactionDraft {
            title: "Groceries".into(),
            notes: String::new(),
            date: today,
            rule: None,
            finance: FinanceEntry {
                kind: FlowKind::Expense,
                cents: 6_450,
                category: Some("Groceries".into()),
            },
        }),
    );
    assert_eq!(after_add.store.transactions.len(), 1);
    assert!(after_add.store.tasks.is_empty());
    let tx_id = *after_add.store.transactions.keys().next().unwrap();

    worker
        .send
        .send(Command::RemoveTransaction(tx_id, false))
        .unwrap();
    let after_remove = receive(&worker);
    assert!(after_remove.can_undo);
    let Some(SavedChange::Removed(tx_token)) = after_remove.saved_change else {
        panic!("expected removal token");
    };
    assert!(after_remove.snapshot.unwrap().store.transactions.is_empty());

    let after_undo = command(&worker, Command::UndoRemove(tx_token));
    assert!(after_undo.store.transactions.contains_key(&tx_id));

    let after_convert = command(
        &worker,
        Command::ConvertTransactionToTask(
            tx_id,
            Draft {
                finance: Some(FinanceEntry {
                    kind: FlowKind::Expense,
                    cents: 6_450,
                    category: Some("Groceries".into()),
                }),
                ..draft("Pay Groceries", Some(today))
            },
            false,
        ),
    );
    assert!(after_convert.store.transactions.is_empty());
    assert_eq!(after_convert.store.tasks.len(), 1);
    assert_eq!(after_convert.index.unfinished, 1);
}

#[test]
fn worker_handles_event_lifecycle_undo_and_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = date("2026-12-03");
    let worker = Worker::start(path, today, Default::default());
    let initial = receive(&worker).snapshot.unwrap();
    assert!(initial.store.events.is_empty());

    let after_add = command(
        &worker,
        Command::AddEvent(EventDraft {
            end: Some(date("2026-12-26")),
            color: EventColor::Amber,
            rule: Some(Rule {
                frequency: Frequency::Years,
                interval: 1,
                ending: Ending::Count(3),
            }),
            ..event_draft("Christmas", date("2026-12-25"))
        }),
    );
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
    let Some(SavedChange::Removed(event_token)) = after_remove.saved_change else {
        panic!("expected removal token");
    };
    assert!(after_remove.snapshot.unwrap().store.events.is_empty());

    let after_undo = command(&worker, Command::UndoRemove(event_token));
    assert_eq!(after_undo.store.events.len(), 2);

    let after_convert = command(
        &worker,
        Command::ConvertEventToTask(
            first_id,
            Draft {
                priority: 2,
                ..draft("Buy Christmas Gifts", Some(date("2026-12-25")))
            },
            false,
        ),
    );
    assert_eq!(after_convert.store.events.len(), 1);
    assert_eq!(after_convert.store.tasks.len(), 1);
    assert_eq!(after_convert.index.unfinished, 1);
    let task_id = *after_convert.store.tasks.keys().next().unwrap();

    let back_to_event = command(
        &worker,
        Command::ConvertTaskToEvent(
            task_id,
            EventDraft {
                color: EventColor::Sky,
                ..event_draft("Boxing Day", date("2026-12-26"))
            },
            false,
        ),
    );
    assert!(back_to_event.store.tasks.is_empty());
    assert_eq!(back_to_event.store.events.len(), 2);
    assert_eq!(back_to_event.index.unfinished, 0);
}

#[test]
fn worker_handles_reminder_lifecycle_and_undo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reminders.json");
    let today = date("2026-12-05");
    let worker = Worker::start(path, today, eframe::egui::Context::default());
    let _ = receive(&worker);

    let after_add = command(
        &worker,
        Command::AddReminder(ReminderDraft {
            time: Some(Time::from_hms_opt(15, 0, 0).unwrap()),
            ..common::reminder_draft("Dentist Check-in", today)
        }),
    );
    assert_eq!(after_add.store.reminders.len(), 1);
    assert_eq!(after_add.index.unfinished, 0);
    let id = *after_add.store.reminders.keys().next().unwrap();

    let after_edit = command(
        &worker,
        Command::EditReminder(
            id,
            ReminderDraft {
                time: Some(Time::from_hms_opt(16, 30, 0).unwrap()),
                notes: "Bring ID".into(),
                ..common::reminder_draft("Dentist Appointment", today)
            },
            false,
        ),
    );
    assert_eq!(after_edit.store.reminders[&id].title, "Dentist Appointment");
    assert_eq!(
        after_edit.store.reminders[&id].time,
        Some(Time::from_hms_opt(16, 30, 0).unwrap())
    );

    worker
        .send
        .send(Command::RemoveReminder(id, false))
        .unwrap();
    let after_remove = receive(&worker);
    let Some(SavedChange::Removed(reminder_token)) = after_remove.saved_change else {
        panic!("expected removal token");
    };
    assert!(after_remove.snapshot.unwrap().store.reminders.is_empty());

    let after_undo = command(&worker, Command::UndoRemove(reminder_token));
    assert_eq!(after_undo.store.reminders.len(), 1);
    assert_eq!(after_undo.store.reminders[&id].title, "Dentist Appointment");
}
