//! Bottom-anchored notices with an optional action, error styling, and visible-time timeout.
use super::{ButtonKind, CONTAINER_PADDING, action, balanced_text};
use crate::ui::theme::{ACCENT, ERROR_FILL, INK, PANEL_RADIUS, RED, SELECTION, continuous_corners};
use eframe::egui::{emath::Rot2, *};
use std::time::Duration;

const HEIGHT: f32 = 66.0;
const MAX_WIDTH: f32 = 500.0;
const GRAVITY: f32 = 1900.0;
// Kinetic energy per unit mass, matching a straight throw at 420 points per second.
const FLING_ENERGY_PER_MASS: f32 = 0.5 * 420.0 * 420.0;
const HELD_PHYSICS_STEP: f32 = 1.0 / 240.0;
const MAX_POINTER_INTERVAL: f32 = 0.1;
const MAX_HELD_CATCH_UP: f32 = 0.5;
const MAX_HELD_STEPS: usize = 32;
const HELD_LINEAR_DRAG: f32 = 0.55;
const HELD_QUADRATIC_DRAG: f32 = 0.10;

pub(in crate::ui) struct Notification {
    pub(in crate::ui) id: u64,
    message: String,
    remaining: Option<f64>,
    running_since: Option<f64>,
    pub(in crate::ui) error: bool,
}

impl Notification {
    pub(in crate::ui) fn new(
        id: u64,
        message: impl Into<String>,
        lifetime: Option<Duration>,
    ) -> Self {
        Self {
            id,
            message: message.into(),
            remaining: lifetime.map(|time| time.as_secs_f64()),
            running_since: None,
            error: false,
        }
    }

    pub(in crate::ui) fn error(id: u64, message: impl Into<String>) -> Self {
        Self {
            id,
            message: message.into(),
            remaining: None,
            running_since: None,
            error: true,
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
    // Moment of inertia per unit mass of a uniform rectangle about its centre.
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
        // Along each edge normal, the projected intervals must overlap.
        axes.into_iter().all(|axis| {
            let separation = (screen.center() - self.center).dot(axis).abs();
            let window_extent = screen.size().dot(axis.abs()) * 0.5;
            let card_extent = size.dot((rotation.inverse() * axis).abs()) * 0.5;
            separation < window_extent + card_extent
        })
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

        // Differentiate the quadratic through the three most recent points.
        // Fall back to the sample slope when extrapolation would be too large.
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
        // Exact drag-only update for dω/dt = -aω - b|ω|ω.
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
        // The impulse at the grab point keeps angular momentum about that point.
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
            // A cubic matches both sampled positions and endpoint velocities.
            // After a long input gap, reattach to the pointer without inferring a throw.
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
        // Closed-form critically damped springs preserve the release velocities.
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
                // Approximate the short swing with its initial angular acceleration.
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
    // Button rectangles in banner-local coordinates, centred on the rotation pivot.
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

    /// Call before drawing the host controls. A caught banner owns the press
    /// through release, including if it was caught over another control.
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
            // Hold the painted pose until release so a moving target can be clicked.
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
            // Hit-test the pose the user could actually see when they clicked.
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

    /// `bottom_edge` is the screen coordinate of the host window's bottom edge.
    /// Pass no notice while the caller's modal owns interaction.
    pub(in crate::ui) fn show(
        &mut self,
        ctx: &Context,
        id: Id,
        bottom_edge: f32,
        notice: Option<(&mut Notification, Option<&str>)>,
    ) -> Option<NotificationEvent> {
        let screen = ctx.content_rect();
        let now = ctx.input(|input| input.time);
        if let Some(exit) = &self.exit {
            let elapsed = (now - exit.started).max(0.0) as f32;
            let pose = exit.start.motion(elapsed, exit.rest.size()).pose;
            if !crate::ui::motion::reduced(ctx) && pose.intersects(exit.rest.size(), screen) {
                paint_card(
                    ctx,
                    LayerId::new(Order::Foreground, id.with("exit")),
                    exit.rest.center(),
                    pose,
                    &exit.shapes,
                    None,
                );
                ctx.request_repaint();
                return None;
            }
            self.exit = None;
        }
        let next_id = notice.as_ref().map(|(notice, _)| notice.id);
        if self.flight.is_some() {
            return self.paint_flight(ctx, id, screen, now, next_id);
        }
        if self.shown != next_id {
            *self = Self {
                shown: next_id,
                ..Default::default()
            };
        }
        let (notice, label) = notice?;
        notice.pause(now);
        let expired = notice.expired();
        if expired && crate::ui::motion::reduced(ctx) {
            *self = Self::default();
            return Some(NotificationEvent::Dismissed(notice.id));
        }
        let gutter = f32::from(CONTAINER_PADDING);
        let width = (screen.width() - gutter * 2.0).clamp(1.0, MAX_WIDTH);
        let origin = pos2(screen.left() + gutter, bottom_edge - HEIGHT - 12.0);
        let moving = self.grab.is_some() || self.spring.is_some() || self.pressed_control.is_some();
        let (fill, border, action_kind) = if notice.error {
            (ERROR_FILL, RED, ButtonKind::Secondary)
        } else {
            (SELECTION, ACCENT, ButtonKind::Primary)
        };
        let area = Area::new(id)
            .order(Order::Foreground)
            .fixed_pos(origin)
            .interactable(!moving && !expired)
            .default_size(vec2(width, HEIGHT))
            .fade_in(false)
            .show(ctx, |ui| {
                if moving || expired {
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
                let drag = if !moving && !crate::ui::motion::reduced(ctx) {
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
                ui.painter().text(
                    dismiss_rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(24.0),
                    ink,
                );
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
                    return Some(event);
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
            return None;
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
            return Some(NotificationEvent::Dismissed(notice.id));
        }
        if clicked {
            *self = Self::default();
            return Some(NotificationEvent::Action(notice.id));
        }
        if let Some(remaining) = notice.remaining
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
                    return None;
                }
                self.spring = Some(Spring::new(rect.center(), motion, now));
                self.grab = None;
            } else {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
        } else if let Some(spring) = &self.spring {
            if let Some(pose) = spring.pose(rect.center(), now) {
                let shapes = take_shapes(ctx, layer, start, end);
                self.moving_controls = Some(controls_at(pose));
                paint_card(ctx, layer, rect.center(), pose, &shapes, Some(start));
                ctx.request_repaint();
            } else {
                self.spring = None;
                self.moving_controls = None;
                ctx.request_repaint();
            }
        }
        None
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
            if let Some(Shape::Text(glyph)) = flight.shapes.get_mut(flight.dismiss_shape) {
                glyph.override_text_color = Some(crate::ui::motion::icon_colour(
                    ctx,
                    flight.dismiss_id,
                    highlighted,
                ));
            }
        }
        paint_card(ctx, layer, flight.rest.center(), pose, &flight.shapes, None);
        flight.painted_at = now;
        ctx.request_repaint();
        None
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
    // Flight retains this geometry, so resolve the corners before applying any pose.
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
mod tests {
    use super::*;

    fn frame(
        ctx: &Context,
        banner: &mut NotificationBanner,
        notice: &mut Notification,
        time: f64,
        events: Vec<Event>,
        action: Option<&str>,
    ) -> Option<NotificationEvent> {
        let mut result = None;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                if banner.catch_flight(ctx, true) {
                    ui.disable();
                }
                result = banner.show(
                    ctx,
                    Id::unique("test_notification"),
                    580.0,
                    Some((notice, action)),
                );
            },
        );
        output.textures_delta.clear();
        result
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn automatic_exit_uses_a_bounded_independent_push() {
        fastrand::seed(317);
        let size = vec2(500.0, 66.0);
        let pose = Pose {
            center: pos2(275.0, 530.0),
            angle: 0.0,
        };
        let mut directions = [false; 4];
        for _ in 0..64 {
            let start = ExitStart::timeout(pose, size);
            let initial = start.motion(0.0, size);
            let v = initial.velocity;
            assert!((119.99..=180.01).contains(&v.length()));
            assert!((7.99..=18.01).contains(&v.x.abs().atan2(v.y).to_degrees()));
            let offset = initial.spin * center_inertia_per_mass(size) / v.y;
            assert!((0.0399..=0.0801).contains(&(offset.abs() / size.x)));
            directions[usize::from(v.x > 0.0) + 2 * usize::from(initial.spin > 0.0)] = true;
            assert!((start.motion(0.1, size).velocity.y - v.y - 220.0).abs() < 0.001);
        }
        assert_eq!(directions, [true; 4]);
    }

    #[test]
    fn clicking_dismiss_pins_the_glyph_then_releases_with_momentum() {
        for reduced in [false, true] {
            let ctx = Context::default();
            ctx.global_style_mut(|s| s.animation_time = if reduced { 0.0 } else { 0.09 });
            let mut banner = NotificationBanner::default();
            let mut notice = Notification::new(1, "Message", None);
            let pin = pos2(494.0, 535.0);
            frame(&ctx, &mut banner, &mut notice, 0.0, vec![], None);
            frame(
                &ctx,
                &mut banner,
                &mut notice,
                0.016,
                vec![Event::PointerMoved(pin)],
                None,
            );
            frame(
                &ctx,
                &mut banner,
                &mut notice,
                0.05,
                vec![Event::PointerMoved(pin), button(pin, true)],
                None,
            );
            assert_eq!(
                frame(
                    &ctx,
                    &mut banner,
                    &mut notice,
                    0.1,
                    vec![button(pin, false)],
                    None
                ),
                Some(NotificationEvent::Dismissed(1))
            );
            if reduced {
                assert!(banner.exit.is_none());
                continue;
            }
            let exit = banner.exit.unwrap();
            let size = exit.rest.size();
            let local = pin - exit.rest.center();
            for t in [0.0, 0.06, PIN_TIME] {
                let pose = exit.start.motion(t, size).pose;
                assert!((pose.center + Rot2::from_angle(pose.angle) * local).distance(pin) < 0.001);
            }
            let release = exit.start.motion(PIN_TIME, size);
            assert!(release.spin < 0.0 && release.velocity.y > 0.0);
            let dt = 0.001;
            let next = exit.start.motion(PIN_TIME + dt, size);
            assert!(
                next.pose
                    .center
                    .distance(release.pose.center + release.velocity * dt)
                    < 0.002
            );
            assert_eq!(release.spin, next.spin);
        }
    }

    #[test]
    fn hover_pauses_the_timeout_and_a_notice_can_omit_its_action() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Settings saved", Some(Duration::from_secs(8)));
        assert_eq!(
            frame(&ctx, &mut banner, &mut notice, 0.0, vec![], None),
            None
        );
        let hover = Event::PointerMoved(pos2(300.0, 530.0));
        assert_eq!(
            frame(&ctx, &mut banner, &mut notice, 0.1, vec![hover], None),
            None
        );
        assert_eq!(
            frame(&ctx, &mut banner, &mut notice, 20.0, vec![], None),
            None
        );
        let leave = Event::PointerMoved(pos2(40.0, 40.0));
        assert_eq!(
            frame(&ctx, &mut banner, &mut notice, 20.1, vec![leave], None),
            None
        );
        assert_eq!(
            frame(&ctx, &mut banner, &mut notice, 27.0, vec![], None),
            None
        );
        assert_eq!(
            frame(&ctx, &mut banner, &mut notice, 28.2, vec![], None),
            Some(NotificationEvent::Dismissed(1))
        );
    }

    #[test]
    fn gravity_rotates_an_off_centre_grab_without_moving_the_grab_point() {
        let center = pos2(274.0, 535.0);
        let size = vec2(500.0, HEIGHT);
        let spin_at = |x| {
            let pointer = center + vec2(x, 0.0);
            let mut grab = Grab::new(pointer, center, 0.0);
            let motion = grab.follow(pointer, size, 0.03);
            let pose = motion.pose;
            let attached = pose.center + Rot2::from_angle(pose.angle) * grab.offset;
            assert!(attached.distance(pointer) < 0.01);
            assert!(!motion.should_fling(size));
            grab.spin
        };
        assert_eq!(spin_at(0.0), 0.0);
        assert!(spin_at(-180.0) > 0.0 && spin_at(180.0) < 0.0);
    }

    #[test]
    fn a_fast_held_spin_loses_a_larger_fraction_of_its_speed() {
        let center = pos2(274.0, 535.0);
        let size = vec2(500.0, HEIGHT);
        let after_half_second = |spin| {
            let mut grab = Grab::new(center, center, 0.0);
            grab.spin = spin;
            grab.follow(center, size, 0.5).spin
        };
        let slow = after_half_second(1.0);
        let fast = after_half_second(10.0);
        assert!(slow > 0.7 && slow < 0.8);
        assert!(fast > 0.0 && fast / 10.0 < slow - 0.15);
        assert!((after_half_second(-10.0) + fast).abs() < 0.001);
    }

    #[test]
    fn a_stationary_grab_loses_spin_and_eventually_hangs_under_the_pointer() {
        let center = pos2(274.0, 535.0);
        let size = vec2(500.0, HEIGHT);
        let lever = 225.0;
        let pin = center - vec2(lever, 0.0);
        let inertia = size.length_sq() / 12.0 + lever * lever;
        let mut grab = Grab::new(pin, center, 0.0);
        let energy = |spin: f32, height: f32| inertia * spin.powi(2) / 2.0 + GRAVITY * height;
        grab.spin = 9.0;
        let mut previous_energy = energy(grab.spin, lever);
        let mut furthest_angle: f32 = 0.0;
        for frame in 1..=2400 {
            let motion = grab.follow(pin, size, f64::from(frame) / 120.0);
            let height = lever - (motion.pose.center.y - pin.y);
            let current_energy = energy(motion.spin, height);
            assert!(current_energy <= previous_energy + 1.0);
            previous_energy = current_energy;
            let attached = motion.pose.center + Rot2::from_angle(motion.pose.angle) * grab.offset;
            assert!(attached.distance(pin) < 0.01);
            furthest_angle = furthest_angle.max(motion.pose.angle);
            if frame > 2280 {
                let arm = motion.pose.center - pin;
                assert!(arm.y > 0.0 && arm.x.abs() < 5.0);
                assert!(motion.spin.abs() < 0.03);
            }
        }
        assert!((std::f32::consts::TAU..2.0 * std::f32::consts::TAU).contains(&furthest_angle));
    }

    #[test]
    fn circling_the_pin_can_add_enough_energy_for_a_full_turn_at_two_frame_rates() {
        let center = pos2(274.0, 535.0);
        let origin = center - vec2(225.0, 0.0);
        let size = vec2(500.0, HEIGHT);
        let run = |rate| {
            let mut grab = Grab::new(origin, center, 0.0);
            for frame in 1..=2 * rate {
                let t = f64::from(frame) / f64::from(rate);
                let phase = std::f64::consts::TAU * t / 0.8;
                let pointer = origin + 90.0 * vec2(phase.sin() as f32, 1.0 - phase.cos() as f32);
                let motion = grab.follow(pointer, size, t);
                let attached =
                    motion.pose.center + Rot2::from_angle(motion.pose.angle) * grab.offset;
                assert!(attached.distance(pointer) < 0.01);
            }
            grab.angle
        };
        let angle_at_60 = run(60);
        let angle_at_120 = run(120);
        assert!(angle_at_60 > std::f32::consts::TAU && angle_at_120 > std::f32::consts::TAU);
        assert!((angle_at_60 - angle_at_120).abs() < 0.4);
    }

    #[test]
    fn a_stopped_centre_grab_has_no_stale_release_energy() {
        let center = pos2(274.0, 535.0);
        let target = center + vec2(30.0, -20.0);
        let mut grab = Grab::new(center, center, 0.0);
        let size = vec2(500.0, HEIGHT);
        assert!(grab.follow(target, size, 0.016).should_fling(size));
        let stopped = grab.follow(target, size, 0.032);
        assert_eq!(stopped.velocity, Vec2::ZERO);
        assert!(!stopped.should_fling(size));
    }

    #[test]
    fn a_long_frame_gap_discards_pointer_velocity_and_bounds_the_catch_up() {
        let center = pos2(274.0, 535.0);
        let size = vec2(500.0, HEIGHT);
        let pointer = center - vec2(125.0, 0.0);
        let run = |gap: f64| {
            let mut grab = Grab::new(pointer, center, 0.0);
            let moved = pointer + vec2(30.0, 0.0);
            grab.follow(moved, size, 0.016);
            let motion = grab.follow(moved + vec2(70.0, 20.0), size, 0.016 + gap);
            assert_eq!(grab.velocity, Vec2::ZERO);
            assert!(
                (motion.pose.center + Rot2::from_angle(motion.pose.angle) * grab.offset
                    - grab.pointer_history.latest.pos)
                    .length()
                    < 0.01
            );
            (motion.pose.angle, motion.spin)
        };
        assert_eq!(run(0.5), run(120.0));
    }

    #[test]
    fn translation_and_spin_share_one_release_energy_threshold() {
        let size = vec2(500.0, HEIGHT);
        let should_fling = |velocity, spin| {
            Motion {
                pose: Pose {
                    center: pos2(274.0, 535.0),
                    angle: 0.0,
                },
                velocity,
                spin,
            }
            .should_fling(size)
        };
        assert!(!should_fling(vec2(419.0, 0.0), 0.0));
        assert!(should_fling(vec2(-420.0, 0.0), 0.0));
        assert!(!should_fling(vec2(320.0, 0.0), 0.0));
        assert!(!should_fling(Vec2::ZERO, -2.3));
        assert!(should_fling(vec2(320.0, 0.0), -2.3));
        assert!(should_fling(Vec2::ZERO, 3.0));
    }

    #[test]
    fn letting_an_edge_grab_slow_can_lower_its_energy_below_the_threshold() {
        let center = pos2(274.0, 535.0);
        let size = vec2(500.0, HEIGHT);
        let pin = center - vec2(225.0, 0.0);
        let mut grab = Grab::new(pin, center, 0.0);
        grab.angle = std::f32::consts::FRAC_PI_2;
        grab.spin = 2.0;
        assert!(grab.follow(pin, size, 0.0).should_fling(size));
        assert!(!grab.follow(pin, size, 0.6).should_fling(size));
    }

    #[test]
    fn releasing_a_fast_spin_with_a_stationary_pointer_starts_a_catchable_flight() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", Some(Duration::from_secs(8)));
        let pin = pos2(49.0, 514.0);
        frame(&ctx, &mut banner, &mut notice, 0.0, vec![], Some("Undo"));
        frame(
            &ctx,
            &mut banner,
            &mut notice,
            0.016,
            vec![Event::PointerMoved(pin)],
            Some("Undo"),
        );
        frame(
            &ctx,
            &mut banner,
            &mut notice,
            0.032,
            vec![button(pin, true)],
            Some("Undo"),
        );
        let grab = banner.grab.as_mut().unwrap();
        grab.spin = 15.0;
        assert_eq!(grab.velocity, Vec2::ZERO);
        let remaining = notice.remaining;
        assert_eq!(
            frame(
                &ctx,
                &mut banner,
                &mut notice,
                0.048,
                vec![button(pin, false)],
                Some("Undo"),
            ),
            None
        );
        let flight = banner
            .flight
            .as_ref()
            .expect("spin should launch the banner");
        let arm = flight.release.center - pin;
        assert!((flight.velocity - vec2(-arm.y, arm.x) * flight.spin).length() < 0.01);
        assert_eq!(notice.remaining, remaining);

        let point = flight.release.center;
        assert_eq!(
            frame(
                &ctx,
                &mut banner,
                &mut notice,
                0.064,
                vec![Event::PointerMoved(point), button(point, true)],
                Some("Undo"),
            ),
            None
        );
        assert!(banner.flight.is_none() && banner.caught);
        assert_eq!(notice.remaining, remaining);
    }

    fn flick_banner(ctx: &Context, banner: &mut NotificationBanner, notice: &mut Notification) {
        let corner = pos2(49.0, 514.0);
        frame(ctx, banner, notice, 0.0, vec![], Some("Undo"));
        frame(
            ctx,
            banner,
            notice,
            0.016,
            vec![Event::PointerMoved(corner)],
            Some("Undo"),
        );
        frame(
            ctx,
            banner,
            notice,
            0.032,
            vec![button(corner, true)],
            Some("Undo"),
        );
        for step in 1..=4 {
            let pointer = corner + vec2(7.0, -18.0) * step as f32;
            frame(
                ctx,
                banner,
                notice,
                0.032 + f64::from(step) * 0.016,
                vec![Event::PointerMoved(pointer)],
                Some("Undo"),
            );
        }
        let release = corner + vec2(35.0, -90.0);
        assert_eq!(
            frame(
                ctx,
                banner,
                notice,
                0.112,
                vec![Event::PointerMoved(release), button(release, false)],
                Some("Undo"),
            ),
            None
        );
    }

    #[test]
    fn flying_banner_contains_its_buttons_and_leaves_the_rest_slot_inactive() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", None);
        flick_banner(&ctx, &mut banner, &mut notice);
        let flight = banner.flight.as_ref().unwrap();
        for label in ["Draft Discarded", "Undo", "×"] {
            assert!(
                flight
                    .shapes
                    .iter()
                    .any(|shape| matches!(shape, Shape::Text(text) if text.galley.text() == label))
            );
        }
        let controls = banner.moving_controls.unwrap();
        let old_undo = flight.rest.center() + controls.action.unwrap().center().to_vec2();
        let size = flight.rest.size();
        frame(&ctx, &mut banner, &mut notice, 0.30, vec![], Some("Undo"));
        assert!(
            !banner
                .moving_controls
                .unwrap()
                .pose
                .contains(size, old_undo)
        );
        for (time, pressed) in [(0.31, true), (0.32, false)] {
            assert_eq!(
                frame(
                    &ctx,
                    &mut banner,
                    &mut notice,
                    time,
                    vec![Event::PointerMoved(old_undo), button(old_undo, pressed)],
                    Some("Undo")
                ),
                None
            );
        }
        assert!(banner.flight.is_some());
    }

    #[test]
    fn rotated_controls_accept_pointer_clicks_during_flight() {
        for undo in [true, false] {
            let ctx = Context::default();
            let mut banner = NotificationBanner::default();
            let mut notice = Notification::new(9, "Deleted task", Some(Duration::from_secs(8)));
            flick_banner(&ctx, &mut banner, &mut notice);
            assert!(banner.flight.is_some());
            frame(&ctx, &mut banner, &mut notice, 0.13, vec![], Some("Undo"));
            let controls = banner.moving_controls.unwrap();
            let local = if undo {
                controls.action.unwrap()
            } else {
                controls.dismiss
            }
            .center();
            let pos =
                controls.pose.center + Rot2::from_angle(controls.pose.angle) * local.to_vec2();
            frame(
                &ctx,
                &mut banner,
                &mut notice,
                0.14,
                vec![button(pos, true)],
                Some("Undo"),
            );
            assert_eq!(
                frame(
                    &ctx,
                    &mut banner,
                    &mut notice,
                    0.15,
                    vec![button(pos, false)],
                    Some("Undo")
                ),
                Some(if undo {
                    NotificationEvent::Action(9)
                } else {
                    NotificationEvent::Dismissed(9)
                })
            );
            assert!(banner.flight.is_none());
        }
    }

    #[test]
    fn a_quick_release_keeps_falling_and_dismisses_when_it_leaves_the_window() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", Some(Duration::from_secs(8)));
        flick_banner(&ctx, &mut banner, &mut notice);
        let flight = banner.flight.as_ref().expect("flicked card");
        assert!(flight.spin.abs() > 0.5);
        let a = flight.motion(0.112).pose;
        let b = flight.motion(0.212).pose;
        let c = flight.motion(0.312).pose;
        assert!(a.center.y - 2.0 * b.center.y + c.center.y > 0.0);
        assert_ne!(a.angle, c.angle);
        assert_eq!(
            frame(&ctx, &mut banner, &mut notice, 0.15, vec![], Some("Undo")),
            None
        );
        assert_eq!(banner.active_notice(), Some(1));
        assert_eq!(
            frame(&ctx, &mut banner, &mut notice, 2.1, vec![], Some("Undo")),
            Some(NotificationEvent::Dismissed(1))
        );
        assert!(banner.flight.is_none());
    }

    #[test]
    fn catching_at_the_visible_pose_keeps_the_grab_point_and_undo_time() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", Some(Duration::from_secs(8)));
        flick_banner(&ctx, &mut banner, &mut notice);
        let remaining = notice.remaining;
        frame(&ctx, &mut banner, &mut notice, 0.18, vec![], Some("Undo"));
        let flight = banner.flight.as_ref().unwrap();
        let pose = flight.motion(flight.painted_at).pose;
        let offset = vec2(-40.0, 10.0);
        let point = pose.center + Rot2::from_angle(pose.angle) * offset;
        assert!(ctx.content_rect().contains(point));
        assert_eq!(
            frame(
                &ctx,
                &mut banner,
                &mut notice,
                0.225,
                vec![Event::PointerMoved(point), button(point, true)],
                Some("Undo")
            ),
            None
        );
        assert!(banner.flight.is_none() && banner.caught);
        let grab = banner.grab.as_ref().unwrap();
        assert!((grab.offset - offset).length() < 0.001);
        assert_eq!(grab.angle, pose.angle);
        assert_eq!(notice.remaining, remaining);
        assert_eq!(
            frame(
                &ctx,
                &mut banner,
                &mut notice,
                3.5,
                vec![button(point, false)],
                Some("Undo")
            ),
            None
        );
        assert!(banner.spring.is_some() && !banner.caught);
        frame(&ctx, &mut banner, &mut notice, 4.8, vec![], Some("Undo"));
        assert!(banner.spring.is_none());
        assert_eq!(notice.remaining, remaining);
    }

    #[test]
    fn flight_hit_testing_uses_the_rotated_card_and_its_clipped_edge() {
        let pose = Pose {
            center: pos2(-25.0, 80.0),
            angle: std::f32::consts::FRAC_PI_4,
        };
        let window = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 160.0));
        let size = vec2(100.0, 20.0);
        assert!(pose.contains(size, pos2(5.0, 110.0)));
        assert!(!pose.contains(size, pos2(5.0, 80.0)));
        assert!(pose.intersects(size, window));
        assert!(
            !Pose {
                center: pos2(-50.0, 80.0),
                ..pose
            }
            .intersects(size, window)
        );
    }

    #[test]
    fn a_slow_release_springs_home_without_dismissing() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", None);
        let render = |banner: &mut NotificationBanner, notice: &mut Notification, time, events| {
            frame(&ctx, banner, notice, time, events, Some("Undo"))
        };
        let start = pos2(274.0, 535.0);
        let release = start + vec2(32.0, 20.0);
        render(&mut banner, &mut notice, 0.0, vec![]);
        render(
            &mut banner,
            &mut notice,
            0.016,
            vec![Event::PointerMoved(start)],
        );
        render(&mut banner, &mut notice, 0.032, vec![button(start, true)]);
        render(
            &mut banner,
            &mut notice,
            0.28,
            vec![Event::PointerMoved(release)],
        );
        assert_eq!(
            render(&mut banner, &mut notice, 0.54, vec![button(release, false)]),
            None
        );
        assert!(banner.flight.is_none() && banner.spring.is_some());
        assert_eq!(render(&mut banner, &mut notice, 1.0, vec![]), None);
        assert!(banner.spring.is_none());
    }

    #[test]
    fn a_fast_reversal_near_the_dock_can_fling_the_banner() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", None);
        let render = |banner: &mut NotificationBanner, notice: &mut Notification, time, events| {
            frame(&ctx, banner, notice, time, events, Some("Undo"))
        };
        let start = pos2(274.0, 535.0);
        render(&mut banner, &mut notice, 0.0, vec![]);
        render(
            &mut banner,
            &mut notice,
            0.016,
            vec![Event::PointerMoved(start)],
        );
        render(&mut banner, &mut notice, 0.032, vec![button(start, true)]);
        let far = start + vec2(70.0, -40.0);
        render(
            &mut banner,
            &mut notice,
            0.096,
            vec![Event::PointerMoved(far)],
        );

        let release = start + vec2(4.0, 0.0);
        assert_eq!(
            render(
                &mut banner,
                &mut notice,
                0.112,
                vec![Event::PointerMoved(release), button(release, false)]
            ),
            None
        );
        let flight = banner.flight.as_ref().expect("inward motion can fling");
        assert!(flight.velocity.x < 0.0 && banner.spring.is_none());
    }

    fn grab_banner(
        ctx: &Context,
        banner: &mut NotificationBanner,
        notice: &mut Notification,
    ) -> Pos2 {
        let point = pos2(274.0, 535.0);
        frame(ctx, banner, notice, 0.0, vec![], Some("Undo"));
        frame(
            ctx,
            banner,
            notice,
            0.016,
            vec![Event::PointerMoved(point)],
            Some("Undo"),
        );
        frame(
            ctx,
            banner,
            notice,
            0.032,
            vec![button(point, true)],
            Some("Undo"),
        );
        assert!(banner.grab.is_some());
        point
    }

    #[test]
    fn a_move_after_mouse_up_cannot_fling_a_stationary_banner() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", None);
        let point = grab_banner(&ctx, &mut banner, &mut notice);
        frame(&ctx, &mut banner, &mut notice, 0.048, vec![], Some("Undo"));
        frame(
            &ctx,
            &mut banner,
            &mut notice,
            0.064,
            vec![
                button(point, false),
                Event::PointerMoved(point + vec2(20.0, 0.0)),
            ],
            Some("Undo"),
        );
        assert!(banner.grab.is_none() && banner.flight.is_none());
        let spring = banner.spring.as_ref().unwrap();
        assert_eq!(spring.displacement, Vec2::ZERO);
        assert_eq!(spring.velocity, Vec2::ZERO);
    }

    #[test]
    fn an_accelerating_flick_keeps_its_release_speed_across_render_cadences() {
        for (rate, skip) in [(30, 0), (60, 0), (120, 0), (120, 11)] {
            let ctx = Context::default();
            let mut banner = NotificationBanner::default();
            let mut notice = Notification::new(1, "Draft Discarded", None);
            let start = grab_banner(&ctx, &mut banner, &mut notice);
            for sample in (1..=rate / 10).filter(|sample| *sample != skip) {
                let elapsed = f64::from(sample) / f64::from(rate);
                let pointer = start + vec2((2250.0 * elapsed.powi(2)) as f32, 0.0);
                let mut events = vec![Event::PointerMoved(pointer)];
                if sample == rate / 10 {
                    events.push(button(pointer, false));
                }
                frame(
                    &ctx,
                    &mut banner,
                    &mut notice,
                    0.032 + elapsed,
                    events,
                    Some("Undo"),
                );
            }
            let flight = banner
                .flight
                .as_ref()
                .expect("the release speed exceeds 420");
            assert!(
                (flight.velocity.x - 450.0).abs() < 0.01,
                "{}",
                flight.velocity.x
            );
            assert_eq!(flight.spin, 0.0);
        }
    }

    #[test]
    fn a_catch_uses_the_pointer_velocity_from_before_the_press() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", None);
        flick_banner(&ctx, &mut banner, &mut notice);
        let visible = banner.flight.as_ref().unwrap().motion(0.212);
        let point = visible.pose.center + Rot2::from_angle(visible.pose.angle) * vec2(-40.0, 10.0);
        let velocity = vec2(300.0, 200.0);
        for time in [0.180, 0.196, 0.212] {
            let pointer = point - velocity * (0.228 - time) as f32;
            frame(
                &ctx,
                &mut banner,
                &mut notice,
                time,
                vec![Event::PointerMoved(pointer)],
                Some("Undo"),
            );
        }
        let size = banner.flight.as_ref().unwrap().rest.size();
        let moving_spin = Grab::catch(point, velocity, visible, size, 0.228).spin;
        assert!(
            (moving_spin - Grab::catch(point, Vec2::ZERO, visible, size, 0.228).spin).abs() > 0.1
        );
        frame(
            &ctx,
            &mut banner,
            &mut notice,
            0.228,
            vec![button(point, true)],
            Some("Undo"),
        );
        let caught = banner
            .grab
            .as_ref()
            .expect("the pointer hit the visible card");
        assert!((caught.velocity - velocity).length() < 0.01);
        assert!((caught.spin - moving_spin).abs() < 0.001);
    }

    #[test]
    fn mouse_down_starts_the_grab_and_a_stationary_release_keeps_undo() {
        let ctx = Context::default();
        let mut banner = NotificationBanner::default();
        let mut notice = Notification::new(1, "Draft Discarded", Some(Duration::from_secs(8)));
        let render = |banner: &mut NotificationBanner, notice: &mut Notification, time, events| {
            frame(&ctx, banner, notice, time, events, Some("Undo"))
        };
        let point = pos2(f32::from(CONTAINER_PADDING) + 5.0, 520.0);
        render(&mut banner, &mut notice, 0.0, vec![]);
        render(
            &mut banner,
            &mut notice,
            0.016,
            vec![Event::PointerMoved(point)],
        );
        render(&mut banner, &mut notice, 0.032, vec![button(point, true)]);
        assert!(banner.grab.is_some());
        render(&mut banner, &mut notice, 0.062, vec![]);
        assert!(banner.grab.as_ref().unwrap().angle.abs() > 0.001);
        assert_eq!(
            render(&mut banner, &mut notice, 0.092, vec![button(point, false)]),
            None
        );
        assert!(banner.flight.is_none() && banner.spring.is_some());

        render(
            &mut banner,
            &mut notice,
            0.2,
            vec![Event::PointerMoved(pos2(10.0, 10.0))],
        );
        render(&mut banner, &mut notice, 1.0, vec![]);
        assert!(banner.spring.is_none());
        render(&mut banner, &mut notice, 1.02, vec![]);
        assert_eq!(render(&mut banner, &mut notice, 8.9, vec![]), None);
        assert_eq!(
            render(&mut banner, &mut notice, 9.1, vec![]),
            Some(NotificationEvent::Dismissed(1))
        );
    }

    #[test]
    fn magnetic_return_starts_with_the_release_momentum() {
        assert_eq!(spring_axis(10.0, 300.0, 18.0, 0.0), (10.0, 300.0));
        assert!(spring_axis(10.0, 300.0, 18.0, 0.02).0 > 10.0);
        let rest = pos2(274.0, 535.0);
        let spring = Spring::new(
            rest,
            Motion {
                pose: Pose {
                    center: rest + vec2(10.0, -4.0),
                    angle: 0.1,
                },
                velocity: vec2(300.0, 30.0),
                spin: 2.0,
            },
            0.0,
        );
        assert!(spring.pose(rest, 0.02).unwrap().angle > 0.1);
        assert!(spring.pose(rest, 1.0).is_none());
    }

    #[test]
    fn a_typical_return_settles_within_four_tenths_of_a_second() {
        let rest = pos2(274.0, 535.0);
        let spring = Spring::new(
            rest,
            Motion {
                pose: Pose {
                    center: rest + vec2(72.0, 0.0),
                    angle: 0.38,
                },
                velocity: vec2(230.0, 0.0),
                spin: 1.0,
            },
            0.0,
        );
        assert!(spring.pose(rest, 0.3).is_some());
        assert!(spring.pose(rest, 0.4).is_none());
    }
}
