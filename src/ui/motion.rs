use eframe::egui::*;

pub(super) const FEEDBACK: f32 = 0.09;
pub(super) const MOVEMENT: f32 = 0.14;
pub(super) const TRACKPAD_DECAY_TIME: f32 = 0.32;
const HOVER_OUT: f32 = 0.240;
const SCROLL_DURATION: f32 = 0.30;
const TRACKPAD_VELOCITY_WINDOW: f64 = 0.08;
const TRACKPAD_PAUSE_CUTOFF: f64 = 0.06;
const TRACKPAD_MIN_VELOCITY: f32 = 120.0;
const TRACKPAD_MAX_VELOCITY: f32 = 6000.0;
const TRACKPAD_MAX_DT: f32 = 0.05;
const TRACKPAD_MIN_SPAN: f64 = 0.016;

pub(super) fn reduced_preference() -> bool {
    if let Ok(setting) = std::env::var("TASKVIEW_REDUCED_MOTION") {
        return setting == "1";
    }
    static DESKTOP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DESKTOP.get_or_init(|| {
        std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
            .is_ok_and(|output| output.status.success() && output.stdout.trim_ascii() == b"false")
    })
}

pub(super) fn reduced(ctx: &Context) -> bool {
    ctx.global_style().animation_time == 0.0
}

pub(super) fn ease_out(progress: f32) -> f32 {
    1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3)
}

pub(super) fn progress(ctx: &Context, started: f64, seconds: f32) -> f32 {
    if reduced(ctx) {
        return 1.0;
    }
    let elapsed = ctx.input(|input| input.time - started) as f32;
    let progress = ease_out(elapsed / seconds);
    if progress < 1.0 {
        ctx.request_repaint();
    }
    progress
}

pub(super) enum Scroll {
    Requested { approach: Option<f32> },
    Moving { started: f64, from: f32, to: f32 },
}

impl Scroll {
    pub(super) fn offset(
        &mut self,
        ui: &Ui,
        current: f32,
        target: f32,
        extent: f32,
    ) -> (f32, bool) {
        let viewport = ui.available_height();
        let max = (extent - viewport).max(0.0);
        let target = target.clamp(0.0, max);
        let (started, from, to) = match *self {
            Self::Requested { approach } => {
                let distance = approach.map_or_else(
                    || (current - target).clamp(-2.0 * viewport, 2.0 * viewport),
                    |direction| -direction * 0.75 * viewport,
                );
                let started = ui.input(|input| input.time);
                let from = (target + distance).clamp(0.0, max);
                *self = Self::Moving {
                    started,
                    from,
                    to: target,
                };
                (started, from, target)
            }
            Self::Moving { started, from, to } => (started, from, to),
        };
        if (from - to).abs() < 0.5 {
            return (target, true);
        }
        let progress = progress(ui.ctx(), started, SCROLL_DURATION);
        if progress >= 1.0 {
            (target, true)
        } else {
            (lerp(from..=to, progress).clamp(0.0, max), false)
        }
    }
}

pub(super) fn wheel_moved(ctx: &Context) -> bool {
    ctx.input(|input| {
        input.raw.events.iter().any(|event| {
            matches!(
                event,
                Event::MouseWheel { delta, source, .. }
                    if *delta != Vec2::ZERO && *source != MouseWheelSource::Momentum
            )
        })
    })
}

struct ScrollSample {
    time: f64,
    delta: Vec2,
}

#[derive(Default)]
pub(super) struct TrackpadScroll {
    in_touch: bool,
    gesture_modifiers: Modifiers,
    samples: Vec<ScrollSample>,
    momentum_vel: Vec2,
    momentum_active: bool,
    momentum_started: bool,
    last_momentum_time: Option<f64>,
}

impl TrackpadScroll {
    fn stop_momentum(&mut self) {
        self.momentum_vel = Vec2::ZERO;
        self.momentum_active = false;
        self.momentum_started = false;
        self.last_momentum_time = None;
    }

    fn record_sample(&mut self, now: f64, delta: Vec2) {
        self.samples
            .retain(|sample| now - sample.time <= TRACKPAD_VELOCITY_WINDOW);
        for axis in 0..2 {
            if delta[axis] == 0.0 {
                continue;
            }
            if let Some(prev) = self.samples.iter().rev().find(|s| s.delta[axis] != 0.0)
                && prev.delta[axis] * delta[axis] < 0.0
            {
                for sample in &mut self.samples {
                    sample.delta[axis] = 0.0;
                }
            }
        }
        self.samples.retain(|sample| sample.delta != Vec2::ZERO);
        self.samples.push(ScrollSample { time: now, delta });
    }

    fn release_velocity(&mut self, now: f64) -> Vec2 {
        self.samples
            .retain(|sample| now - sample.time <= TRACKPAD_VELOCITY_WINDOW);
        let Some(last) = self.samples.last() else {
            return Vec2::ZERO;
        };
        if now - last.time > TRACKPAD_PAUSE_CUTOFF {
            return Vec2::ZERO;
        }
        let oldest = self.samples[0].time;
        let span = (now - oldest).max(TRACKPAD_MIN_SPAN) as f32;
        let total = self
            .samples
            .iter()
            .fold(Vec2::ZERO, |acc, sample| acc + sample.delta);
        total / span
    }
}

impl Plugin for TrackpadScroll {
    fn debug_name(&self) -> &'static str {
        "TrackpadScroll"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let now = input
            .time
            .unwrap_or_else(|| ctx.input(|i| i.time) + f64::from(input.predicted_dt));
        let kinetic = ctx.global_style().spacing.scroll.kinetic;
        let current_modifiers = ctx.input(|i| i.modifiers);
        let modifier_blocked =
            current_modifiers.alt || current_modifiers.ctrl || current_modifiers.command;
        let has_cancel_event = input.events.iter().any(|event| {
            matches!(
                event,
                Event::PointerButton { pressed: true, .. }
                    | Event::Key { pressed: true, .. }
                    | Event::PointerGone
                    | Event::WindowFocused(false)
            )
        });
        let has_wheel_event = input
            .events
            .iter()
            .any(|event| matches!(event, Event::MouseWheel { .. }));

        let incoming = std::mem::take(&mut input.events);
        let mut out = Vec::with_capacity(incoming.len() + 2);

        if self.momentum_active
            && (has_cancel_event
                || modifier_blocked
                || reduced(ctx)
                || kinetic.decay_time <= 0.0)
        {
            if !has_wheel_event && self.momentum_started {
                out.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: Vec2::ZERO,
                    phase: TouchPhase::End,
                    source: MouseWheelSource::Momentum,
                    modifiers: Modifiers::NONE,
                });
            }
            self.stop_momentum();
        }

        for event in incoming {
            match event {
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta,
                    phase,
                    source: MouseWheelSource::Unknown,
                    modifiers,
                } => {
                    if self.momentum_active {
                        self.stop_momentum();
                    }
                    match phase {
                        TouchPhase::Start => {
                            self.in_touch = true;
                            self.gesture_modifiers = modifiers;
                            self.samples.clear();
                            out.push(Event::MouseWheel {
                                unit: MouseWheelUnit::Point,
                                delta: Vec2::ZERO,
                                phase: TouchPhase::Start,
                                source: MouseWheelSource::Trackpad,
                                modifiers,
                            });
                            if delta != Vec2::ZERO {
                                self.record_sample(now, delta);
                                out.push(Event::MouseWheel {
                                    unit: MouseWheelUnit::Point,
                                    delta,
                                    phase: TouchPhase::Move,
                                    source: MouseWheelSource::Trackpad,
                                    modifiers,
                                });
                            }
                        }
                        TouchPhase::Move => {
                            if self.in_touch {
                                self.gesture_modifiers |= modifiers;
                                if delta != Vec2::ZERO {
                                    self.record_sample(now, delta);
                                }
                                out.push(Event::MouseWheel {
                                    unit: MouseWheelUnit::Point,
                                    delta,
                                    phase: TouchPhase::Move,
                                    source: MouseWheelSource::Trackpad,
                                    modifiers,
                                });
                            } else {
                                out.push(Event::MouseWheel {
                                    unit: MouseWheelUnit::Point,
                                    delta,
                                    phase: TouchPhase::Move,
                                    source: MouseWheelSource::Unknown,
                                    modifiers,
                                });
                            }
                        }
                        TouchPhase::End => {
                            if delta != Vec2::ZERO {
                                if !self.in_touch {
                                    out.push(Event::MouseWheel {
                                        unit: MouseWheelUnit::Point,
                                        delta: Vec2::ZERO,
                                        phase: TouchPhase::Start,
                                        source: MouseWheelSource::Trackpad,
                                        modifiers,
                                    });
                                }
                                self.record_sample(now, delta);
                                out.push(Event::MouseWheel {
                                    unit: MouseWheelUnit::Point,
                                    delta,
                                    phase: TouchPhase::Move,
                                    source: MouseWheelSource::Trackpad,
                                    modifiers,
                                });
                            }
                            out.push(Event::MouseWheel {
                                unit: MouseWheelUnit::Point,
                                delta: Vec2::ZERO,
                                phase: TouchPhase::End,
                                source: MouseWheelSource::Trackpad,
                                modifiers,
                            });
                            let blocked = modifier_blocked
                                || self.gesture_modifiers.alt
                                || self.gesture_modifiers.ctrl
                                || self.gesture_modifiers.command
                                || modifiers.alt
                                || modifiers.ctrl
                                || modifiers.command;
                            if !blocked
                                && !has_cancel_event
                                && !reduced(ctx)
                                && kinetic.decay_time > 0.0
                            {
                                let vel = self.release_velocity(now);
                                let speed = vel.length();
                                if speed >= TRACKPAD_MIN_VELOCITY {
                                    self.momentum_vel = if speed > TRACKPAD_MAX_VELOCITY {
                                        vel * (TRACKPAD_MAX_VELOCITY / speed)
                                    } else {
                                        vel
                                    };
                                    self.momentum_active = true;
                                    self.momentum_started = false;
                                    self.last_momentum_time = Some(now);
                                    ctx.request_repaint();
                                }
                            }
                            self.in_touch = false;
                            self.gesture_modifiers = Modifiers::NONE;
                            self.samples.clear();
                        }
                        TouchPhase::Cancel => {
                            self.in_touch = false;
                            self.gesture_modifiers = Modifiers::NONE;
                            self.samples.clear();
                            out.push(Event::MouseWheel {
                                unit: MouseWheelUnit::Point,
                                delta: Vec2::ZERO,
                                phase: TouchPhase::Cancel,
                                source: MouseWheelSource::Trackpad,
                                modifiers,
                            });
                        }
                    }
                }
                Event::MouseWheel { .. } => {
                    if self.momentum_active {
                        self.stop_momentum();
                    }
                    out.push(event);
                }
                other => out.push(other),
            }
        }

        if self.momentum_active && !has_wheel_event {
            let dt = self.last_momentum_time.map_or(0.0, |prev| {
                (now - prev).clamp(0.0, f64::from(TRACKPAD_MAX_DT)) as f32
            });
            self.last_momentum_time = Some(now);
            if dt > 0.0 {
                let decay = kinetic.decay_time;
                let stop_distance = kinetic.stop_distance.max(0.1);
                let new_vel = self.momentum_vel * (-dt / decay).exp();
                let delta = (self.momentum_vel - new_vel) * decay;
                self.momentum_vel = new_vel;
                if !self.momentum_started {
                    self.momentum_started = true;
                    out.push(Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta: Vec2::ZERO,
                        phase: TouchPhase::Start,
                        source: MouseWheelSource::Momentum,
                        modifiers: Modifiers::NONE,
                    });
                }
                if delta != Vec2::ZERO {
                    out.push(Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta,
                        phase: TouchPhase::Move,
                        source: MouseWheelSource::Momentum,
                        modifiers: Modifiers::NONE,
                    });
                }
                if self.momentum_vel.length() * decay < stop_distance
                    || !self.momentum_vel.is_finite()
                {
                    out.push(Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta: Vec2::ZERO,
                        phase: TouchPhase::End,
                        source: MouseWheelSource::Momentum,
                        modifiers: Modifiers::NONE,
                    });
                    self.stop_momentum();
                } else {
                    ctx.request_repaint();
                }
            } else {
                ctx.request_repaint();
            }
        }

        input.events = out;
    }
}

pub(super) fn appearance(ctx: &Context, id: Id) -> f32 {
    let frame = ctx.cumulative_frame_nr();
    let now = ctx.input(|input| input.time);
    let started = ctx.data_mut(|data| {
        let (previous, started) = data.get_temp::<(u64, f64)>(id).unwrap_or((u64::MAX, now));
        let started = if frame.saturating_sub(previous) <= 1 && previous <= frame {
            started
        } else {
            now
        };
        data.insert_temp(id, (frame, started));
        started
    });
    progress(ctx, started, MOVEMENT)
}

#[derive(Clone, Copy)]
struct Transition<T> {
    from: T,
    to: T,
    seconds: f32,
    started: f64,
    frame: u64,
}

#[derive(Clone)]
struct Recent<T> {
    entries: std::collections::HashMap<Id, Transition<T>>,
    frame: u64,
}

impl<T> Default for Recent<T> {
    fn default() -> Self {
        Self {
            entries: Default::default(),
            frame: 0,
        }
    }
}

fn animate<T: Copy + PartialEq + Send + Sync + 'static>(
    ctx: &Context,
    id: Id,
    target: T,
    seconds: f32,
    interpolate: impl Fn(T, T, f32) -> T,
) -> T {
    let frame = ctx.cumulative_frame_nr();
    let now = ctx.input(|input| input.time);
    let state = ctx.data_mut(|data| {
        let recent = data.get_temp_mut_or_default::<Recent<T>>(Id::unique("visible_ui_motion"));
        if recent.frame != frame {
            recent
                .entries
                .retain(|_, state| frame.saturating_sub(state.frame) <= 1);
            recent.frame = frame;
        }
        let state = recent.entries.entry(id).or_insert(Transition {
            from: target,
            to: target,
            seconds,
            started: now,
            frame,
        });
        if state.to != target {
            if seconds <= 0.0 {
                state.from = target;
            } else {
                let elapsed = (now - state.started) as f32;
                let prev = if state.seconds <= 0.0 {
                    1.0
                } else {
                    ease_out(elapsed / state.seconds)
                };
                state.from = interpolate(state.from, state.to, prev);
            }
            state.seconds = seconds;
            state.to = target;
            state.started = now;
        }
        state.frame = frame;
        *state
    });
    if state.from == state.to || state.seconds <= 0.0 {
        return state.to;
    }
    let progress = progress(ctx, state.started, state.seconds);
    interpolate(state.from, state.to, progress)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Background {
    pub(super) base: Color32,
    pub(super) overlay: Option<Color32>,
}

impl Background {
    pub(super) fn paint(self, painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>) {
        let radius = radius.into();
        if self.base != Color32::TRANSPARENT {
            painter.rect_filled(rect, radius, self.base);
        }
        if let Some(overlay) = self.overlay {
            painter.rect_filled(rect, radius, overlay);
        }
    }

    pub(super) fn shape(self, rect: Rect, radius: impl Into<CornerRadius>) -> Shape {
        let radius = radius.into();
        match (self.base != Color32::TRANSPARENT, self.overlay) {
            (true, Some(overlay)) => Shape::Vec(vec![
                Shape::rect_filled(rect, radius, self.base),
                Shape::rect_filled(rect, radius, overlay),
            ]),
            (true, None) => Shape::rect_filled(rect, radius, self.base),
            (false, Some(overlay)) => Shape::rect_filled(rect, radius, overlay),
            (false, None) => Shape::Noop,
        }
    }
}

fn fade_alpha(from: Color32, to: Color32, progress: f32) -> Color32 {
    let t = progress.clamp(0.0, 1.0);
    let a = (f32::from(from.a()) + (f32::from(to.a()) - f32::from(from.a())) * t)
        .round()
        .clamp(0.0, 255.0) as u8;
    if a == 0 {
        Color32::TRANSPARENT
    } else if to.a() == 0 {
        Color32::from_rgba_unmultiplied(from.r(), from.g(), from.b(), a)
    } else {
        Color32::from_rgba_unmultiplied(to.r(), to.g(), to.b(), a)
    }
}

pub(super) fn colour(ui: &Ui, id: Id, target: Color32) -> Color32 {
    animate(ui.ctx(), id, target, FEEDBACK, super::theme::tint)
}

pub(super) fn background(
    ui: &Ui,
    response: &Response,
    rest: Color32,
    hover: Color32,
    pressed: Color32,
) -> Background {
    let (target, duration) = if response.is_pointer_button_down_on() {
        (pressed, 0.0)
    } else if response.hovered() {
        (hover, 0.0)
    } else {
        (Color32::TRANSPARENT, HOVER_OUT)
    };
    let overlay = animate(ui.ctx(), response.id, target, duration, fade_alpha);
    if overlay.a() == 0 {
        Background {
            base: rest,
            overlay: None,
        }
    } else if overlay.a() == 255 {
        Background {
            base: overlay,
            overlay: None,
        }
    } else {
        Background {
            base: rest,
            overlay: Some(overlay),
        }
    }
}

pub(super) fn icon_colour(ctx: &Context, id: Id, highlighted: bool) -> Color32 {
    let (target, seconds) = if highlighted {
        (super::theme::ACCENT, 0.0)
    } else {
        (super::theme::INK, HOVER_OUT)
    };
    animate(ctx, id, target, seconds, super::theme::tint)
}

pub(super) fn toggle(ui: &Ui, id: Id, on: bool) -> f32 {
    animate(
        ui.ctx(),
        id,
        if on { 1.0 } else { 0.0 },
        MOVEMENT,
        |from, to, t| emath::lerp(from..=to, t),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trackpad_context(reduced_motion: bool) -> Context {
        let ctx = Context::default();
        ctx.add_plugin(TrackpadScroll::default());
        ctx.global_style_mut(|style| {
            style.animation_time = if reduced_motion { 0.0 } else { FEEDBACK };
            style.spacing.scroll.kinetic.decay_time = if reduced_motion {
                0.0
            } else {
                TRACKPAD_DECAY_TIME
            };
            style.spacing.scroll.kinetic.rubber_band = !reduced_motion;
        });
        ctx
    }

    fn scroll_step(ctx: &Context, time: f64, events: Vec<Event>) -> (f32, Option<MouseWheelSource>) {
        let mut offset = 0.0;
        let mut source = None;
        let out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                time: Some(time),
                predicted_dt: 1.0 / 60.0,
                events,
                ..Default::default()
            },
            |ui| {
                source = ui.input(|i| i.scroll_source());
                CentralPanel::default().show(ui, |ui| {
                    let out = ScrollArea::vertical()
                        .id_salt("trackpad_test_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.allocate_exact_size(vec2(300.0, 4000.0), Sense::hover());
                        });
                    offset = out.state.clamped_offset().y;
                });
            },
        );
        out.drop_without_applying_deltas();
        (offset, source)
    }

    fn wheel_event(phase: TouchPhase, delta_y: f32, modifiers: Modifiers) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, delta_y),
            phase,
            source: MouseWheelSource::Unknown,
            modifiers,
        }
    }

    fn perform_flick(ctx: &Context, start_time: f64, modifiers: Modifiers) -> (f32, f64) {
        let pointer = pos2(150.0, 150.0);
        let mut t = start_time;
        scroll_step(ctx, t, vec![Event::PointerMoved(pointer)]);
        t += 0.016;
        scroll_step(
            ctx,
            t,
            vec![
                Event::PointerMoved(pointer),
                wheel_event(TouchPhase::Start, -24.0, modifiers),
            ],
        );
        t += 0.016;
        scroll_step(
            ctx,
            t,
            vec![
                Event::PointerMoved(pointer),
                wheel_event(TouchPhase::Move, -32.0, modifiers),
            ],
        );
        t += 0.016;
        scroll_step(
            ctx,
            t,
            vec![
                Event::PointerMoved(pointer),
                wheel_event(TouchPhase::Move, -32.0, modifiers),
            ],
        );
        t += 0.016;
        let (offset_at_release, _) = scroll_step(
            ctx,
            t,
            vec![
                Event::PointerMoved(pointer),
                wheel_event(TouchPhase::End, 0.0, modifiers),
            ],
        );
        (offset_at_release, t)
    }

    #[test]
    fn trackpad_start_phase_preserves_initial_scroll_delta() {
        let ctx = trackpad_context(false);
        let pointer = pos2(150.0, 150.0);
        scroll_step(&ctx, 1.0, vec![Event::PointerMoved(pointer)]);
        let (offset, source) = scroll_step(
            &ctx,
            1.016,
            vec![
                Event::PointerMoved(pointer),
                wheel_event(TouchPhase::Start, -30.0, Modifiers::NONE),
            ],
        );
        assert!((offset - 30.0).abs() < 0.5);
        assert_eq!(source, Some(MouseWheelSource::Trackpad));
    }

    #[test]
    fn trackpad_flick_coasts_with_exponential_momentum_after_release() {
        let ctx = trackpad_context(false);
        let (offset_at_release, mut t) = perform_flick(&ctx, 1.0, Modifiers::NONE);
        assert!(offset_at_release > 80.0);

        t += 0.016;
        let (first_coast, source) = scroll_step(&ctx, t, vec![]);
        assert!(first_coast > offset_at_release + 10.0);
        assert_eq!(source, Some(MouseWheelSource::Momentum));

        let mut prev = first_coast;
        for _ in 0..180 {
            t += 0.016;
            let (next, _) = scroll_step(&ctx, t, vec![]);
            assert!(next >= prev - 0.01);
            prev = next;
        }
        assert!(prev > first_coast + 100.0);

        t += 0.016;
        let (settled, _) = scroll_step(&ctx, t, vec![]);
        assert!((settled - prev).abs() < 0.01);
    }

    #[test]
    fn trackpad_pause_before_release_stops_without_momentum() {
        let ctx = trackpad_context(false);
        let pointer = pos2(150.0, 150.0);
        scroll_step(&ctx, 1.0, vec![Event::PointerMoved(pointer)]);
        scroll_step(
            &ctx,
            1.016,
            vec![
                Event::PointerMoved(pointer),
                wheel_event(TouchPhase::Start, -30.0, Modifiers::NONE),
            ],
        );
        scroll_step(
            &ctx,
            1.032,
            vec![
                Event::PointerMoved(pointer),
                wheel_event(TouchPhase::Move, -30.0, Modifiers::NONE),
            ],
        );
        let (at_release, _) = scroll_step(
            &ctx,
            1.15,
            vec![
                Event::PointerMoved(pointer),
                wheel_event(TouchPhase::End, 0.0, Modifiers::NONE),
            ],
        );
        let (after, _) = scroll_step(&ctx, 1.166, vec![]);
        assert!((after - at_release).abs() < 0.01);
    }

    #[test]
    fn trackpad_momentum_cancels_on_pointer_press_key_or_new_scroll() {
        let ctx = trackpad_context(false);
        let pointer = pos2(150.0, 150.0);
        let (at_release, mut t) = perform_flick(&ctx, 1.0, Modifiers::NONE);
        t += 0.016;
        let (coasting, _) = scroll_step(&ctx, t, vec![]);
        assert!(coasting > at_release);

        t += 0.016;
        let (after_click, _) = scroll_step(
            &ctx,
            t,
            vec![Event::PointerButton {
                pos: pointer,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!((after_click - coasting).abs() < 0.01);

        t += 0.016;
        let (later, _) = scroll_step(&ctx, t, vec![]);
        assert!((later - after_click).abs() < 0.01);

        let (at_release_2, mut t2) = perform_flick(&ctx, 3.0, Modifiers::NONE);
        t2 += 0.016;
        let (coasting_2, _) = scroll_step(&ctx, t2, vec![]);
        assert!(coasting_2 > at_release_2);

        t2 += 0.016;
        let (after_key, _) = scroll_step(
            &ctx,
            t2,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!((after_key - coasting_2).abs() < 0.01);
    }

    #[test]
    fn trackpad_momentum_respects_reduced_motion_and_zoom_modifiers() {
        let reduced_ctx = trackpad_context(true);
        let (at_release, t) = perform_flick(&reduced_ctx, 1.0, Modifiers::NONE);
        let (after, _) = scroll_step(&reduced_ctx, t + 0.016, vec![]);
        assert!((after - at_release).abs() < 0.01);

        let mod_ctx = trackpad_context(false);
        let (at_release_alt, t_alt) = perform_flick(&mod_ctx, 1.0, Modifiers::ALT);
        let (after_alt, _) = scroll_step(&mod_ctx, t_alt + 0.016, vec![]);
        assert!((after_alt - at_release_alt).abs() < 0.01);
    }
}
