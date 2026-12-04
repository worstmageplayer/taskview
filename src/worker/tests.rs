use super::*;
use crate::test_support::{date, draft, receive};

#[test]
fn optimistic_snapshot_precedes_the_write_and_failed_state_is_never_committed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let (finish, waits) = mpsc::channel();
    let worker = Worker::start_with_save(
        path.clone(),
        date("2026-11-18"),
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
        .send(Command::Add(draft("Unsaved task", None)))
        .unwrap();
    let opening = receive(&worker);
    assert!(opening.preview && !path.exists());
    assert_eq!(opening.snapshot.unwrap().store.tasks.len(), 1);
    finish.send(false).unwrap();
    assert!(receive(&worker).snapshot.is_err());
    assert!(!path.exists());
    worker
        .send
        .send(Command::Add(draft("Retried task", None)))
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
    let today = date("2026-11-18");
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
        rule: Some(rule.clone()),
        ..draft("Daily task", Some(today))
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
        .send(Command::Add(draft("Unrelated task", None)))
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
    let today = date("2026-11-18");
    let (file, mut store) = TaskFile::open(&path).unwrap();
    let series = store
        .add(&Draft {
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 1,
                ending: Ending::Count(5),
            }),
            ..draft("Daily task", Some(today))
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
        !removed.store.tasks.contains_key(&ids[1]) && !removed.store.tasks.contains_key(&ids[4])
    );
    assert!(
        removed.store.tasks.contains_key(&ids[2]) && removed.store.tasks.contains_key(&ids[3])
    );
    worker
        .send
        .send(Command::Add(draft("Added after deletion", None)))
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
    let today = date("2026-11-18");
    let mut warned = false;
    let worker = Worker::start_with_save(
        path.clone(),
        today,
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
    worker.send.send(Command::Add(draft("First", None))).unwrap();
    let reply = receive(&worker);
    assert!(reply.warning.is_some());
    let first = reply.snapshot.unwrap();
    assert_eq!(first.store.tasks.len(), 1);
    let disk: Store = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(disk, first.store);
    worker
        .send
        .send(Command::Ensure(horizon(today), today))
        .unwrap();
    let noop = receive(&worker);
    assert!(noop.warning.is_some());
    assert!(Arc::ptr_eq(&first, &noop.snapshot.unwrap()));
    worker
        .send
        .send(Command::Add(draft("Second", None)))
        .unwrap();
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
    let today = date("2026-11-18");
    let (file, mut store) = TaskFile::open(&path).unwrap();
    store
        .add(&Draft {
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 1,
                ending: Ending::Count(2),
            }),
            ..draft("Recurring", Some(today))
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
