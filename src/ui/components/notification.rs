use super::{ButtonKind, CONTAINER_PADDING, action, balanced_text};
use crate::ui::theme::{ACCENT, ERROR_FILL, INK, PANEL_RADIUS, RED, SELECTION, continuous_corners};
use eframe::egui::{emath::Rot2, *};
use std::{collections::BTreeMap, time::Duration};

const HEIGHT: f32 = 66.0;
const STACK_GAP: f32 = 12.0;
const BOTTOM_MARGIN: f32 = 12.0;
const MAX_WIDTH: f32 = 500.0;
const GRAVITY: f32 = 1900.0;

const FLING_ENERGY_PER_MASS: f32 = 0.5 * 420.0 * 420.0;
const HELD_PHYSICS_STEP: f32 = 1.0 / 240.0;
const SLOT_PHYSICS_STEP: f32 = 1.0 / 240.0;
const SLOT_MAX_DT: f32 = 0.5;
const SLOT_OMEGA: f32 = 24.0;
const SLOT_ZETA: f32 = 0.62;
const BUMP_LAUNCH_VY: f32 = -920.0;
const BUMP_ENTRY_VY: f32 = -980.0;
const BUMP_ENTRY_GAP: f32 = 24.0;
const SOLO_ENTRY_OFFSET: f32 = 24.0;
const SOLO_ENTRY_VY: f32 = -360.0;
const MAX_POINTER_INTERVAL: f32 = 0.1;
const MAX_HELD_CATCH_UP: f32 = 0.5;
const MAX_HELD_STEPS: usize = 32;
const HELD_LINEAR_DRAG: f32 = 0.55;
const HELD_QUADRATIC_DRAG: f32 = 0.10;

pub(in crate::ui) struct Notification {
    pub(in crate::ui) id: u64,
    message: String,
    base_lifetime: Option<f64>,
    remaining: Option<f64>,
    running_since: Option<f64>,
    shortened: bool,
    pub(in crate::ui) error: bool,
}

impl Notification {
    pub(in crate::ui) fn new(
        id: u64,
        message: impl Into<String>,
        lifetime: Option<Duration>,
    ) -> Self {
        let base_lifetime = lifetime.map(|time| time.as_secs_f64());
        Self {
            id,
            message: message.into(),
            base_lifetime,
            remaining: base_lifetime,
            running_since: None,
            shortened: false,
            error: false,
        }
    }

    pub(in crate::ui) fn error(id: u64, message: impl Into<String>) -> Self {
        Self {
            id,
            message: message.into(),
            base_lifetime: None,
            remaining: None,
            running_since: None,
            shortened: false,
            error: true,
        }
    }

    pub(in crate::ui) fn mark_queued(&mut self) {
        if !self.shortened {
            self.shortened = true;
            if let (Some(base), Some(remaining)) = (self.base_lifetime, &mut self.remaining) {
                *remaining = (*remaining).min(base * 0.5);
            }
        }
    }

    pub(in crate::ui) fn pause(&mut self, now: f64) {
        if let Some(since) = self.running_since.take()
            && let Some(remaining) = &mut self.remaining
        {
            *remaining -= (now - since).max(0.0);
        }
    }

    pub(in crate::ui) fn expire(&mut self) {
        self.remaining = Some(0.0);
        self.running_since = None;
    }

    pub(in crate::ui) fn expired(&self) -> bool {
        self.remaining.is_some_and(|remaining| remaining <= 0.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum NotificationEvent {
    Action(u64),
    Dismissed(u64),
}

#[derive(Clone, Copy)]
struct Pose {
    center: Pos2,
    angle: f32,
}

#[derive(Clone, Copy)]
struct Motion {
    pose: Pose,
    velocity: Vec2,
    spin: f32,
}

impl Motion {
    fn falling(self, seconds: f32, gravity: f32) -> Self {
        let acceleration = vec2(0.0, gravity);
        Self {
            pose: Pose {
                center: self.pose.center
                    + self.velocity * seconds
                    + acceleration * (0.5 * seconds * seconds),
                angle: self.pose.angle + self.spin * seconds,
            },
            velocity: self.velocity + acceleration * seconds,
            spin: self.spin,
        }
    }

    fn should_fling(&self, size: Vec2) -> bool {
        let energy_per_mass =
            0.5 * (self.velocity.length_sq() + center_inertia_per_mass(size) * self.spin.powi(2));
        energy_per_mass >= FLING_ENERGY_PER_MASS
    }
}

fn center_inertia_per_mass(size: Vec2) -> f32 {
    size.length_sq() / 12.0
}

impl Pose {
    fn local(self, pointer: Pos2) -> Vec2 {
        Rot2::from_angle(-self.angle) * (pointer - self.center)
    }

    fn contains(self, size: Vec2, pointer: Pos2) -> bool {
        let local = self.local(pointer).abs();
        local.x <= size.x * 0.5 && local.y <= size.y * 0.5
    }

    fn intersects(self, size: Vec2, screen: Rect) -> bool {
        let rotation = Rot2::from_angle(self.angle);
        let axes = [Vec2::X, Vec2::Y, rotation * Vec2::X, rotation * Vec2::Y];

        axes.into_iter().all(|axis| {
            let separation = (screen.center() - self.center).dot(axis).abs();
            let window_extent = screen.size().dot(axis.abs()) * 0.5;
            let card_extent = size.dot((rotation.inverse() * axis).abs()) * 0.5;
            separation < window_extent + card_extent
        })
    }

    fn visible_or_falling_into(self, size: Vec2, screen: Rect) -> bool {
        if self.intersects(size, screen) {
            return true;
        }
        self.center.y < screen.top()
            && (self.center.x - screen.center().x).abs() < screen.width() * 0.5 + size.length() * 0.5
    }
}

#[derive(Clone, Copy)]
struct PointerSample {
    pos: Pos2,
    time: f64,
}

#[derive(Clone, Copy)]
struct PointerHistory {
    previous: Option<PointerSample>,
    latest: PointerSample,
}

impl PointerHistory {
    fn new(pos: Pos2, time: f64) -> Self {
        Self {
            previous: None,
            latest: PointerSample { pos, time },
        }
    }

    fn velocity_at(&self, pos: Pos2, time: f64) -> Vec2 {
        let latest = self.latest;
        let dt = (time - latest.time) as f32;
        if dt <= 0.0 || dt > MAX_POINTER_INTERVAL || pos == latest.pos {
            return Vec2::ZERO;
        }

        let secant = (pos - latest.pos) / dt;
        let Some(previous) = self.previous else {
            return secant;
        };
        let previous_dt = (latest.time - previous.time) as f32;
        if previous_dt + dt > MAX_POINTER_INTERVAL {
            return secant;
        }

        let previous_secant = (latest.pos - previous.pos) / previous_dt;
        if secant.dot(previous_secant) < 0.0 {
            return secant;
        }

        let correction = (secant - previous_secant) * (dt / (previous_dt + dt));
        if correction.length_sq() > secant.length_sq() {
            return secant;
        }
        secant + correction
    }

    fn record(&mut self, pos: Pos2, time: f64) {
        if time > self.latest.time {
            self.previous = Some(self.latest);
            self.latest = PointerSample { pos, time };
        }
    }
}

struct Grab {
    offset: Vec2,
    angle: f32,
    spin: f32,
    velocity: Vec2,
    pointer_history: PointerHistory,
}

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

struct AngularStep {
    dt: f32,
    half_decay: f32,
    half_quadratic_loss: f32,
}

impl AngularStep {
    fn new(dt: f32) -> Self {
        let half_decay = (-HELD_LINEAR_DRAG * dt * 0.5).exp();
        Self {
            dt,
            half_decay,
            half_quadratic_loss: HELD_QUADRATIC_DRAG * (1.0 - half_decay) / HELD_LINEAR_DRAG,
        }
    }

    fn advance(&self, angle: &mut f32, spin: &mut f32, offset: Vec2, acceleration: Vec2) {
        let half_drag =
            |spin: f32| spin * self.half_decay / (1.0 + spin.abs() * self.half_quadratic_loss);
        let torque_per_inertia = |angle| cross(Rot2::from_angle(angle) * -offset, acceleration);
        *spin = half_drag(*spin) + torque_per_inertia(*angle) * self.dt * 0.5;
        *angle += *spin * self.dt;
        *spin = half_drag(*spin + torque_per_inertia(*angle) * self.dt * 0.5);
    }
}

impl Grab {
    fn new(pointer: Pos2, center: Pos2, now: f64) -> Self {
        Self {
            offset: pointer - center,
            angle: 0.0,
            spin: 0.0,
            velocity: Vec2::ZERO,
            pointer_history: PointerHistory::new(pointer, now),
        }
    }

    fn catch(pointer: Pos2, velocity: Vec2, motion: Motion, size: Vec2, now: f64) -> Self {
        let mut grab = Self::new(pointer, motion.pose.center, now);
        let arm = motion.pose.center - pointer;
        let center_inertia = center_inertia_per_mass(size);

        grab.spin = (center_inertia * motion.spin + cross(arm, motion.velocity - velocity))
            / (center_inertia + arm.length_sq());
        grab.offset = motion.pose.local(pointer);
        grab.angle = motion.pose.angle;
        grab.velocity = velocity;
        grab
    }

    fn follow(&mut self, pointer: Pos2, size: Vec2, now: f64) -> Motion {
        let last = self.pointer_history.latest;
        let elapsed = (now - last.time).max(0.0) as f32;
        if elapsed > 0.0 {
            let interrupted = elapsed > MAX_POINTER_INTERVAL;
            let velocity = self.pointer_history.velocity_at(pointer, now);
            let secant = (pointer - last.pos) / elapsed;

            let (start_delta, end_delta) = if interrupted {
                (Vec2::ZERO, Vec2::ZERO)
            } else {
                (secant - self.velocity, velocity - secant)
            };
            self.pointer_history.record(pointer, now);
            self.velocity = velocity;

            let inertia = center_inertia_per_mass(size) + self.offset.length_sq();
            let duration = elapsed.min(MAX_HELD_CATCH_UP);
            let steps = ((duration / HELD_PHYSICS_STEP).ceil() as usize).min(MAX_HELD_STEPS);
            let angular_step = AngularStep::new(duration / steps as f32);
            for step in 0..steps {
                let phase = (step as f32 + 0.5) / steps as f32;
                let pin_acceleration =
                    (start_delta * (4.0 - 6.0 * phase) + end_delta * (6.0 * phase - 2.0)) / elapsed;
                let acceleration = (vec2(0.0, GRAVITY) - pin_acceleration) / inertia;
                angular_step.advance(&mut self.angle, &mut self.spin, self.offset, acceleration);
            }
        }

        let arm = Rot2::from_angle(self.angle) * -self.offset;
        Motion {
            pose: Pose {
                center: pointer + arm,
                angle: self.angle,
            },
            velocity: self.velocity + vec2(-arm.y, arm.x) * self.spin,
            spin: self.spin,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotPhase {
    WaitingForBump,
    BumpSpring,
    Falling,
}

#[derive(Clone, Copy)]
struct SlotMotion {
    y: f32,
    vy: f32,
    phase: SlotPhase,
    last_time: f64,
}

impl SlotMotion {
    fn bump(&mut self, incoming_vy: f32) {
        self.phase = SlotPhase::BumpSpring;
        self.vy = incoming_vy.min(BUMP_LAUNCH_VY).clamp(-1150.0, -760.0);
    }

    fn step(&mut self, target_y: f32, dt: f32) -> bool {
        match self.phase {
            SlotPhase::WaitingForBump => true,
            SlotPhase::Falling => {
                if self.y >= target_y {
                    self.y = target_y;
                    self.vy = 0.0;
                    return false;
                }
                self.vy += GRAVITY * dt;
                self.y += self.vy * dt;
                if self.y >= target_y {
                    self.y = target_y;
                    if self.vy > 80.0 {
                        self.vy = -(self.vy * 0.24).min(220.0);
                        self.phase = SlotPhase::BumpSpring;
                        return true;
                    }
                    self.vy = 0.0;
                    return false;
                }
                true
            }
            SlotPhase::BumpSpring => {
                let ay = -SLOT_OMEGA * SLOT_OMEGA * (self.y - target_y)
                    - 2.0 * SLOT_ZETA * SLOT_OMEGA * self.vy;
                self.vy += ay * dt;
                self.y += self.vy * dt;
                let settled = (self.y - target_y).abs() <= 0.4 && self.vy.abs() <= 8.0;
                !settled
            }
        }
    }
}

struct Spring {
    started: f64,
    displacement: Vec2,
    angle: f32,
    velocity: Vec2,
    spin: f32,
}

impl Spring {
    fn new(rest: Pos2, motion: Motion, now: f64) -> Self {
        Self {
            started: now,
            displacement: motion.pose.center - rest,
            angle: (motion.pose.angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI,
            velocity: motion.velocity,
            spin: motion.spin,
        }
    }

    fn pose(&self, rest: Pos2, now: f64) -> Option<Pose> {
        let elapsed = (now - self.started).max(0.0) as f32;

        let (x, vx) = spring_axis(self.displacement.x, self.velocity.x, 18.0, elapsed);
        let (y, vy) = spring_axis(self.displacement.y, self.velocity.y, 18.0, elapsed);
        let (angle, spin) = spring_axis(self.angle, self.spin, 21.0, elapsed);
        let displacement = vec2(x, y);
        let settled = displacement.length() <= 0.8
            && vec2(vx, vy).length() <= 12.0
            && angle.abs() <= 0.01
            && spin.abs() <= 0.12;
        (!settled).then_some(Pose {
            center: rest + displacement,
            angle,
        })
    }
}

fn spring_axis(offset: f32, velocity: f32, frequency: f32, time: f32) -> (f32, f32) {
    let decay = (-frequency * time).exp();
    let rate = velocity + frequency * offset;
    (
        (offset + rate * time) * decay,
        (velocity - frequency * rate * time) * decay,
    )
}

struct Flight {
    notice_id: u64,
    started: f64,
    painted_at: f64,
    release: Pose,
    velocity: Vec2,
    spin: f32,
    rest: Rect,
    shapes: Vec<Shape>,
    pointer_history: PointerHistory,
    dismiss_shape: usize,
    dismiss_id: Id,
}

impl Flight {
    fn motion(&self, now: f64) -> Motion {
        let t = (now - self.started).max(0.0) as f32;
        Motion {
            pose: self.release,
            velocity: self.velocity,
            spin: self.spin,
        }
        .falling(t, GRAVITY)
    }
}

const EXIT_GRAVITY: f32 = 2200.0;
const PIN_TIME: f32 = 0.120;

enum ExitStart {
    Push(Motion),
    Pin { pose: Pose, offset: Vec2 },
}

impl ExitStart {
    fn timeout(pose: Pose, size: Vec2) -> Self {
        let signed = |low: f32, high: f32| {
            let magnitude = lerp(low..=high, fastrand::f32());
            if fastrand::bool() {
                magnitude
            } else {
                -magnitude
            }
        };
        let speed = lerp(120.0..=180.0, fastrand::f32());
        let direction = signed(8.0, 18.0).to_radians();
        let velocity = speed * vec2(direction.sin(), direction.cos());
        let arm = Rot2::from_angle(pose.angle) * vec2(size.x * signed(0.04, 0.08), 0.0);
        Self::Push(Motion {
            pose,
            velocity,
            spin: cross(arm, velocity) / center_inertia_per_mass(size),
        })
    }

    fn motion(&self, elapsed: f32, size: Vec2) -> Motion {
        let gravity = vec2(0.0, EXIT_GRAVITY);
        let (release, t) = match *self {
            Self::Push(motion) => (motion, elapsed),
            Self::Pin { pose, offset } => {
                let t = elapsed.min(PIN_TIME);
                let initial_arm = Rot2::from_angle(pose.angle) * -offset;
                let pin = pose.center - initial_arm;

                let acceleration = cross(initial_arm, gravity)
                    / (center_inertia_per_mass(size) + offset.length_sq());
                let spin = acceleration * t;
                let angle = pose.angle + 0.5 * spin * t;
                let arm = Rot2::from_angle(angle) * -offset;
                (
                    Motion {
                        pose: Pose {
                            center: pin + arm,
                            angle,
                        },
                        velocity: vec2(-arm.y, arm.x) * spin,
                        spin,
                    },
                    elapsed - t,
                )
            }
        };
        release.falling(t, EXIT_GRAVITY)
    }
}

struct BannerExit {
    started: f64,
    start: ExitStart,
    rest: Rect,
    shapes: Vec<Shape>,
}

#[derive(Clone, Copy)]
struct MovingControls {
    pose: Pose,

    action: Option<Rect>,
    dismiss: Rect,
}

impl MovingControls {
    fn hit(self, pointer: Pos2, id: u64) -> Option<NotificationEvent> {
        let local = self.pose.local(pointer).to_pos2();
        if self.dismiss.contains(local) {
            Some(NotificationEvent::Dismissed(id))
        } else {
            self.action
                .filter(|rect| rect.contains(local))
                .map(|_| NotificationEvent::Action(id))
        }
    }
}

#[derive(Default)]
pub(in crate::ui) struct NotificationBanner {
    shown: Option<u64>,
    grab: Option<Grab>,
    spring: Option<Spring>,
    flight: Option<Flight>,
    exit: Option<BannerExit>,
    caught: bool,
    moving_controls: Option<MovingControls>,
    pressed_control: Option<NotificationEvent>,
    last_rest_y: Option<f32>,
    slot_motion: Option<SlotMotion>,
}

impl NotificationBanner {
    pub(in crate::ui) fn clear_exit(&mut self) {
        self.exit = None;
    }

    fn begin_exit(&mut self, ctx: &Context, start: ExitStart, rest: Rect, shapes: Vec<Shape>) {
        *self = Self {
            exit: Some(BannerExit {
                started: ctx.input(|i| i.time),
                start,
                rest,
                shapes,
            }),
            ..Self::default()
        };
        ctx.request_repaint();
    }

    pub(in crate::ui) fn active_notice(&self) -> Option<u64> {
        if let Some(flight) = &self.flight {
            Some(flight.notice_id)
        } else if self.caught || self.pressed_control.is_some() {
            self.shown
        } else {
            None
        }
    }

    pub(in crate::ui) fn moving_notice(&self) -> Option<u64> {
        if self.spring.is_some() {
            self.shown
        } else {
            self.active_notice()
        }
    }

    pub(in crate::ui) fn catch_flight(&mut self, ctx: &Context, eligible: bool) -> bool {
        if !eligible {
            return false;
        }
        if self.caught || self.pressed_control.is_some() {
            return true;
        }
        let (press, pointer, now) = ctx.input(|input| {
            let press = input
                .pointer
                .button_pressed(PointerButton::Primary)
                .then(|| input.pointer.press_origin())
                .flatten();
            (press, input.pointer.hover_pos(), input.time)
        });
        let press = press.filter(|point| ctx.content_rect().contains(*point));
        if let (Some(point), Some(controls), Some(id)) =
            (press, self.moving_controls, self.moving_notice())
            && let Some(event) = controls.hit(point, id)
        {
            self.pressed_control = Some(event);
            self.flight = None;
            self.spring = None;
            ctx.request_repaint();
            return true;
        }
        let Some(flight) = self.flight.as_mut() else {
            return false;
        };
        if let Some(point) = press {
            let motion = flight.motion(flight.painted_at);
            let size = flight.rest.size();
            if motion.pose.contains(size, point) {
                let velocity = flight.pointer_history.velocity_at(point, now);
                self.grab = Some(Grab::catch(point, velocity, motion, size, now));
                self.flight = None;
                self.caught = true;
                ctx.request_repaint();
                return true;
            }
        }
        if let Some(pointer) = pointer {
            flight.pointer_history.record(pointer, now);
        }
        false
    }

    #[cfg(test)]
    pub(in crate::ui) fn show(
        &mut self,
        ctx: &Context,
        id: Id,
        bottom_edge: f32,
        notice: Option<(&mut Notification, Option<&str>)>,
    ) -> Option<NotificationEvent> {
        let (event, _) = self.show_slot(
            ctx,
            id,
            bottom_edge - HEIGHT - BOTTOM_MARGIN,
            notice,
            true,
            false,
        );
        event
    }

    fn show_slot(
        &mut self,
        ctx: &Context,
        id: Id,
        origin_y: f32,
        notice: Option<(&mut Notification, Option<&str>)>,
        allow_timer: bool,
        behind_modal: bool,
    ) -> (Option<NotificationEvent>, bool) {
        let screen = ctx.content_rect();
        let now = ctx.input(|input| input.time);
        if let Some(exit) = &self.exit {
            let elapsed = (now - exit.started).max(0.0) as f32;
            let pose = exit.start.motion(elapsed, exit.rest.size()).pose;
            if !crate::ui::motion::reduced(ctx)
                && pose.visible_or_falling_into(exit.rest.size(), screen)
            {
                paint_card(
                    ctx,
                    LayerId::new(Order::Foreground, id.with("exit")),
                    exit.rest.center(),
                    pose,
                    &exit.shapes,
                    None,
                );
                ctx.request_repaint();
                return (None, false);
            }
            self.exit = None;
        }
        let next_id = notice.as_ref().map(|(notice, _)| notice.id);
        if self.flight.is_some() {
            return (self.paint_flight(ctx, id, screen, now, next_id), true);
        }
        if self.shown != next_id {
            *self = Self {
                shown: next_id,
                ..Default::default()
            };
        }
        let Some((notice, label)) = notice else {
            return (None, false);
        };
        notice.pause(now);
        let expired = !behind_modal && notice.expired();
        if expired && crate::ui::motion::reduced(ctx) {
            *self = Self::default();
            ctx.request_repaint();
            return (Some(NotificationEvent::Dismissed(notice.id)), false);
        }
        let gutter = f32::from(CONTAINER_PADDING);
        let width = (screen.width() - gutter * 2.0).clamp(1.0, MAX_WIDTH);
        let render_y = self.slot_motion.map_or(origin_y, |motion| motion.y);
        let origin = pos2(screen.left() + gutter, render_y);
        let rest_center = pos2(screen.left() + gutter + width * 0.5, origin_y + HEIGHT * 0.5);
        self.last_rest_y = Some(origin_y);
        let moving = self.grab.is_some() || self.spring.is_some() || self.pressed_control.is_some();
        let (fill, border, action_kind) = if notice.error {
            (ERROR_FILL, RED, ButtonKind::Secondary)
        } else {
            (SELECTION, ACCENT, ButtonKind::Primary)
        };
        let order = if behind_modal {
            Order::Middle
        } else {
            Order::Foreground
        };
        let area = Area::new(id)
            .order(order)
            .fixed_pos(origin)
            .interactable(!moving && !expired && !behind_modal)
            .constrain(false)
            .default_size(vec2(width, HEIGHT))
            .sizing_pass(false)
            .fade_in(false)
            .show(ctx, |ui| {
                if moving || expired || behind_modal {
                    ui.visuals_mut().disabled_alpha = 1.0;
                    ui.disable();
                }
                ui.set_min_size(vec2(width, HEIGHT));
                let rect = Rect::from_min_size(ui.min_rect().min, vec2(width, HEIGHT));
                let start = crate::ui::transition::paint_index(ui);
                ui.painter().rect(
                    rect,
                    PANEL_RADIUS,
                    fill,
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
                let content = rect.shrink2(vec2(16.0, 12.0));
                let button_width = label.map_or(0.0, |label| {
                    ui.painter()
                        .layout_no_wrap(label.into(), FontId::proportional(15.0), INK)
                        .size()
                        .x
                        + 32.0
                });
                let drag = if !moving && !behind_modal && !crate::ui::motion::reduced(ctx) {
                    ui.interact(rect, ui.scope_id().with((notice.id, "grab")), Sense::drag())
                        .on_hover_cursor(CursorIcon::Grab)
                } else {
                    ui.interact(
                        rect,
                        ui.scope_id().with((notice.id, "grab")),
                        Sense::hover(),
                    )
                };
                let text_width = (content.width()
                    - 40.0
                    - button_width
                    - if label.is_some() { 12.0 } else { 0.0 })
                .max(1.0);
                let mut job = text::LayoutJob::simple(
                    notice.message.clone(),
                    FontId::proportional(15.0),
                    INK,
                    text_width,
                );
                job.wrap.max_rows = 2;
                let galley = balanced_text(ui, job);
                let text_pos = pos2(content.left(), content.center().y - galley.size().y / 2.0);
                let text_rect = Rect::from_min_size(text_pos, vec2(text_width, galley.size().y));
                let message = ui.interact(
                    text_rect,
                    ui.scope_id().with((notice.id, "message")),
                    Sense::hover(),
                );
                message.widget_info(|| WidgetInfo::labeled(Role::Label, true, &notice.message));
                if galley.elided {
                    message.on_hover_text(&notice.message);
                }
                ui.painter().galley(text_pos, galley, INK);
                let dismiss_rect = Rect::from_center_size(
                    pos2(content.right() - 14.0, rect.center().y),
                    vec2(28.0, super::ACTION_HEIGHT),
                );
                let dismiss = ui.interact(
                    dismiss_rect,
                    ui.scope_id().with((notice.id, "dismiss")),
                    Sense::click(),
                );
                let dismiss = if ui.is_enabled() {
                    dismiss.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    dismiss
                };
                let moving_hover = self.moving_controls.is_some_and(|controls| {
                    ctx.input(|i| i.pointer.hover_pos())
                        .and_then(|p| controls.hit(p, notice.id))
                        == Some(NotificationEvent::Dismissed(notice.id))
                });
                let ink = crate::ui::motion::icon_colour(
                    ctx,
                    dismiss.id,
                    dismiss.hovered() || dismiss.has_focus() || moving_hover,
                );
                let dismiss_shape = crate::ui::transition::paint_index(ui) - start;
                ui.painter().add(super::icons::build_shape(
                    super::Icon::Dismiss,
                    dismiss_rect.center(),
                    1.2,
                    super::IconWeight::Regular,
                    ink,
                ));
                dismiss.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Dismiss"));
                let button = label.map(|label| {
                    let button_rect = Rect::from_min_size(
                        pos2(
                            dismiss_rect.left() - 8.0 - button_width,
                            rect.center().y - super::ACTION_HEIGHT / 2.0,
                        ),
                        vec2(button_width, super::ACTION_HEIGHT),
                    );
                    ui.scope_builder(
                        UiBuilder::new().id_salt(notice.id).max_rect(button_rect),
                        |ui| {
                            ui.visuals_mut().disabled_alpha = 1.0;
                            action(ui, label, action_kind)
                        },
                    )
                    .inner
                });
                let end = crate::ui::transition::paint_index(ui);
                (
                    rect,
                    ui.layer_id(),
                    start,
                    end,
                    dismiss,
                    dismiss_shape,
                    drag,
                    button,
                )
            });
        let (rect, layer, start, end, dismiss, dismiss_shape, drag, button) = area.inner;
        if behind_modal {
            return (None, true);
        }
        let controls_at = |pose| MovingControls {
            pose,
            action: button
                .as_ref()
                .map(|b| b.rect.translate(-rect.center().to_vec2())),
            dismiss: dismiss.rect.translate(-rect.center().to_vec2()),
        };
        if let (Some(event), Some(controls)) = (self.pressed_control, self.moving_controls) {
            let shapes = take_shapes(ctx, layer, start, end);
            paint_card(
                ctx,
                layer,
                rect.center(),
                controls.pose,
                &shapes,
                Some(start),
            );
            let released = ctx.input(|i| !i.pointer.primary_down());
            if released {
                self.pressed_control = None;
                let hit = ctx.input(|i| {
                    i.pointer
                        .interact_pos()
                        .and_then(|p| controls.hit(p, notice.id))
                });
                if hit == Some(event)
                    && ctx.input(|i| i.pointer.button_released(PointerButton::Primary))
                {
                    if matches!(event, NotificationEvent::Dismissed(_))
                        && !crate::ui::motion::reduced(ctx)
                    {
                        self.begin_exit(
                            ctx,
                            ExitStart::Pin {
                                pose: controls.pose,
                                offset: controls.dismiss.center().to_vec2(),
                            },
                            rect,
                            shapes,
                        );
                    } else {
                        *self = Self::default();
                    }
                    return (Some(event), false);
                }
                self.spring = Some(Spring::new(
                    rect.center(),
                    Motion {
                        pose: controls.pose,
                        velocity: Vec2::ZERO,
                        spin: 0.0,
                    },
                    now,
                ));
            }
            ctx.request_repaint();
            return (None, true);
        }
        let (pressed, pointer, hover) = ctx.input(|input| {
            (
                input.pointer.press_origin(),
                input.pointer.interact_pos(),
                input.pointer.hover_pos(),
            )
        });
        if self.grab.is_none()
            && drag.drag_started_by(PointerButton::Primary)
            && let Some(origin) = pressed
            && !dismiss.rect.contains(origin)
            && !button.as_ref().is_some_and(|b| b.rect.contains(origin))
        {
            self.slot_motion = None;
            self.grab = Some(Grab::new(origin, rect.center(), now));
        }
        let hovered = hover.is_some_and(|pos| rect.contains(pos));
        let focused = dismiss.has_focus() || button.as_ref().is_some_and(Response::has_focus);
        let clicked = button.as_ref().is_some_and(Response::clicked);
        let paused = hovered || focused || self.grab.is_some() || self.spring.is_some();
        if expired || dismiss.clicked() {
            if crate::ui::motion::reduced(ctx) {
                *self = Self::default();
            } else {
                let pose = Pose {
                    center: rect.center(),
                    angle: 0.0,
                };
                let exit = if expired {
                    ExitStart::timeout(pose, rect.size())
                } else {
                    ExitStart::Pin {
                        pose,
                        offset: dismiss.rect.center() - rect.center(),
                    }
                };
                let shapes = take_shapes(ctx, layer, start, end);
                paint_card(ctx, layer, rect.center(), pose, &shapes, Some(start));
                self.begin_exit(ctx, exit, rect, shapes);
            }
            return (Some(NotificationEvent::Dismissed(notice.id)), false);
        }
        if clicked {
            *self = Self::default();
            return (Some(NotificationEvent::Action(notice.id)), false);
        }
        if allow_timer
            && let Some(remaining) = notice.remaining
            && !paused
        {
            notice.running_since = Some(now);
            ctx.request_repaint_after(Duration::from_secs_f64(remaining));
        }

        if let Some(grab) = &mut self.grab {
            let (release, down) = ctx.input(|input| {
                let release = input.raw.events.iter().find_map(|event| match event {
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        ..
                    } => Some(*pos),
                    _ => None,
                });
                (release, input.pointer.primary_down())
            });
            let pointer = release
                .or(pointer)
                .unwrap_or(grab.pointer_history.latest.pos);
            let motion = grab.follow(pointer, rect.size(), now);
            let released = release.is_some() || !down;
            let shapes = take_shapes(ctx, layer, start, end);
            self.moving_controls = Some(controls_at(motion.pose));
            paint_card(ctx, layer, rect.center(), motion.pose, &shapes, Some(start));
            ctx.request_repaint();
            if released {
                self.caught = false;
                if release.is_some() && motion.should_fling(rect.size()) {
                    self.flight = Some(Flight {
                        notice_id: notice.id,
                        started: now,
                        painted_at: now,
                        release: motion.pose,
                        velocity: motion.velocity,
                        spin: motion.spin,
                        rest: rect,
                        shapes,
                        pointer_history: grab.pointer_history,
                        dismiss_shape,
                        dismiss_id: dismiss.id,
                    });
                    self.grab = None;
                    return (None, true);
                }
                self.spring = Some(Spring::new(rest_center, motion, now));
                self.grab = None;
            } else {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
        } else if let Some(spring) = &self.spring {
            if let Some(pose) = spring.pose(rest_center, now) {
                let shapes = take_shapes(ctx, layer, start, end);
                self.moving_controls = Some(controls_at(pose));
                paint_card(ctx, layer, rect.center(), pose, &shapes, Some(start));
                ctx.request_repaint();
            } else {
                self.spring = None;
                self.moving_controls = None;
                ctx.request_repaint();
            }
        } else if self.slot_motion.is_some() {
            ctx.request_repaint();
        }
        (None, paused)
    }

    fn paint_flight(
        &mut self,
        ctx: &Context,
        id: Id,
        screen: Rect,
        now: f64,
        eligible: Option<u64>,
    ) -> Option<NotificationEvent> {
        let flight = self.flight.as_mut()?;
        let pose = flight.motion(now).pose;
        let size = flight.rest.size();
        if !pose.intersects(size, screen) {
            let notice_id = flight.notice_id;
            self.flight = None;
            self.moving_controls = None;
            ctx.request_repaint();
            return Some(NotificationEvent::Dismissed(notice_id));
        }
        if eligible == Some(flight.notice_id)
            && ctx
                .input(|input| input.pointer.hover_pos())
                .is_some_and(|pointer| pose.contains(size, pointer))
        {
            ctx.set_cursor_icon(CursorIcon::Grab);
        }
        let layer = LayerId::new(Order::Foreground, id.with("flight"));
        if let Some(controls) = &mut self.moving_controls {
            controls.pose = pose;
            let highlighted = eligible == Some(flight.notice_id)
                && ctx
                    .input(|i| i.pointer.hover_pos())
                    .and_then(|p| controls.hit(p, flight.notice_id))
                    == Some(NotificationEvent::Dismissed(flight.notice_id));
            if let Some(shape) = flight.shapes.get_mut(flight.dismiss_shape) {
                super::icons::recolor_shape(
                    shape,
                    crate::ui::motion::icon_colour(ctx, flight.dismiss_id, highlighted),
                );
            }
        }
        paint_card(ctx, layer, flight.rest.center(), pose, &flight.shapes, None);
        flight.painted_at = now;
        ctx.request_repaint();
        None
    }
}

#[derive(Default)]
pub(in crate::ui) struct NotificationStack {
    cards: BTreeMap<u64, NotificationBanner>,
    exits: Vec<BannerExit>,
    last_bottom_edge: Option<f32>,
}

impl NotificationStack {
    pub(in crate::ui) fn pause_motion(&mut self) {
        self.exits.clear();
        for card in self.cards.values_mut() {
            card.clear_exit();
            card.slot_motion = None;
            card.grab = None;
            card.spring = None;
            card.flight = None;
            card.caught = false;
            card.moving_controls = None;
            card.pressed_control = None;
        }
    }

    pub(in crate::ui) fn catch_flight(
        &mut self,
        ctx: &Context,
        eligible: impl Fn(u64) -> bool,
    ) -> bool {
        let mut caught = false;
        for (&id, card) in self.cards.iter_mut().rev() {
            if !caught && card.moving_notice() == Some(id) && eligible(id) {
                caught = card.catch_flight(ctx, true);
            }
        }
        caught
    }

    pub(in crate::ui) fn show(
        &mut self,
        ctx: &Context,
        id: Id,
        bottom_edge: f32,
        behind_modal: bool,
        notices: &mut [(&mut Notification, Option<&str>)],
    ) -> Vec<NotificationEvent> {
        if behind_modal {
            self.pause_motion();
        }
        let screen = ctx.content_rect();
        let now = ctx.input(|input| input.time);
        let reduced = crate::ui::motion::reduced(ctx);
        let mut exit_index = 0usize;
        self.exits.retain(|exit| {
            let elapsed = (now - exit.started).max(0.0) as f32;
            let pose = exit.start.motion(elapsed, exit.rest.size()).pose;
            let keep = !reduced && pose.visible_or_falling_into(exit.rest.size(), screen);
            if keep {
                paint_card(
                    ctx,
                    LayerId::new(Order::Foreground, id.with(("exit", exit_index))),
                    exit.rest.center(),
                    pose,
                    &exit.shapes,
                    None,
                );
                exit_index += 1;
            }
            keep
        });
        if !self.exits.is_empty() {
            ctx.request_repaint();
        }

        let live_ids: Vec<u64> = notices.iter().map(|(n, _)| n.id).collect();
        self.cards.retain(|card_id, _| live_ids.contains(card_id));

        if let Some(prev_bottom) = self.last_bottom_edge {
            let delta_y = bottom_edge - prev_bottom;
            if delta_y.abs() > 0.0 {
                for card in self.cards.values_mut() {
                    if let Some(rest_y) = &mut card.last_rest_y {
                        *rest_y += delta_y;
                    }
                    if let Some(motion) = &mut card.slot_motion {
                        motion.y += delta_y;
                    }
                }
            }
        }
        self.last_bottom_edge = Some(bottom_edge);

        let oldest_expiring_id = notices
            .iter()
            .find(|(n, _)| !n.error && n.remaining.is_some())
            .map(|(n, _)| n.id);
        for (notice, _) in notices.iter_mut() {
            if !notice.error
                && notice.remaining.is_some()
                && Some(notice.id) != oldest_expiring_id
            {
                notice.mark_queued();
                notice.pause(now);
            }
        }

        let count = notices.len();
        let targets: Vec<f32> = (0..count)
            .map(|index| {
                let slot_from_bottom = count - 1 - index;
                bottom_edge
                    - BOTTOM_MARGIN
                    - HEIGHT
                    - (slot_from_bottom as f32) * (HEIGHT + STACK_GAP)
            })
            .collect();
        let had_existing = notices
            .iter()
            .any(|(n, _)| self.cards.get(&n.id).is_some_and(|c| c.last_rest_y.is_some()));

        let mut burst_pos = 0usize;
        for (index, &notice_id) in live_ids.iter().enumerate() {
            let target_y = targets[index];
            let card = self.cards.entry(notice_id).or_default();
            card.shown = Some(notice_id);
            let manual_motion = card.grab.is_some()
                || card.flight.is_some()
                || card.spring.is_some()
                || card.pressed_control.is_some();
            if reduced || manual_motion || behind_modal {
                card.slot_motion = None;
                card.last_rest_y = Some(target_y);
            } else if let Some(prev_y) = card.last_rest_y {
                if (prev_y - target_y).abs() > 0.5 {
                    let prev_motion = card.slot_motion;
                    let (y, vy, last_time) =
                        prev_motion.map_or((prev_y, 0.0, now), |m| (m.y, m.vy, m.last_time));
                    if target_y > prev_y && y >= target_y - 0.5 {
                        card.slot_motion = None;
                    } else {
                        let already_rising = prev_motion
                            .is_some_and(|m| m.phase == SlotPhase::BumpSpring && m.vy < 0.0);
                        let phase = if target_y < prev_y {
                            if already_rising || index + 1 >= count {
                                SlotPhase::BumpSpring
                            } else {
                                SlotPhase::WaitingForBump
                            }
                        } else {
                            SlotPhase::Falling
                        };
                        let mut motion = SlotMotion {
                            y,
                            vy: if phase == SlotPhase::Falling {
                                vy.max(0.0)
                            } else {
                                vy
                            },
                            phase,
                            last_time,
                        };
                        if phase == SlotPhase::BumpSpring && !already_rising {
                            motion.bump(BUMP_LAUNCH_VY);
                        }
                        card.slot_motion = Some(motion);
                    }
                }
                card.last_rest_y = Some(target_y);
            } else {
                let (start_y, start_vy) = if had_existing && index > 0 {
                    let y = bottom_edge - BOTTOM_MARGIN + STACK_GAP + BUMP_ENTRY_GAP
                        + (burst_pos as f32) * (HEIGHT + STACK_GAP);
                    burst_pos += 1;
                    (y, BUMP_ENTRY_VY)
                } else {
                    (target_y + SOLO_ENTRY_OFFSET, SOLO_ENTRY_VY)
                };
                card.slot_motion = Some(SlotMotion {
                    y: start_y,
                    vy: start_vy,
                    phase: SlotPhase::BumpSpring,
                    last_time: now,
                });
                card.last_rest_y = Some(target_y);
            }
        }

        if !reduced && !behind_modal && count > 0 {
            let card_dts: Vec<f32> = live_ids
                .iter()
                .map(|notice_id| {
                    self.cards
                        .get(notice_id)
                        .and_then(|c| c.slot_motion)
                        .map_or(0.0, |m| ((now - m.last_time).max(0.0) as f32).min(SLOT_MAX_DT))
                })
                .collect();
            let max_dt = card_dts.iter().copied().fold(0.0f32, f32::max);
            let steps = if max_dt > 0.0 {
                ((max_dt / SLOT_PHYSICS_STEP).ceil() as usize).clamp(1, 128)
            } else {
                0
            };
            for _ in 0..steps {
                for index in (0..count).rev() {
                    let notice_id = live_ids[index];
                    let target_y = targets[index];
                    let step_dt = card_dts[index] / steps as f32;
                    if step_dt > 0.0
                        && let Some(card) = self.cards.get_mut(&notice_id)
                        && let Some(mut motion) = card.slot_motion
                    {
                        if motion.step(target_y, step_dt) {
                            card.slot_motion = Some(motion);
                        } else {
                            card.slot_motion = None;
                        }
                    }
                    if index > 0 && step_dt > 0.0 {
                        let lower = self.cards.get(&notice_id);
                        let lower_y = lower
                            .and_then(|c| c.slot_motion.map(|m| m.y))
                            .unwrap_or(target_y);
                        let lower_vy = lower
                            .and_then(|c| c.slot_motion.map(|m| m.vy))
                            .unwrap_or(0.0);
                        let above_id = live_ids[index - 1];
                        if let Some(above_card) = self.cards.get_mut(&above_id)
                            && let Some(above) = &mut above_card.slot_motion
                        {
                            let gap = lower_y - above.y;
                            if above.phase == SlotPhase::WaitingForBump
                                && gap <= HEIGHT + STACK_GAP + 0.5
                            {
                                above.bump(lower_vy);
                            } else if above.phase == SlotPhase::BumpSpring
                                && gap < HEIGHT + STACK_GAP
                                && lower_vy < above.vy
                            {
                                above.vy = above.vy.min((lower_vy * 0.85).max(-1150.0));
                            }
                        }
                    }
                }
            }
            for &notice_id in &live_ids {
                if let Some(card) = self.cards.get_mut(&notice_id)
                    && let Some(motion) = &mut card.slot_motion
                {
                    motion.last_time = now;
                }
            }
            for index in (0..count).rev() {
                let notice_id = live_ids[index];
                let lower_settled = index + 1 >= count
                    || self
                        .cards
                        .get(&live_ids[index + 1])
                        .is_none_or(|c| c.slot_motion.is_none());
                if lower_settled
                    && let Some(card) = self.cards.get_mut(&notice_id)
                    && let Some(motion) = &mut card.slot_motion
                    && motion.phase == SlotPhase::WaitingForBump
                {
                    motion.bump(BUMP_LAUNCH_VY);
                }
            }
        }

        let mut events = Vec::new();
        let mut any_paused = false;
        for (index, (notice, label)) in notices.iter_mut().enumerate() {
            let notice_id = notice.id;
            let origin_y = targets[index];
            let card = self.cards.entry(notice_id).or_default();
            card.shown = Some(notice_id);
            let (event, paused) = card.show_slot(
                ctx,
                id.with(notice_id),
                origin_y,
                Some((*notice, *label)),
                false,
                behind_modal,
            );
            any_paused |= paused;
            if let Some(event) = event {
                if let Some(exit) = card.exit.take() {
                    self.exits.push(exit);
                }
                self.cards.remove(&notice_id);
                events.push(event);
            }
        }

        if !any_paused && !behind_modal {
            for (notice, _) in notices.iter_mut() {
                if Some(notice.id) == oldest_expiring_id
                    && !events.iter().any(|e| match *e {
                        NotificationEvent::Action(eid) | NotificationEvent::Dismissed(eid) => {
                            eid == notice.id
                        }
                    })
                    && let Some(remaining) = notice.remaining
                    && !notice.expired()
                {
                    notice.running_since = Some(now);
                    ctx.request_repaint_after(Duration::from_secs_f64(remaining));
                    break;
                }
            }
        }

        events
    }
}

fn take_shapes(ctx: &Context, layer: LayerId, start: usize, end: usize) -> Vec<Shape> {
    let mut shapes = ctx.graphics_mut(|graphics| {
        let Some(list) = graphics.get_mut(layer) else {
            return Vec::new();
        };
        let mut shapes = Vec::new();
        for index in start..end {
            list.mutate_shape(layers::ShapeIdx(index), |entry| {
                shapes.push(std::mem::replace(&mut entry.shape, Shape::Noop));
            });
        }
        shapes
    });

    for shape in &mut shapes {
        continuous_corners(shape);
    }
    shapes
}

fn paint_card(
    ctx: &Context,
    layer: LayerId,
    center: Pos2,
    pose: Pose,
    shapes: &[Shape],
    start: Option<usize>,
) {
    let painter = ctx.layer_painter(layer).with_clip_rect(ctx.content_rect());
    let rotation = Rot2::from_angle(pose.angle);
    for (index, shape) in shapes.iter().enumerate() {
        let mut shape = shape.clone();
        rotate_shape(&mut shape, center, pose, rotation);
        if let Some(start) = start {
            painter.set(layers::ShapeIdx(start + index), shape);
        } else {
            painter.add(shape);
        }
    }
}

fn rotate_shape(shape: &mut Shape, center: Pos2, pose: Pose, rotation: Rot2) {
    let point = |pos| pose.center + rotation * (pos - center);
    match shape {
        Shape::Vec(shapes) => shapes
            .iter_mut()
            .for_each(|shape| rotate_shape(shape, center, pose, rotation)),
        Shape::Path(path) => path.points.iter_mut().for_each(|pos| *pos = point(*pos)),
        Shape::Rect(rect) => {
            rect.rect = Rect::from_center_size(point(rect.rect.center()), rect.rect.size());
            rect.angle += pose.angle;
        }
        Shape::Text(text) => {
            text.pos = point(text.pos);
            text.angle += pose.angle;
        }
        Shape::LineSegment { points, .. } => points.iter_mut().for_each(|pos| *pos = point(*pos)),
        _ => shape.translate(pose.center - center),
    }
}

#[cfg(test)]
mod tests;
