#![allow(dead_code)]

use crate::{
    model::{
        Date, Draft, Ending, EventColor, EventDraft, FinanceEntry, FlowKind, Frequency,
        ReminderDraft, Rule, Store, TransactionDraft,
    },
    ui::{CalendarApp, editor::Editor, style},
    worker::{Command, Reply, Snapshot, Worker},
};
use eframe::egui::{
    Context, Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape,
    accesskit::Role, pos2, vec2,
};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) fn date(s: &str) -> Date {
    s.parse().expect("valid test date")
}

pub(crate) fn draft(title: &str, due: Option<Date>) -> Draft {
    Draft {
        title: title.into(),
        notes: String::new(),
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

pub(crate) fn priced_draft(
    title: &str,
    due: Option<Date>,
    kind: FlowKind,
    cents: u64,
    category: Option<&str>,
    rule: Option<Rule>,
) -> Draft {
    Draft {
        rule,
        finance: Some(FinanceEntry {
            kind,
            cents,
            category: category.map(str::to_owned),
        }),
        ..draft(title, due)
    }
}

pub(crate) fn event_draft(title: &str, start: Date) -> EventDraft {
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

pub(crate) fn reminder_draft(title: &str, date: Date) -> ReminderDraft {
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

pub(crate) fn tx_draft(
    title: &str,
    date: Date,
    kind: FlowKind,
    cents: u64,
    category: Option<&str>,
    rule: Option<Rule>,
) -> TransactionDraft {
    TransactionDraft {
        title: title.into(),
        notes: String::new(),
        date,
        rule,
        finance: FinanceEntry {
            kind,
            cents,
            category: category.map(str::to_owned),
        },
    }
}

pub(crate) fn rule(frequency: Frequency, interval: u32, ending: Ending) -> Rule {
    Rule {
        frequency,
        interval,
        ending,
    }
}

pub(crate) fn receive(worker: &Worker) -> Reply {
    worker
        .receive
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
}

pub(crate) fn send_command(worker: &Worker, command: Command) -> Arc<Snapshot> {
    worker.send.send(command).unwrap();
    receive(worker).snapshot.unwrap()
}

pub(crate) fn key_event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

pub(crate) fn pointer_button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    }
}

pub(crate) fn find_control_rect(output: &FullOutput, label: &str) -> Option<Rect> {
    let node = output
        .platform_output
        .accesskit_update
        .as_ref()?
        .nodes
        .iter()
        .map(|(_, node)| node)
        .filter(|node| {
            node.role() == Role::Button && node.label() == Some(label) && node.bounds().is_some()
        })
        .min_by(|a, b| a.bounds().unwrap().y0.total_cmp(&b.bounds().unwrap().y0))?;
    let rect = node.bounds()?;
    Some(Rect::from_min_max(
        pos2(rect.x0 as f32, rect.y0 as f32),
        pos2(rect.x1 as f32, rect.y1 as f32),
    ))
}

pub(crate) fn control_rect(output: &FullOutput, label: &str) -> Rect {
    find_control_rect(output, label)
        .unwrap_or_else(|| panic!("missing accessible control {label}"))
}

pub(crate) fn named_node_rect(output: &FullOutput, label: &str) -> Rect {
    let node = output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .map(|(_, node)| node)
        .filter(|node| node.label() == Some(label) && node.bounds().is_some())
        .min_by(|a, b| a.bounds().unwrap().y0.total_cmp(&b.bounds().unwrap().y0))
        .unwrap_or_else(|| panic!("missing accessible node {label}"));
    let rect = node.bounds().unwrap();
    Rect::from_min_max(
        pos2(rect.x0 as f32, rect.y0 as f32),
        pos2(rect.x1 as f32, rect.y1 as f32),
    )
}

pub(crate) fn has_label(output: &FullOutput, label: &str) -> bool {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some(label) || node.value() == Some(label))
}

pub(crate) fn row_text_input_rect(output: &FullOutput, row_center_y: f32) -> Rect {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .map(|(_, node)| node)
        .filter(|node| node.role() == Role::TextInput)
        .filter_map(|node| node.bounds())
        .map(|b| {
            Rect::from_min_max(
                pos2(b.x0 as f32, b.y0 as f32),
                pos2(b.x1 as f32, b.y1 as f32),
            )
        })
        .find(|rect| (rect.center().y - row_center_y).abs() < 4.0)
        .expect("missing TextInput on row")
}

pub(crate) fn find_label_center(output: &FullOutput, label: &str) -> Option<Pos2> {
    fn find(shape: &Shape, label: &str) -> Option<Pos2> {
        match shape {
            Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() / 2.0)
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|clipped| find(&clipped.shape, label))
}

pub(crate) fn label_center(output: &FullOutput, label: &str) -> Pos2 {
    find_label_center(output, label).expect(label)
}

pub(crate) fn label_center_in(output: &FullOutput, label: &str, bounds: Rect) -> Pos2 {
    fn find(shape: &Shape, label: &str, bounds: Rect) -> Option<Pos2> {
        match shape {
            Shape::Text(text) if text.galley.text() == label => {
                let center = text.pos + text.galley.size() / 2.0;
                bounds.contains(center).then_some(center)
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label, bounds)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|clipped| find(&clipped.shape, label, bounds))
        .expect(label)
}

pub(crate) fn collect_texts(output: &FullOutput) -> Vec<String> {
    fn visit(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(text) => out.push(text.galley.job.text.clone()),
            Shape::Vec(shapes) => {
                for s in shapes {
                    visit(s, out);
                }
            }
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        visit(&clipped.shape, &mut texts);
    }
    texts
}

pub(crate) struct AppHarness {
    pub(crate) ctx: Context,
    pub(crate) app: CalendarApp,
    pub(crate) screen_size: [f32; 2],
    _dir: Option<tempfile::TempDir>,
}

impl AppHarness {
    pub(crate) fn sample(store: Store, today: Date) -> Self {
        let ctx = Context::default();
        style(&ctx);
        let worker = Worker::start_sample(store, today, ctx.clone());
        let app = CalendarApp::with_worker(&ctx, today, worker);
        let mut harness = Self {
            ctx,
            app,
            screen_size: [1000.0, 650.0],
            _dir: None,
        };
        harness.ready();
        harness
    }

    pub(crate) fn disk() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let ctx = Context::default();
        let app = CalendarApp::from_context(&ctx, path);
        let mut harness = Self {
            ctx,
            app,
            screen_size: [1000.0, 650.0],
            _dir: Some(dir),
        };
        harness.ready();
        harness
    }

    pub(crate) fn from_path(path: PathBuf) -> Self {
        let ctx = Context::default();
        let app = CalendarApp::from_context(&ctx, path);
        let mut harness = Self {
            ctx,
            app,
            screen_size: [1000.0, 650.0],
            _dir: None,
        };
        harness.ready();
        harness
    }

    pub(crate) fn with_size(mut self, width: f32, height: f32) -> Self {
        self.screen_size = [width, height];
        self
    }

    pub(crate) fn frame(&mut self, mut events: Vec<Event>, modifiers: Modifiers) -> FullOutput {
        events.insert(0, Event::ModifiersChanged(modifiers));
        let mut out = self.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(self.screen_size[0], self.screen_size[1]),
                )),
                events,
                ..Default::default()
            },
            |ui| self.app.show(ui),
        );
        out.textures_delta.clear();
        out
    }

    pub(crate) fn timed_frame(
        &mut self,
        dt: f64,
        mut events: Vec<Event>,
        modifiers: Modifiers,
    ) -> FullOutput {
        events.insert(0, Event::ModifiersChanged(modifiers));
        let time = self.ctx.input(|i| i.time) + dt;
        let mut out = self.ctx.run_ui(
            RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(self.screen_size[0], self.screen_size[1]),
                )),
                events,
                ..Default::default()
            },
            |ui| self.app.show(ui),
        );
        out.textures_delta.clear();
        out
    }

    pub(crate) fn ready(&mut self) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            self.frame(vec![], Modifiers::NONE);
            if self.app.is_idle_with_snapshot() {
                break;
            }
            assert!(
                Instant::now() < until,
                "worker timed out: {:?}",
                self.app.last_error()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub(crate) fn click(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)], Modifiers::NONE);
        for pressed in [true, false] {
            self.frame(vec![pointer_button(pos, pressed)], Modifiers::NONE);
        }
    }

    pub(crate) fn click_control(&mut self, label: &str) {
        self.ctx.enable_accesskit();
        let output = self.frame(vec![], Modifiers::NONE);
        self.click(control_rect(&output, label).center());
    }

    pub(crate) fn click_label(&mut self, label: &str) {
        let output = self.frame(vec![], Modifiers::NONE);
        let pos = find_label_center(&output, label)
            .unwrap_or_else(|| label_center(&self.frame(vec![], Modifiers::NONE), label));
        self.click(pos);
    }
}

pub(crate) struct EditorHarness {
    pub(crate) ctx: Context,
    pub(crate) editor: Editor,
    pub(crate) today: Date,
    pub(crate) categories: Vec<String>,
    pub(crate) screen_size: [f32; 2],
}

impl EditorHarness {
    pub(crate) fn new(editor: Editor, today: Date) -> Self {
        let ctx = Context::default();
        ctx.enable_accesskit();
        style(&ctx);
        ctx.global_style_mut(|s| s.animation_time = 0.0);
        Self {
            ctx,
            editor,
            today,
            categories: Vec::new(),
            screen_size: [1000.0, 900.0],
        }
    }

    pub(crate) fn settle(&mut self) -> FullOutput {
        for _ in 0..3 {
            self.frame(vec![]);
        }
        self.frame(vec![]).0
    }

    pub(crate) fn frame(&mut self, events: Vec<Event>) -> (FullOutput, bool, Option<Command>) {
        self.frame_with_pending(events, false)
    }

    pub(crate) fn frame_with_pending(
        &mut self,
        events: Vec<Event>,
        pending: bool,
    ) -> (FullOutput, bool, Option<Command>) {
        let mut close = false;
        let mut command = None;
        let mut out = self.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(self.screen_size[0], self.screen_size[1]),
                )),
                events,
                ..Default::default()
            },
            |_ui| {
                self.editor.show(
                    &self.ctx,
                    self.today,
                    &self.categories,
                    pending,
                    &mut close,
                    &mut command,
                );
            },
        );
        out.textures_delta.clear();
        (out, close, command)
    }

    pub(crate) fn click(&mut self, pos: Pos2) -> FullOutput {
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![pointer_button(pos, true)]);
        self.frame(vec![pointer_button(pos, false)]).0
    }
}
