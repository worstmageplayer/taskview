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
    for label in ["Draft Discarded", "Undo"] {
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

#[test]
fn stacked_notices_chain_half_lifetime_and_pause_on_any_hover() {
    let ctx = Context::default();
    let mut stack = NotificationStack::default();
    let mut notices = vec![
        Notification::new(1, "First notice", Some(Duration::from_secs(8))),
        Notification::new(2, "Second notice", Some(Duration::from_secs(8))),
    ];
    let run_stack = |stack: &mut NotificationStack,
                     notices: &mut Vec<Notification>,
                     time: f64,
                     events: Vec<Event>| {
        let mut out = Vec::new();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                let mut slice: Vec<(&mut Notification, Option<&str>)> =
                    notices.iter_mut().map(|n| (n, Some("Undo"))).collect();
                out = stack.show(ui.ctx(), Id::unique("stack_test"), 650.0, false, &mut slice);
            },
        );
        output.textures_delta.clear();
        out
    };

    let events = run_stack(&mut stack, &mut notices, 0.0, vec![]);
    assert!(events.is_empty());
    let first_y = stack.cards[&1].last_rest_y.unwrap();
    let second_y = stack.cards[&2].last_rest_y.unwrap();
    assert!(first_y < second_y);
    let second_center = pos2(100.0, second_y + HEIGHT * 0.5);

    let events = run_stack(
        &mut stack,
        &mut notices,
        1.0,
        vec![Event::PointerMoved(second_center)],
    );
    assert!(events.is_empty());
    let events = run_stack(
        &mut stack,
        &mut notices,
        15.0,
        vec![Event::PointerMoved(second_center)],
    );
    assert!(events.is_empty());

    let events = run_stack(
        &mut stack,
        &mut notices,
        15.1,
        vec![Event::PointerMoved(pos2(10.0, 10.0))],
    );
    assert!(events.is_empty());
    let events = run_stack(&mut stack, &mut notices, 22.2, vec![]);
    assert_eq!(events, vec![NotificationEvent::Dismissed(1)]);
    notices.retain(|n| n.id != 1);

    let events = run_stack(&mut stack, &mut notices, 22.3, vec![]);
    assert!(events.is_empty());
    let events = run_stack(&mut stack, &mut notices, 25.8, vec![]);
    assert!(events.is_empty());
    let events = run_stack(&mut stack, &mut notices, 26.5, vec![]);
    assert_eq!(events, vec![NotificationEvent::Dismissed(2)]);
}

#[test]
fn offscreen_notice_above_viewport_preserves_falling_exit_animation() {
    let ctx = Context::default();
    let mut stack = NotificationStack::default();
    let mut notices: Vec<Notification> = (1..=12)
        .map(|id| Notification::new(id, format!("Notice {id}"), Some(Duration::from_secs(8))))
        .collect();
    let run_stack = |stack: &mut NotificationStack, notices: &mut Vec<Notification>, time: f64| {
        let mut out = Vec::new();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 400.0))),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let mut slice: Vec<(&mut Notification, Option<&str>)> =
                    notices.iter_mut().map(|n| (n, Some("Undo"))).collect();
                out = stack.show(ui.ctx(), Id::unique("stack_overflow"), 400.0, false, &mut slice);
            },
        );
        output.textures_delta.clear();
        out
    };

    assert!(run_stack(&mut stack, &mut notices, 0.0).is_empty());
    let events = run_stack(&mut stack, &mut notices, 8.1);
    assert_eq!(events, vec![NotificationEvent::Dismissed(1)]);
    notices.retain(|n| n.id != 1);
    assert_eq!(stack.exits.len(), 1);
    assert!(stack.exits[0].rest.bottom() < 0.0);

    run_stack(&mut stack, &mut notices, 8.2);
    assert_eq!(stack.exits.len(), 1);
    run_stack(&mut stack, &mut notices, 10.5);
    assert!(stack.exits.is_empty());
}

#[test]
fn new_notice_launches_from_below_and_bumps_existing_notice_even_after_idle_gap() {
    let ctx = Context::default();
    let mut stack = NotificationStack::default();
    let mut notices = vec![Notification::new(
        1,
        "First notice",
        Some(Duration::from_secs(8)),
    )];
    let run = |stack: &mut NotificationStack, notices: &mut Vec<Notification>, time: f64| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let mut slice: Vec<(&mut Notification, Option<&str>)> =
                    notices.iter_mut().map(|n| (n, Some("Undo"))).collect();
                let _ = stack.show(ui.ctx(), Id::unique("bump_test"), 650.0, false, &mut slice);
            },
        );
        output.textures_delta.clear();
    };

    run(&mut stack, &mut notices, 0.0);
    run(&mut stack, &mut notices, 0.5);
    assert!(stack.cards[&1].slot_motion.is_none());

    notices.push(Notification::new(
        2,
        "Second notice",
        Some(Duration::from_secs(8)),
    ));
    run(&mut stack, &mut notices, 5.0);
    let new_motion = stack.cards[&2].slot_motion.unwrap();
    let first_rest_y = stack.cards[&1].last_rest_y.unwrap();
    let second_rest_y = stack.cards[&2].last_rest_y.unwrap();
    assert!(new_motion.y > second_rest_y + HEIGHT);
    assert_eq!(
        stack.cards[&1].slot_motion.unwrap().phase,
        SlotPhase::WaitingForBump
    );

    let mut min_first_y = f32::INFINITY;
    for step in 1..=25 {
        run(&mut stack, &mut notices, 5.0 + step as f64 * 0.016);
        if let Some(motion) = stack.cards[&1].slot_motion {
            min_first_y = min_first_y.min(motion.y);
        }
    }
    assert!(min_first_y < first_rest_y - 2.0);

    run(&mut stack, &mut notices, 5.9);
    assert!(stack.cards[&1].slot_motion.is_none());
    assert!(stack.cards[&2].slot_motion.is_none());
}

#[test]
fn removing_lower_notice_drops_upper_notice_under_gravity_with_landing_bounce() {
    let ctx = Context::default();
    let mut stack = NotificationStack::default();
    let mut notices = vec![
        Notification::new(1, "Upper notice", Some(Duration::from_secs(8))),
        Notification::new(2, "Lower notice", Some(Duration::from_secs(8))),
    ];
    let run = |stack: &mut NotificationStack, notices: &mut Vec<Notification>, time: f64| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let mut slice: Vec<(&mut Notification, Option<&str>)> =
                    notices.iter_mut().map(|n| (n, Some("Undo"))).collect();
                let _ = stack.show(ui.ctx(), Id::unique("drop_test"), 650.0, false, &mut slice);
            },
        );
        output.textures_delta.clear();
    };

    run(&mut stack, &mut notices, 0.0);
    run(&mut stack, &mut notices, 0.5);
    assert!(stack.cards[&1].slot_motion.is_none());

    notices.retain(|n| n.id != 2);
    run(&mut stack, &mut notices, 0.51);
    let target_y = stack.cards[&1].last_rest_y.unwrap();
    assert_eq!(
        stack.cards[&1].slot_motion.unwrap().phase,
        SlotPhase::Falling
    );

    let mut bounced = false;
    for step in 1..=30 {
        run(&mut stack, &mut notices, 0.51 + step as f64 * 0.016);
        if let Some(motion) = stack.cards[&1].slot_motion
            && motion.phase == SlotPhase::BumpSpring
            && motion.y < target_y - 1.0
        {
            bounced = true;
        }
    }
    assert!(bounced);

    run(&mut stack, &mut notices, 1.5);
    assert!(stack.cards[&1].slot_motion.is_none());
}

#[test]
fn vertical_window_resize_shifts_stacked_notices_without_triggering_motion() {
    let ctx = Context::default();
    let mut stack = NotificationStack::default();
    let mut notices = vec![
        Notification::new(1, "Upper notice", Some(Duration::from_secs(8))),
        Notification::new(2, "Lower notice", Some(Duration::from_secs(8))),
    ];
    let run = |stack: &mut NotificationStack,
               notices: &mut Vec<Notification>,
               time: f64,
               height: f32| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, height))),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let mut slice: Vec<(&mut Notification, Option<&str>)> =
                    notices.iter_mut().map(|n| (n, Some("Undo"))).collect();
                let _ = stack.show(ui.ctx(), Id::unique("resize_test"), height, false, &mut slice);
            },
        );
        output.textures_delta.clear();
    };

    run(&mut stack, &mut notices, 0.0, 650.0);
    run(&mut stack, &mut notices, 0.5, 650.0);
    assert!(stack.cards[&1].slot_motion.is_none());
    assert!(stack.cards[&2].slot_motion.is_none());

    run(&mut stack, &mut notices, 0.52, 550.0);
    assert!(stack.cards[&1].slot_motion.is_none());
    assert!(stack.cards[&2].slot_motion.is_none());
    assert!((stack.cards[&2].last_rest_y.unwrap() - (550.0 - BOTTOM_MARGIN - HEIGHT)).abs() < 0.5);

    run(&mut stack, &mut notices, 0.54, 720.0);
    assert!(stack.cards[&1].slot_motion.is_none());
    assert!(stack.cards[&2].slot_motion.is_none());
    assert!((stack.cards[&2].last_rest_y.unwrap() - (720.0 - BOTTOM_MARGIN - HEIGHT)).abs() < 0.5);
}

#[test]
fn reduced_motion_snaps_stacked_notices_and_requests_repaint_on_expiry() {
    let ctx = Context::default();
    ctx.global_style_mut(|style| style.animation_time = 0.0);
    let mut stack = NotificationStack::default();
    let mut notices = vec![Notification::new(
        1,
        "First notice",
        Some(Duration::from_secs(8)),
    )];
    let run = |stack: &mut NotificationStack, notices: &mut Vec<Notification>, time: f64| {
        let mut out = Vec::new();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let mut slice: Vec<(&mut Notification, Option<&str>)> =
                    notices.iter_mut().map(|n| (n, Some("Undo"))).collect();
                out = stack.show(ui.ctx(), Id::unique("reduced_stack"), 650.0, false, &mut slice);
            },
        );
        output.textures_delta.clear();
        (out, output.viewport_output[&ViewportId::ROOT].repaint_delay)
    };

    let (events, _) = run(&mut stack, &mut notices, 0.0);
    assert!(events.is_empty());
    assert!(stack.cards[&1].slot_motion.is_none());

    notices.push(Notification::new(
        2,
        "Second notice",
        Some(Duration::from_secs(8)),
    ));
    let (events, _) = run(&mut stack, &mut notices, 1.0);
    assert!(events.is_empty());
    assert!(stack.cards[&1].slot_motion.is_none());
    assert!(stack.cards[&2].slot_motion.is_none());

    let (events, repaint_delay) = run(&mut stack, &mut notices, 8.2);
    assert_eq!(events, vec![NotificationEvent::Dismissed(1)]);
    assert_eq!(repaint_delay, Duration::ZERO);
    assert!(stack.exits.is_empty());
}

#[test]
fn same_frame_burst_and_cancelled_bump_avoid_overlap_and_phantom_bounce() {
    let ctx = Context::default();
    let mut stack = NotificationStack::default();
    let mut notices = vec![Notification::new(
        1,
        "Existing notice",
        Some(Duration::from_secs(8)),
    )];
    let run = |stack: &mut NotificationStack, notices: &mut Vec<Notification>, time: f64| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let mut slice: Vec<(&mut Notification, Option<&str>)> =
                    notices.iter_mut().map(|n| (n, Some("Undo"))).collect();
                let _ = stack.show(ui.ctx(), Id::unique("burst_test"), 650.0, false, &mut slice);
            },
        );
        output.textures_delta.clear();
    };

    run(&mut stack, &mut notices, 0.0);
    run(&mut stack, &mut notices, 0.5);
    let existing_y = stack.cards[&1].last_rest_y.unwrap();

    notices.push(Notification::new(
        2,
        "Burst one",
        Some(Duration::from_secs(8)),
    ));
    notices.push(Notification::new(
        3,
        "Burst two",
        Some(Duration::from_secs(8)),
    ));
    run(&mut stack, &mut notices, 1.0);
    let y1 = stack.cards[&1].slot_motion.unwrap().y;
    let y2 = stack.cards[&2].slot_motion.unwrap().y;
    let y3 = stack.cards[&3].slot_motion.unwrap().y;
    assert_eq!(y1, existing_y);
    assert!(y2 >= y1 + HEIGHT + STACK_GAP);
    assert!(y3 >= y2 + HEIGHT + STACK_GAP);

    notices.retain(|n| n.id == 1);
    run(&mut stack, &mut notices, 1.016);
    assert!(stack.cards[&1].slot_motion.is_none());
}

#[test]
fn persistent_error_ahead_of_expiring_notices_does_not_block_timer_chain() {
    let ctx = Context::default();
    let mut stack = NotificationStack::default();
    let mut notices = vec![
        Notification::error(1, "Disk full"),
        Notification::new(2, "First expiring", Some(Duration::from_secs(8))),
        Notification::new(3, "Second expiring", Some(Duration::from_secs(8))),
    ];
    let run = |stack: &mut NotificationStack, notices: &mut Vec<Notification>, time: f64| {
        let mut out = Vec::new();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let mut slice: Vec<(&mut Notification, Option<&str>)> =
                    notices.iter_mut().map(|n| (n, Some("Undo"))).collect();
                out = stack.show(
                    ui.ctx(),
                    Id::unique("error_chain_test"),
                    650.0,
                    false,
                    &mut slice,
                );
            },
        );
        output.textures_delta.clear();
        out
    };

    assert!(run(&mut stack, &mut notices, 0.0).is_empty());
    assert!(run(&mut stack, &mut notices, 7.5).is_empty());
    let events = run(&mut stack, &mut notices, 8.1);
    assert_eq!(events, vec![NotificationEvent::Dismissed(2)]);
    notices.retain(|n| n.id != 2);

    assert!(run(&mut stack, &mut notices, 8.2).is_empty());
    assert!(run(&mut stack, &mut notices, 11.8).is_empty());
    let events = run(&mut stack, &mut notices, 12.3);
    assert_eq!(events, vec![NotificationEvent::Dismissed(3)]);
    notices.retain(|n| n.id != 3);

    assert!(run(&mut stack, &mut notices, 60.0).is_empty());
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].id, 1);
}
