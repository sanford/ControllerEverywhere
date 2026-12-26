use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn with_pad() -> Engine {
    let mut e = Engine::default();
    e.input(Input::Connected { pad: 1, name: "test".into() }, ms(0));
    e
}

fn press(e: &mut Engine, button: Button, down: bool, at: u64) {
    e.input(Input::Button { pad: 1, button, down }, ms(at));
}

fn axis(e: &mut Engine, axis: Axis, value: f32, at: u64) {
    e.input(Input::Axis { pad: 1, axis, value }, ms(at));
}

const L: Hold = Hold::LeftClick;

#[test]
fn a_clicks() {
    let mut e = with_pad();
    press(&mut e, Button::South, true, 0);
    press(&mut e, Button::South, false, 9);
    assert_eq!(e.take(), [Out::Hold { what: L, down: true }, Out::Hold { what: L, down: false }]);
}

#[test]
fn two_buttons_on_one_click_let_go_with_the_last() {
    let mut e = with_pad();
    press(&mut e, Button::South, true, 0);
    axis(&mut e, Axis::RightTrigger, 1.0, 1);
    press(&mut e, Button::South, false, 2);
    assert_eq!(e.take(), [Out::Hold { what: L, down: true }]);
    axis(&mut e, Axis::RightTrigger, 0.0, 3);
    assert_eq!(e.take(), [Out::Hold { what: L, down: false }]);
}

#[test]
fn back_and_start_pause_and_nothing_else() {
    let mut e = with_pad();
    press(&mut e, Button::South, true, 0);
    press(&mut e, Button::Back, true, 1);
    press(&mut e, Button::Start, true, 2);
    press(&mut e, Button::Back, false, 3);
    press(&mut e, Button::Start, false, 4);
    press(&mut e, Button::South, false, 5);
    assert_eq!(e.take(), [Out::Hold { what: L, down: true }, Out::Hold { what: L, down: false }, Out::Paused { pad: Some(1), paused: true }]);
    // Paused: nothing comes out.
    press(&mut e, Button::East, true, 6);
    axis(&mut e, Axis::LeftX, 1.0, 6);
    e.tick(ms(20));
    assert_eq!(e.take(), []);
    // Resumed with a button still down from before: it stays quiet.
    press(&mut e, Button::Start, true, 21);
    press(&mut e, Button::Back, true, 22);
    press(&mut e, Button::Start, false, 23);
    press(&mut e, Button::Back, false, 24);
    press(&mut e, Button::East, false, 25);
    assert_eq!(e.take(), [Out::Paused { pad: Some(1), paused: false }]);
    // And each works alone again.
    press(&mut e, Button::Back, true, 30);
    press(&mut e, Button::Back, false, 31);
    assert_eq!(e.take(), [Out::Tap(Tap::Escape)]);
}

#[test]
fn dropping_out_mid_press_twice_leaves_nothing_held() {
    let mut e = Engine::default();
    for at in [0, 1000] {
        e.input(Input::Connected { pad: 1, name: "test".into() }, ms(at));
        press(&mut e, Button::South, true, at + 1);
        press(&mut e, Button::Up, true, at + 2);
        e.input(Input::Disconnected { pad: 1 }, ms(at + 3));
        assert_eq!(e.held().count(), 0);
        let out = e.take();
        assert_eq!(out.iter().filter(|o| matches!(o, Out::Hold { down: true, .. })).count(), 2);
        assert_eq!(out.iter().filter(|o| matches!(o, Out::Hold { down: false, .. })).count(), 2);
    }
}

fn clicks(e: &mut Engine) -> usize {
    e.take().iter().filter(|o| **o == Out::Hold { what: L, down: true }).count()
}

#[test]
fn a_trigger_that_only_reaches_10_percent_clicks_once_a_pull() {
    let mut e = with_pad();
    for pull in 0..20 {
        for v in [0.0, 0.03, 0.06, 0.09, 0.1, 0.1, 0.07, 0.03, 0.0] {
            axis(&mut e, Axis::RightTrigger, v, 0);
        }
        assert_eq!(clicks(&mut e), 1, "pull {pull}");
        assert_eq!(e.held().count(), 0);
    }
}

#[test]
fn a_full_trigger_clicks_once_a_pull() {
    let mut e = with_pad();
    for pull in 0..20 {
        for v in (0..=50).chain((0..50).rev()) {
            axis(&mut e, Axis::RightTrigger, v as f32 / 50.0, 0);
        }
        assert_eq!(clicks(&mut e), 1, "pull {pull}");
    }
}

#[test]
fn a_trigger_resting_at_5_percent_never_clicks() {
    let mut e = with_pad();
    for n in 0..1000 {
        axis(&mut e, Axis::RightTrigger, if n % 2 == 0 { 0.05 } else { 0.02 }, n);
    }
    assert_eq!(clicks(&mut e), 0);
}

#[test]
fn a_trigger_whose_stop_was_closed_works_from_the_third_pull() {
    let mut e = with_pad();
    axis(&mut e, Axis::RightTrigger, 1.0, 0);
    axis(&mut e, Axis::RightTrigger, 0.0, 0);
    assert_eq!(clicks(&mut e), 1);
    let mut counts = Vec::new();
    for _ in 0..4 {
        axis(&mut e, Axis::RightTrigger, 0.12, 0);
        axis(&mut e, Axis::RightTrigger, 0.0, 0);
        counts.push(clicks(&mut e));
    }
    assert_eq!(counts, [0, 0, 1, 1]);
}

/// A real Switch 2 Pro d-pad, where 11 of 21 presses also touched a neighbour.
#[test]
fn a_leaky_dpad_gives_one_direction_a_press() {
    let raw = include_str!("../../../docs/test-runs/0.1-switch2-dpad-raw.txt");
    let bits = [(1u8, Button::Down), (2, Button::Right), (4, Button::Left), (8, Button::Up)];
    let mut e = with_pad();
    let (mut was, mut meant, mut got, mut now) = (0u8, Vec::new(), Vec::new(), 0u64);
    for line in raw.lines() {
        let mut words = line.split_whitespace();
        let (Some(at), Some(_), Some(byte)) = (words.next().and_then(|w| w.parse::<f64>().ok()), words.next(), words.next()) else { continue };
        // The upper half is other buttons.
        let Ok(is) = u8::from_str_radix(byte, 16).map(|b| b & 0x0f) else { continue };
        let to = (at * 1000.0) as u64;
        while now < to {
            e.tick(ms(now));
            now += 4;
        }
        if was == 0 && is != 0 {
            meant.push(bits.iter().find(|b| is & b.0 != 0).unwrap().1);
        }
        for (bit, button) in bits {
            if (was ^ is) & bit != 0 {
                press(&mut e, button, is & bit != 0, to);
            }
        }
        was = is;
        got.extend(e.take());
    }
    let went: Vec<_> = got
        .iter()
        .filter_map(|o| match o {
            Out::Hold { what: Hold::Up, down: true } => Some(Button::Up),
            Out::Hold { what: Hold::Down, down: true } => Some(Button::Down),
            Out::Hold { what: Hold::Left, down: true } => Some(Button::Left),
            Out::Hold { what: Hold::Right, down: true } => Some(Button::Right),
            _ => None,
        })
        .collect();
    assert_eq!(meant.len(), 21);
    assert_eq!(went, meant);
    assert_eq!(e.held().count(), 0);
}

#[test]
fn arrows_repeat_and_clicks_dont() {
    let mut e = with_pad();
    press(&mut e, Button::Down, true, 0);
    press(&mut e, Button::South, true, 0);
    for t in 0..=1000 {
        e.tick(ms(t));
    }
    let out = e.take();
    assert_eq!(out.iter().filter(|o| **o == Out::Repeat(Hold::Down)).count(), 14);
    assert_eq!(out.iter().filter(|o| matches!(o, Out::Repeat(_))).count(), 14);
}

fn travel(e: &mut Engine, from: u64, to: u64) -> f32 {
    for t in (from..to).step_by(4) {
        e.tick(ms(t));
    }
    e.take().iter().map(|o| if let Out::Move { dx, dy } = o { dx.hypot(*dy) } else { 0.0 }).sum()
}

#[test]
fn the_pointer_is_still_at_rest_slow_near_it_and_slower_with_the_trigger() {
    let mut e = with_pad();
    axis(&mut e, Axis::LeftX, 0.1, 0);
    assert_eq!(travel(&mut e, 0, 200), 0.0);
    axis(&mut e, Axis::LeftX, 0.4, 200);
    let gentle = travel(&mut e, 200, 400);
    axis(&mut e, Axis::LeftX, 1.0, 400);
    let full = travel(&mut e, 400, 600);
    axis(&mut e, Axis::LeftTrigger, 1.0, 600);
    let precise = travel(&mut e, 600, 800);
    assert!(gentle > 0.0 && gentle * 5.0 < full, "{gentle} {full}");
    assert!((precise / full - 0.25).abs() < 0.03, "{precise} {full}");
}

#[test]
fn waking_from_sleep_doesnt_throw_the_pointer() {
    let mut e = with_pad();
    axis(&mut e, Axis::LeftX, 1.0, 0);
    e.tick(ms(3_600_000));
    let Out::Move { dx, .. } = e.take()[0] else { panic!() };
    assert!(dx < 150.0);
}

/// Whatever happens, in any order: every release follows a press, nothing is
/// pressed twice, pausing lets go of everything, and so does the end.
#[test]
fn nothing_is_ever_left_held() {
    use Button::*;
    let buttons = [South, East, West, North, Back, Start, Guide, LeftStick, RightStick, LeftShoulder, RightShoulder, Up, Down, Left, Right, Touchpad];
    let axes = [Axis::LeftX, Axis::LeftY, Axis::RightX, Axis::RightY, Axis::LeftTrigger, Axis::RightTrigger];
    let run = |seed: u64| {
        let mut r = seed;
        let mut next = move |n: u64| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            r % n
        };
        let (mut e, mut held, mut all, mut now) = (Engine::default(), BTreeSet::new(), Vec::new(), 0);
        for step in 0..10_000 {
            now += next(30);
            let pad = next(3) as PadId;
            match next(100) {
                0..3 => e.input(Input::Connected { pad, name: String::new() }, ms(now)),
                3..5 => e.input(Input::Disconnected { pad }, ms(now)),
                5..7 => {
                    let to = next(2) == 0;
                    e.pause(to, None);
                }
                7..60 => e.input(Input::Button { pad, button: buttons[next(16) as usize], down: next(2) == 0 }, ms(now)),
                60..85 => e.input(Input::Axis { pad, axis: axes[next(6) as usize], value: next(2001) as f32 / 1000.0 - 1.0 }, ms(now)),
                _ => e.tick(ms(now)),
            }
            for o in e.take() {
                match o {
                    Out::Hold { what, down: true } => assert!(held.insert(what), "{what:?} pressed twice, step {step}"),
                    Out::Hold { what, down: false } => assert!(held.remove(&what), "{what:?} let go twice, step {step}"),
                    Out::Repeat(what) => assert!(held.contains(&what), "{what:?} repeated while up, step {step}"),
                    _ => {}
                }
                all.push(o);
            }
            assert!(held.iter().copied().eq(e.held()));
            assert!(!e.paused() || held.is_empty(), "held while paused, step {step}");
        }
        for pad in 0..3 {
            e.input(Input::Disconnected { pad }, ms(now));
        }
        assert_eq!(e.held().count(), 0);
        all
    };
    for seed in 1..=20 {
        assert_eq!(run(seed), run(seed), "a replay came out differently");
    }
}
