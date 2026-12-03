use std::{sync::Arc, time::Duration};
use taskview::{
    model::*,
    persistence::TaskFile,
    worker::{Command, Reply, Snapshot, Worker},
};

fn today() -> Date {
    "2026-11-18".parse().unwrap()
}
fn draft(title: &str, due: Option<Date>) -> Draft {
    Draft {
        title: title.into(),
        notes: "Keep these notes".into(),
        due,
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
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
}
fn command(worker: &Worker, command: Command) -> Arc<Snapshot> {
    worker.send.send(command).unwrap();
    receive(worker).snapshot.unwrap()
}
fn check_index(snapshot: &Snapshot, date: Date) {
    let expected = Index::new(&snapshot.store, date);
    assert_eq!(snapshot.index.dates, expected.dates);
    assert_eq!(snapshot.index.counts, expected.counts);
    assert_eq!(snapshot.index.undated, expected.undated);
    assert_eq!(
        snapshot.index.unfinished_undated,
        expected
            .undated
            .iter()
            .filter(|id| !snapshot.store.tasks[id].done)
            .count()
    );
    assert_eq!(snapshot.index.overdue, expected.overdue);
    assert_eq!(snapshot.index.unfinished, expected.unfinished);
    assert_eq!(
        snapshot.index.later(&snapshot.store, date),
        expected.later(&snapshot.store, date)
    );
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
    let end: Date = "2045-12-31".parse().unwrap();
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
    let distant = draft("Distant", Some("2050-01-01".parse().unwrap()));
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
    assert_eq!(recurring.index.on("2050-01-01".parse().unwrap()).len(), 2);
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
                    ..draft("Completed", Some("2030-01-04".parse().unwrap()))
                },
                recurring,
            ),
        );
        let first = edited.index.on("2030-01-04".parse().unwrap())[0];
        let next = edited.index.on("2030-01-11".parse().unwrap())[0];
        assert!(edited.store.tasks[&first].done);
        assert!(!edited.store.tasks[&next].done);
        assert_eq!(
            serde_json::from_slice::<Store>(&std::fs::read(path).unwrap()).unwrap(),
            edited.store
        );
    }
}
