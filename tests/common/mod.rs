#![allow(dead_code)]

use std::{sync::Arc, time::Duration};
use taskview::{
    model::{
        Date, Draft, Ending, EventColor, EventDraft, Frequency, Id, Index, ReminderDraft, Rule,
        Store,
    },
    worker::{Command, Reply, Snapshot, Worker},
};

pub fn date(s: &str) -> Date {
    s.parse().expect("valid test date")
}

pub fn draft(title: &str, due: Option<&str>) -> Draft {
    Draft {
        title: title.into(),
        notes: String::new(),
        due: due.map(date),
        due_time: None,
        timezone: None,
        location: None,
        url: None,
        ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }
}

pub fn draft_with_date(title: &str, due: Option<Date>) -> Draft {
    Draft {
        title: title.into(),
        notes: "Keep these notes".into(),
        due,
        due_time: None,
        timezone: None,
        location: None,
        url: None,
        ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }
}

pub fn event_draft(title: &str, start: Date) -> EventDraft {
    EventDraft {
        title: title.into(),
        notes: String::new(),
        start,
        end: None,
        start_time: None,
        end_time: None,
        timezone: None,
        location: None,
        url: None,
        ics_uid: None,
        color: EventColor::default(),
        rule: None,
    }
}

pub fn reminder_draft(title: &str, date: Date) -> ReminderDraft {
    ReminderDraft {
        title: title.into(),
        notes: String::new(),
        date,
        time: None,
        timezone: None,
        location: None,
        url: None,
        rule: None,
    }
}

pub fn repeating(frequency: Frequency, ending: Ending) -> Draft {
    Draft {
        rule: Some(Rule {
            frequency,
            interval: 1,
            ending,
        }),
        ..draft("Repeat", Some("2026-01-31"))
    }
}

pub fn sorted_occurrence_ids(store: &Store) -> Vec<Id> {
    let mut values: Vec<_> = store.tasks.values().collect();
    values.sort_by_key(|t| t.occurrence.as_ref().unwrap().index);
    values.iter().map(|t| t.id).collect()
}

pub fn receive(worker: &Worker) -> Reply {
    worker
        .receive
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
}

pub fn command(worker: &Worker, command: Command) -> Arc<Snapshot> {
    worker.send.send(command).unwrap();
    receive(worker).snapshot.unwrap()
}

pub fn check_index(snapshot: &Snapshot, date: Date) {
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
