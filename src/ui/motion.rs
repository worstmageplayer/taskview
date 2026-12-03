use eframe::egui::*;

pub(super) const FEEDBACK: f32 = 0.09;
pub(super) const MOVEMENT: f32 = 0.14;
const HOVER_OUT: f32 = 0.240;
const SCROLL_DURATION: f32 = 0.30;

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
        input
            .raw
            .events
            .iter()
            .any(|event| matches!(event, Event::MouseWheel { delta, .. } if *delta != Vec2::ZERO))
    })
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
