use super::{CONTROL_RADIUS, HOVER, MUTED, PRESSED, concentric_radius, icons};
use crate::ui::motion;
use eframe::egui::*;

const MIN_ARROW_HEIGHT: f32 = 9.0;
const MAX_ARROW_HEIGHT: f32 = 12.0;
const MIN_ARROW_WIDTH: f32 = 24.0;
const MAX_ARROW_WIDTH: f32 = 44.0;
const BOX_INSET: f32 = 1.0;
const ARROW_ICON_SCALE: f32 = 0.62;
const HOLD_INITIAL_DELAY: f64 = 0.35;
const HOLD_REPEAT_INTERVAL: f64 = 0.075;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepDelta {
    None,
    Up,
    Down,
}

pub(super) struct HoverStepper<'a> {
    pub(super) id: Id,
    pub(super) anchor_rect: Rect,
    pub(super) up_enabled: bool,
    pub(super) down_enabled: bool,
    pub(super) up_label: &'a str,
    pub(super) down_label: &'a str,
    pub(super) focused: bool,
    pub(super) suppressed: bool,
    pub(super) hover_fill: Color32,
    pub(super) pressed_fill: Color32,
}

#[derive(Clone, Copy, Default)]
struct StepperState {
    up_hold: HoldState,
    down_hold: HoldState,
}

#[derive(Clone, Copy, Default)]
struct HoldState {
    held_since: Option<f64>,
    last_repeat: f64,
    pointer_fired: bool,
}

pub(super) fn consume_arrow_key(ui: &mut Ui, up_enabled: bool, down_enabled: bool) -> StepDelta {
    ui.input_mut(|input| {
        let up_unmodified = up_enabled
            && input.events.iter().any(|event| {
                matches!(
                    event,
                    Event::Key {
                        key: Key::ArrowUp,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.is_none()
                )
            });
        if up_unmodified && input.consume_key(Modifiers::NONE, Key::ArrowUp) {
            return StepDelta::Up;
        }
        let down_unmodified = down_enabled
            && input.events.iter().any(|event| {
                matches!(
                    event,
                    Event::Key {
                        key: Key::ArrowDown,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.is_none()
                )
            });
        if down_unmodified && input.consume_key(Modifiers::NONE, Key::ArrowDown) {
            return StepDelta::Down;
        }
        StepDelta::None
    })
}

impl<'a> HoverStepper<'a> {
    pub(super) fn new(
        id: Id,
        anchor_rect: Rect,
        up_enabled: bool,
        down_enabled: bool,
        up_label: &'a str,
        down_label: &'a str,
    ) -> Self {
        Self {
            id,
            anchor_rect,
            up_enabled,
            down_enabled,
            up_label,
            down_label,
            focused: false,
            suppressed: false,
            hover_fill: HOVER,
            pressed_fill: PRESSED,
        }
    }

    pub(super) fn with_focus(mut self, focused: bool, suppressed: bool) -> Self {
        self.focused = focused;
        self.suppressed = suppressed;
        self
    }

    pub(super) fn with_colors(mut self, hover_fill: Color32, pressed_fill: Color32) -> Self {
        self.hover_fill = hover_fill;
        self.pressed_fill = pressed_fill;
        self
    }

    pub(super) fn show(self, ui: &mut Ui) -> StepDelta {
        let state_id = self.id.with("hover_stepper_state");
        let clip_rect = ui.clip_rect();
        let visible_anchor = self.anchor_rect.intersect(clip_rect);
        let up_area_id = self.id.with("hover_stepper_up");
        let down_area_id = self.id.with("hover_stepper_down");
        let up_layer = LayerId::new(Order::Foreground, up_area_id);
        let down_layer = LayerId::new(Order::Foreground, down_area_id);

        let popup_blocking = Popup::is_any_open(ui.ctx())
            && ui
                .ctx()
                .memory(|m| m.areas().top_layer_id(Order::Foreground))
                .is_some_and(|top| top != ui.layer_id() && top != up_layer && top != down_layer);

        if self.suppressed
            || popup_blocking
            || visible_anchor.width() <= 0.0
            || visible_anchor.height() <= 0.0
        {
            ui.ctx()
                .data_mut(|data| data.insert_temp(state_id, StepperState::default()));
            return StepDelta::None;
        }

        let mut delta = if self.focused {
            consume_arrow_key(ui, self.up_enabled, self.down_enabled)
        } else {
            StepDelta::None
        };

        let mut state = ui
            .ctx()
            .data(|data| data.get_temp::<StepperState>(state_id))
            .unwrap_or_default();

        let width = (self.anchor_rect.width() - BOX_INSET * 2.0)
            .min(MAX_ARROW_WIDTH)
            .max(MIN_ARROW_WIDTH.min(self.anchor_rect.width() - BOX_INSET * 2.0));
        let arrow_height = (self.anchor_rect.height() * 0.28)
            .clamp(MIN_ARROW_HEIGHT, MAX_ARROW_HEIGHT)
            .min(self.anchor_rect.height() * 0.45);
        let center_x = self.anchor_rect.center().x;
        let up_rect = Rect::from_min_max(
            pos2(center_x - width * 0.5, self.anchor_rect.top()),
            pos2(
                center_x + width * 0.5,
                self.anchor_rect.top() + arrow_height,
            ),
        );
        let down_rect = Rect::from_min_max(
            pos2(
                center_x - width * 0.5,
                self.anchor_rect.bottom() - arrow_height,
            ),
            pos2(center_x + width * 0.5, self.anchor_rect.bottom()),
        );

        let pointer_pos = ui.ctx().pointer_hover_pos();
        let top_layer = pointer_pos.and_then(|pos| ui.ctx().layer_id_at(pos));
        let blocked_by_other_overlay = top_layer.is_some_and(|layer| {
            layer != ui.layer_id()
                && layer != up_layer
                && layer != down_layer
                && layer.order >= Order::Foreground
        });

        let hovering_anchor = pointer_pos.is_some_and(|pos| visible_anchor.contains(pos))
            && !blocked_by_other_overlay;
        let holding = state.up_hold.held_since.is_some() || state.down_hold.held_since.is_some();
        let visible = hovering_anchor || holding;

        if visible {
            let now = ui.input(|input| input.time);
            let up_step = self.show_arrow(
                ui,
                true,
                (up_area_id, up_rect, clip_rect),
                now,
                &mut state.up_hold,
            );
            let down_step = self.show_arrow(
                ui,
                false,
                (down_area_id, down_rect, clip_rect),
                now,
                &mut state.down_hold,
            );
            if up_step {
                delta = StepDelta::Up;
            } else if down_step {
                delta = StepDelta::Down;
            }
        } else {
            state.up_hold = HoldState::default();
            state.down_hold = HoldState::default();
        }

        ui.ctx().data_mut(|data| data.insert_temp(state_id, state));
        delta
    }
    fn show_arrow(
        &self,
        ui: &mut Ui,
        up: bool,
        bounds: (Id, Rect, Rect),
        now: f64,
        hold: &mut HoldState,
    ) -> bool {
        let (area_id, rect, clip_rect) = bounds;
        let (enabled, label) = if up {
            (self.up_enabled, self.up_label)
        } else {
            (self.down_enabled, self.down_label)
        };
        let hover_fill = self.hover_fill;
        let pressed_fill = self.pressed_fill;
        let hit_rect = rect.intersect(clip_rect);
        if hit_rect.width() <= 0.0 || hit_rect.height() < 4.0 {
            *hold = HoldState::default();
            return false;
        }

        let layer_id = LayerId::new(Order::Foreground, area_id);
        if ui.layer_id().order == Order::Foreground {
            ui.ctx().set_sublayer(ui.layer_id(), layer_id);
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(area_id)
                .layer_id(layer_id)
                .max_rect(hit_rect),
        );
        child.set_clip_rect(clip_rect);
        child.spacing_mut().item_spacing = Vec2::ZERO;
        let background = child.painter().add(Shape::Noop);
        let sense = if enabled { Sense::CLICK } else { Sense::HOVER };
        let (btn_rect, response) = child.allocate_exact_size(hit_rect.size(), sense);
        let response = if enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        };
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

        let paint_rect = if up {
            Rect::from_min_max(
                pos2(
                    btn_rect.left(),
                    (btn_rect.top() + BOX_INSET).min(btn_rect.bottom()),
                ),
                btn_rect.max,
            )
        } else {
            Rect::from_min_max(
                btn_rect.min,
                pos2(
                    btn_rect.right(),
                    (btn_rect.bottom() - BOX_INSET).max(btn_rect.top()),
                ),
            )
        };
        let radius = concentric_radius(CONTROL_RADIUS, 6).max(3);
        if enabled {
            let fill = motion::background(
                &child,
                &response,
                Color32::TRANSPARENT,
                hover_fill,
                pressed_fill,
            );
            child
                .painter()
                .set(background, fill.shape(paint_rect, radius));
        }
        let icon_color = if enabled {
            motion::icon_colour(
                child.ctx(),
                response.id.with("icon"),
                response.hovered()
                    || (response.is_pointer_button_down_on()
                        && child.input(|i| i.pointer.primary_down())),
            )
        } else {
            MUTED
        };
        icons::paint_scaled(
            child.painter(),
            if up {
                icons::Icon::ChevronUp
            } else {
                icons::Icon::ChevronDown
            },
            paint_rect.center(),
            ARROW_ICON_SCALE,
            icons::IconWeight::Regular,
            icon_color,
        );

        if enabled {
            update_hold(child.ctx(), &response, btn_rect, now, hold)
        } else {
            *hold = HoldState::default();
            false
        }
    }
}

fn update_hold(
    ctx: &Context,
    response: &Response,
    btn_rect: Rect,
    now: f64,
    hold: &mut HoldState,
) -> bool {
    let primary_down = ctx.input(|input| input.pointer.primary_down());
    let pointer_inside = ctx
        .pointer_latest_pos()
        .is_some_and(|pos| btn_rect.contains(pos));
    if response.is_pointer_button_down_on() && primary_down && pointer_inside {
        if let Some(since) = hold.held_since {
            let elapsed = now - since;
            if elapsed >= HOLD_INITIAL_DELAY {
                if now - hold.last_repeat >= HOLD_REPEAT_INTERVAL {
                    hold.last_repeat = now;
                    ctx.request_repaint_after_secs(HOLD_REPEAT_INTERVAL as f32);
                    return true;
                }
                let remaining = (HOLD_REPEAT_INTERVAL - (now - hold.last_repeat)).max(0.01);
                ctx.request_repaint_after_secs(remaining as f32);
            } else {
                let remaining = (HOLD_INITIAL_DELAY - elapsed).max(0.01);
                ctx.request_repaint_after_secs(remaining as f32);
            }
            false
        } else {
            hold.held_since = Some(now);
            hold.last_repeat = now;
            hold.pointer_fired = true;
            ctx.request_repaint_after_secs(HOLD_INITIAL_DELAY as f32);
            true
        }
    } else {
        let fired = response.clicked() && !hold.pointer_fired;
        *hold = HoldState::default();
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{control_rect, find_control_rect};

    #[test]
    fn hover_stepper_reveals_on_hover_repeats_while_held_and_steps_on_arrow_keys() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        super::super::configure(&ctx);
        let mut value = 10i32;
        let mut time = 0.0f64;
        let anchor = Rect::from_min_size(pos2(100.0, 60.0), vec2(44.0, 32.0));

        let mut run = |value: &mut i32, focused: bool, dt: f64, events: Vec<Event>| {
            time += dt;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let delta = HoverStepper::new(
                        ui.make_persistent_id("test_stepper"),
                        anchor,
                        true,
                        true,
                        "Increase Test",
                        "Decrease Test",
                    )
                    .with_focus(focused, false)
                    .show(ui);
                    match delta {
                        StepDelta::Up => *value += 1,
                        StepDelta::Down => *value -= 1,
                        StepDelta::None => {}
                    }
                },
            );
            output.textures_delta.clear();
            output
        };

        let output = run(&mut value, false, 0.0, vec![]);
        assert!(find_control_rect(&output, "Increase Test").is_none());

        let output = run(
            &mut value,
            false,
            0.05,
            vec![Event::PointerMoved(anchor.center())],
        );
        let up_rect = control_rect(&output, "Increase Test");
        let down_rect = control_rect(&output, "Decrease Test");
        assert!(anchor.contains_rect(up_rect));
        assert!(anchor.contains_rect(down_rect));
        assert!((up_rect.top() - anchor.top()).abs() < 0.1);
        assert!((down_rect.bottom() - anchor.bottom()).abs() < 0.1);
        assert!(up_rect.bottom() < down_rect.top());

        run(
            &mut value,
            false,
            0.05,
            vec![
                Event::PointerMoved(up_rect.center()),
                Event::PointerButton {
                    pos: up_rect.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert_eq!(value, 11);

        run(&mut value, false, 0.2, vec![]);
        assert_eq!(value, 11);

        run(&mut value, false, 0.2, vec![]);
        assert_eq!(value, 12);

        run(&mut value, false, 0.08, vec![]);
        assert_eq!(value, 13);

        run(
            &mut value,
            false,
            0.05,
            vec![Event::PointerButton {
                pos: up_rect.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(value, 13);

        let output = run(
            &mut value,
            false,
            0.05,
            vec![Event::PointerMoved(pos2(10.0, 10.0))],
        );
        assert!(find_control_rect(&output, "Increase Test").is_none());

        run(
            &mut value,
            true,
            0.05,
            vec![Event::Key {
                key: Key::ArrowDown,
                physical_key: Some(Key::ArrowDown),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::SHIFT,
            }],
        );
        assert_eq!(value, 13);

        run(
            &mut value,
            true,
            0.05,
            vec![Event::Key {
                key: Key::ArrowDown,
                physical_key: Some(Key::ArrowDown),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(value, 12);
    }

    #[test]
    fn hover_stepper_ignores_right_click_drag_off_and_clipped_regions() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        super::super::configure(&ctx);
        let mut value = 10i32;
        let mut time = 0.0f64;
        let anchor = Rect::from_min_size(pos2(100.0, 60.0), vec2(44.0, 32.0));
        let clip = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 76.0));

        let mut run = |value: &mut i32, dt: f64, events: Vec<Event>| {
            time += dt;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_clip_rect(clip);
                    let delta = HoverStepper::new(
                        ui.make_persistent_id("clipped_stepper"),
                        anchor,
                        true,
                        true,
                        "Increase Clipped",
                        "Decrease Clipped",
                    )
                    .show(ui);
                    match delta {
                        StepDelta::Up => *value += 1,
                        StepDelta::Down => *value -= 1,
                        StepDelta::None => {}
                    }
                },
            );
            output.textures_delta.clear();
            output
        };

        let output = run(
            &mut value,
            0.05,
            vec![Event::PointerMoved(pos2(122.0, 86.0))],
        );
        assert!(find_control_rect(&output, "Increase Clipped").is_none());
        assert!(find_control_rect(&output, "Decrease Clipped").is_none());

        let output = run(
            &mut value,
            0.05,
            vec![Event::PointerMoved(pos2(122.0, 66.0))],
        );
        let up_rect = control_rect(&output, "Increase Clipped");
        assert!(find_control_rect(&output, "Decrease Clipped").is_none());

        run(
            &mut value,
            0.05,
            vec![
                Event::PointerMoved(up_rect.center()),
                Event::PointerButton {
                    pos: up_rect.center(),
                    button: PointerButton::Secondary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert_eq!(value, 10);
        run(
            &mut value,
            0.05,
            vec![Event::PointerButton {
                pos: up_rect.center(),
                button: PointerButton::Secondary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(value, 10);

        run(
            &mut value,
            0.05,
            vec![
                Event::PointerMoved(up_rect.center()),
                Event::PointerButton {
                    pos: up_rect.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert_eq!(value, 11);

        run(
            &mut value,
            0.45,
            vec![Event::PointerMoved(pos2(10.0, 10.0))],
        );
        assert_eq!(value, 11);

        run(
            &mut value,
            0.05,
            vec![Event::PointerButton {
                pos: pos2(10.0, 10.0),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(value, 11);
    }
}
