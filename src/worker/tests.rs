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
    let Some(SavedChange::Removed(token)) = removed.saved_change else {
        panic!("expected removal token");
    };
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
    worker.send.send(Command::UndoRemove(token)).unwrap();
    let failed = receive(&worker);
    assert!(failed.can_undo && failed.snapshot.is_err());
    worker.send.send(Command::UndoRemove(token)).unwrap();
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

#[test]
fn multiple_deletions_can_be_undone_independently() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = date("2026-11-18");
    let worker = Worker::start(path, today, Default::default());
    let _ = receive(&worker);

    worker
        .send
        .send(Command::Add(draft("First task", Some(today))))
        .unwrap();
    let first_id = match receive(&worker).saved_change {
        Some(SavedChange::Added(id)) => id,
        _ => panic!("expected first task id"),
    };
    worker
        .send
        .send(Command::Add(draft("Second task", Some(today))))
        .unwrap();
    let second_id = match receive(&worker).saved_change {
        Some(SavedChange::Added(id)) => id,
        _ => panic!("expected second task id"),
    };

    worker.send.send(Command::Remove(first_id, false)).unwrap();
    let first_token = match receive(&worker).saved_change {
        Some(SavedChange::Removed(token)) => token,
        _ => panic!("expected first removal token"),
    };
    worker.send.send(Command::Remove(second_id, false)).unwrap();
    let second_token = match receive(&worker).saved_change {
        Some(SavedChange::Removed(token)) => token,
        _ => panic!("expected second removal token"),
    };

    worker.send.send(Command::UndoRemove(first_token)).unwrap();
    let after_first = receive(&worker);
    assert!(after_first.can_undo);
    let snap = after_first.snapshot.unwrap();
    assert!(snap.store.tasks.contains_key(&first_id));
    assert!(!snap.store.tasks.contains_key(&second_id));

    worker.send.send(Command::UndoRemove(second_token)).unwrap();
    let after_second = receive(&worker);
    assert!(!after_second.can_undo);
    let snap = after_second.snapshot.unwrap();
    assert!(snap.store.tasks.contains_key(&first_id));
    assert!(snap.store.tasks.contains_key(&second_id));
}

#[test]
fn out_of_order_undo_of_future_deletions_reconciles_series_stopped_before() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = date("2026-11-18");
    let worker = Worker::start(path, today, Default::default());
    let _ = receive(&worker);

    worker
        .send
        .send(Command::Add(Draft {
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 1,
                ending: Ending::Count(5),
            }),
            ..draft("Daily standup", Some(today))
        }))
        .unwrap();
    let snap = receive(&worker).snapshot.unwrap();
    let mut occs: Vec<(u32, Id)> = snap
        .store
        .tasks
        .values()
        .filter_map(|t| t.occurrence.as_ref().map(|o| (o.index, t.id)))
        .collect();
    occs.sort_by_key(|(idx, _)| *idx);
    assert_eq!(occs.len(), 5);
    let series_id = snap.store.tasks[&occs[0].1].occurrence.as_ref().unwrap().series;

    worker.send.send(Command::Remove(occs[3].1, true)).unwrap();
    let del_three = match receive(&worker).saved_change {
        Some(SavedChange::Removed(token)) => token,
        _ => panic!("expected removal token for occ 3"),
    };
    worker.send.send(Command::Remove(occs[1].1, true)).unwrap();
    let del_one = match receive(&worker).saved_change {
        Some(SavedChange::Removed(token)) => token,
        _ => panic!("expected removal token for occ 1"),
    };

    worker.send.send(Command::UndoRemove(del_three)).unwrap();
    let after_undo_three = receive(&worker).snapshot.unwrap();
    assert_eq!(
        after_undo_three.store.series[&series_id].stopped_before,
        Some(1)
    );
    assert!(after_undo_three.store.tasks.contains_key(&occs[0].1));
    assert!(!after_undo_three.store.tasks.contains_key(&occs[1].1));
    assert!(!after_undo_three.store.tasks.contains_key(&occs[2].1));
    assert!(after_undo_three.store.tasks.contains_key(&occs[3].1));
    assert!(after_undo_three.store.tasks.contains_key(&occs[4].1));

    worker.send.send(Command::UndoRemove(del_one)).unwrap();
    let after_undo_one = receive(&worker).snapshot.unwrap();
    assert_eq!(after_undo_one.store.series[&series_id].stopped_before, None);
    for (_, id) in &occs {
        assert!(after_undo_one.store.tasks.contains_key(id));
    }
}

#[test]
fn forget_remove_discards_only_the_targeted_deletion_token() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = date("2026-11-18");
    let worker = Worker::start(path, today, Default::default());
    let _ = receive(&worker);

    worker
        .send
        .send(Command::Add(draft("Alpha", Some(today))))
        .unwrap();
    let alpha = match receive(&worker).saved_change {
        Some(SavedChange::Added(id)) => id,
        _ => panic!("expected alpha id"),
    };
    worker
        .send
        .send(Command::Add(draft("Beta", Some(today))))
        .unwrap();
    let beta = match receive(&worker).saved_change {
        Some(SavedChange::Added(id)) => id,
        _ => panic!("expected beta id"),
    };

    worker.send.send(Command::Remove(alpha, false)).unwrap();
    let alpha_token = match receive(&worker).saved_change {
        Some(SavedChange::Removed(token)) => token,
        _ => panic!("expected alpha token"),
    };
    worker.send.send(Command::Remove(beta, false)).unwrap();
    let beta_token = match receive(&worker).saved_change {
        Some(SavedChange::Removed(token)) => token,
        _ => panic!("expected beta token"),
    };

    worker
        .send
        .send(Command::ForgetRemove(alpha_token))
        .unwrap();

    worker
        .send
        .send(Command::UndoRemove(alpha_token))
        .unwrap();
    let failed = receive(&worker);
    assert!(failed.snapshot.is_err());
    assert!(failed.can_undo);

    worker.send.send(Command::UndoRemove(beta_token)).unwrap();
    let after_beta = receive(&worker);
    assert!(!after_beta.can_undo);
    let snap = after_beta.snapshot.unwrap();
    assert!(!snap.store.tasks.contains_key(&alpha));
    assert!(snap.store.tasks.contains_key(&beta));
}

#[test]
fn unrelated_future_move_preserves_earlier_move_deletion_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = date("2026-11-18");
    let worker = Worker::start(path, today, Default::default());
    let _ = receive(&worker);

    worker
        .send
        .send(Command::Add(Draft {
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 1,
                ending: Ending::Count(4),
            }),
            ..draft("Series A", Some(today))
        }))
        .unwrap();
    let snap_a = receive(&worker).snapshot.unwrap();
    let mut a_occs: Vec<(u32, Id)> = snap_a
        .store
        .tasks
        .values()
        .filter_map(|t| t.occurrence.as_ref().map(|o| (o.index, t.id)))
        .collect();
    a_occs.sort_by_key(|(idx, _)| *idx);

    worker
        .send
        .send(Command::Add(Draft {
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 1,
                ending: Ending::Count(3),
            }),
            ..draft("Series B", Some(today))
        }))
        .unwrap();
    let snap_b = receive(&worker).snapshot.unwrap();
    let b_first = snap_b
        .store
        .tasks
        .values()
        .find(|t| t.title == "Series B" && t.occurrence.as_ref().is_some_and(|o| o.index == 0))
        .unwrap()
        .id;

    worker.send.send(Command::Remove(a_occs[2].1, true)).unwrap();
    let del_a = match receive(&worker).saved_change {
        Some(SavedChange::Removed(token)) => token,
        _ => panic!("expected deletion token"),
    };

    let mut edit_a = Draft::from(&snap_b.store.tasks[&a_occs[1].1]);
    edit_a.due = Some(today + chrono::Duration::days(10));
    worker
        .send
        .send(Command::Edit(a_occs[1].1, edit_a, true))
        .unwrap();
    let move_a = match receive(&worker).saved_change {
        Some(SavedChange::Moved { token, .. }) => token,
        _ => panic!("expected move_a token"),
    };

    let mut edit_b = Draft::from(&snap_b.store.tasks[&b_first]);
    edit_b.due = Some(today + chrono::Duration::days(20));
    worker
        .send
        .send(Command::Edit(b_first, edit_b, true))
        .unwrap();
    let _ = receive(&worker);

    worker.send.send(Command::UndoMove(move_a)).unwrap();
    let _ = receive(&worker).snapshot.unwrap();

    worker.send.send(Command::UndoRemove(del_a)).unwrap();
    let restored = receive(&worker).snapshot.unwrap();
    assert!(restored.store.tasks.contains_key(&a_occs[2].1));
    assert!(restored.store.tasks.contains_key(&a_occs[3].1));
}
