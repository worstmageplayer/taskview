//! Short UI transitions shared by the app and component gallery.
use eframe::egui::*;

pub(super) const FEEDBACK: f32 = 0.09;
pub(super) const MOVEMENT: f32 = 0.14;
const HOVER_IN: f32 = 0.030;
const HOVER_OUT: f32 = 0.240;
const SCROLL_DURATION: f32 = 0.30;

/// Resolve the Linux desktop setting once at startup. Other desktops can use the launch override.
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
    /// Returns the offset and whether the scroll has reached its destination.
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
                // Start near distant destinations to keep the visible scroll short.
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
        input
            .raw
            .events
            .iter()
            .any(|event| matches!(event, Event::MouseWheel { delta, .. } if *delta != Vec2::ZERO))
    })
}

/// Starts again after the surface has been absent for a frame.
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

/// Retain state only for controls drawn in this frame or the preceding frame.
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
            let elapsed = (now - state.started) as f32;
            state.from = interpolate(state.from, state.to, ease_out(elapsed / state.seconds));
            state.seconds = seconds;
            state.to = target;
            state.started = now;
        }
        state.frame = frame;
        *state
    });
    if state.from == state.to {
        return state.to;
    }
    let progress = progress(ctx, state.started, state.seconds);
    interpolate(state.from, state.to, progress)
}

pub(super) fn colour(ui: &Ui, id: Id, target: Color32) -> Color32 {
    animate(ui.ctx(), id, target, FEEDBACK, |from, to, t| {
        from.lerp_to_gamma(to, t)
    })
}

/// Hover is quick to register, then decays on the surface the pointer left.
pub(super) fn background(
    ui: &Ui,
    response: &Response,
    rest: Color32,
    hover: Color32,
    pressed: Color32,
) -> Color32 {
    let (target, duration) = if response.is_pointer_button_down_on() {
        (pressed, FEEDBACK)
    } else if response.hovered() {
        (hover, HOVER_IN)
    } else {
        (rest, HOVER_OUT)
    };
    animate(ui.ctx(), response.id, target, duration, |from, to, t| {
        from.lerp_to_gamma(to, t)
    })
}

pub(super) fn icon_colour(ctx: &Context, id: Id, highlighted: bool) -> Color32 {
    let (target, seconds) = if highlighted {
        (super::theme::ACCENT, HOVER_IN)
    } else {
        (super::theme::INK, HOVER_OUT)
    };
    animate(ctx, id, target, seconds, |from, to, t| {
        from.lerp_to_gamma(to, t)
    })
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
