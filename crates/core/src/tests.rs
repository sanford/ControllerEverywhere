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
    let buttons = [South, East, West, North, Back, Start, Guide, LeftStick, RightStick, LeftShoulder, RightShoulder, Up, Down, Left, Right, Touchpad, UpperLeftPaddle, UpperRightPaddle, LowerLeftPaddle, LowerRightPaddle];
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
                5 => {
                    let (b, a) = (buttons[next(buttons.len() as u64) as usize], Action::ALL[next(18) as usize].0);
                    if next(4) == 0 {
                        e.settings.buttons = Buttons::from_saved(Hands::ALL[next(3) as usize].0, &Default::default());
                    }
                    e.settings.buttons.set(b, a);
                }
                6 => {
                    let to = next(2) == 0;
                    e.pause(to, None);
                }
                7..60 => e.input(Input::Button { pad, button: buttons[next(buttons.len() as u64) as usize], down: next(2) == 0 }, ms(now)),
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

fn stick(e: &mut Engine, x: f32, y: f32, at: u64) {
    axis(e, Axis::LeftX, x, at);
    axis(e, Axis::LeftY, y, at);
    e.tick(ms(at));
}

fn typed(e: &mut Engine) -> String {
    e.take().into_iter().filter_map(|o| if let Out::Type(c) = o { Some(c) } else { None }).collect()
}

fn push(e: &mut Engine, button: Button, at: u64) {
    press(e, button, true, at);
    press(e, button, false, at + 5);
}

/// Typing somewhere that isn't private.
fn open() -> Engine {
    let mut e = with_pad();
    push(&mut e, Button::LeftStick, 0);
    e.typing_into(false);
    e.tick(ms(6));
    e
}

/// Goes to each letter with the d-pad and presses A, a space being Y.
fn spell(e: &mut Engine, what: &str, at: &mut u64) {
    for c in what.chars() {
        if c == ' ' {
            *at += 10;
            push(e, Button::North, *at);
            continue;
        }
        let small = c.to_ascii_lowercase();
        let (row, column) = (0..ROWS).flat_map(|r| (0..COLUMNS).map(move |c| (r, c))).find(|(r, c)| key(*r, *c, false, false) == small).unwrap();
        while e.typing().unwrap().row != row {
            *at += 200;
            push(e, if e.typing().unwrap().row < row { Button::Down } else { Button::Up }, *at);
        }
        while e.typing().unwrap().column != column {
            *at += 200;
            push(e, Button::Right, *at);
        }
        if c.is_ascii_uppercase() != e.typing().unwrap().capitals && c.is_ascii_alphabetic() {
            *at += 200;
            push(e, Button::RightStick, *at);
        }
        *at += 200;
        push(e, Button::South, *at);
    }
}

/// What's in the box after all of that.
fn text(out: Vec<Out>) -> String {
    let mut s = String::new();
    for o in out {
        match o {
            Out::Type(c) => s.push(c),
            Out::Tap(Tap::Backspace) | Out::Hold { what: Hold::Backspace, down: true } | Out::Repeat(Hold::Backspace) => _ = s.pop(),
            Out::Tap(Tap::Enter) => s.push('\n'),
            _ => {}
        }
    }
    s
}

#[test]
fn everything_on_a_keyboard_can_be_typed() {
    let (mut all, mut at) = (String::new(), 0);
    for shift in [false, true] {
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let mut e = open();
                (0..row).for_each(|_| { at += 200; push(&mut e, Button::Down, at) });
                (0..column).for_each(|_| { at += 200; push(&mut e, Button::Right, at) });
                if shift {
                    push(&mut e, Button::RightStick, at + 10);
                }
                push(&mut e, Button::South, at + 50);
                all.push_str(&typed(&mut e));
            }
        }
    }
    for c in '!'..='~' {
        assert_eq!(all.matches(c).count(), 1, "{c:?}");
    }
}

#[test]
fn a_flick_moves_one_and_a_hold_keeps_going_faster_the_further_it_is() {
    let went = |x: f32, hold: u64| {
        let mut e = open();
        for t in (10..10 + hold).step_by(4) {
            stick(&mut e, x, 0.1, t);
        }
        stick(&mut e, 0.0, 0.0, 10 + hold);
        e.typing().unwrap().column
    };
    assert_eq!((went(1.0, 120), went(0.6, 120), went(-1.0, 120)), (1, 1, COLUMNS - 1));
    assert!(went(1.0, 900) > went(0.6, 900) + 3, "{} {}", went(1.0, 900), went(0.6, 900));
    assert!(went(0.6, 900) > 2);
}

#[test]
fn a_thumb_thats_not_quite_straight_stays_on_its_row() {
    let mut e = open();
    for t in 0..150 {
        stick(&mut e, 0.8, if t % 2 == 0 { 0.5 } else { -0.7 }, 10 + t * 4);
        assert_eq!(e.typing().unwrap().row, 0);
    }
}

#[test]
fn bumpers_move_along_the_words_and_a_takes_whats_lit() {
    let (mut e, mut at) = (open(), 0);
    spell(&mut e, "th", &mut at);
    let t = e.typing().unwrap();
    assert_eq!((t.word.as_str(), t.words.join(" ").as_str(), t.chosen), ("th", "the that this that's", None));
    push(&mut e, Button::RightShoulder, at + 10);
    push(&mut e, Button::RightShoulder, at + 20);
    assert_eq!(e.typing().unwrap().chosen, Some(2));
    push(&mut e, Button::South, at + 30);
    at += 100;
    // The space comes with the next word, and not before a comma.
    assert_eq!(e.typing().unwrap().word, "that");
    spell(&mut e, "is", &mut at);
    push(&mut e, Button::RightShoulder, at + 10);
    push(&mut e, Button::South, at + 20);
    at += 100;
    let words = text(e.take());
    assert!(words.starts_with("that is"), "{words}");
    spell(&mut e, ",", &mut at);
    assert_eq!(e.take(), [Out::Type(',')]);
}

#[test]
fn nothing_typed_changes_unless_a_word_is_picked_and_theres_a_way_back() {
    let (mut e, mut at) = (open(), 0);
    spell(&mut e, "say teh", &mut at);
    let before = e.take();
    assert!(before.iter().all(|o| matches!(o, Out::Type(_))), "typing only ever adds");
    assert_eq!(e.typing().unwrap().words[0], "the");
    push(&mut e, Button::RightShoulder, at + 10);
    push(&mut e, Button::South, at + 20);
    let picked = e.take();
    assert_eq!(text([before.clone(), picked.clone()].concat()), "say the");
    assert_eq!(e.typing().unwrap().words[0], "teh");
    push(&mut e, Button::RightShoulder, at + 30);
    push(&mut e, Button::South, at + 35);
    let back = e.take();
    assert_eq!(text([before, picked, back].concat()), "say teh");
    assert_eq!(e.typing().unwrap().word, "teh");
    assert_eq!(e.typing().unwrap().words[0], "the");
    // X only ever deletes one.
    push(&mut e, Button::West, at + 40);
    assert_eq!(e.take()[0], Out::Hold { what: Hold::Backspace, down: true });
    assert_eq!(e.typing().unwrap().word, "te");
}

#[test]
fn sentences_start_with_a_capital_unless_told_not_to() {
    let (mut e, mut at) = (open(), 0);
    spell(&mut e, "Hi. ", &mut at);
    assert!(e.typing().unwrap().capitals && !e.typing().unwrap().more);
    push(&mut e, Button::RightStick, at + 10);
    assert!(!e.typing().unwrap().capitals);
    at += 100;
    spell(&mut e, "a. ", &mut at);
    push(&mut e, Button::South, at + 300);
    push(&mut e, Button::South, at + 310);
    assert_eq!(text(e.take()), "Hi. a. ..", "only letters have one");
}

#[test]
fn a_password_is_never_guessed_at_and_an_address_isnt_a_word() {
    let mut e = with_pad();
    push(&mut e, Button::LeftStick, 0);
    let mut at = 0;
    spell(&mut e, "th", &mut at);
    let t = e.typing().unwrap();
    assert!(t.private && !t.off && t.words.is_empty() && t.word.is_empty(), "until it's known");
    push(&mut e, Button::Up, at + 10);
    assert_eq!(e.typing().unwrap().chosen, None);
    e.typing_into(true);
    assert!(e.typing().unwrap().off);
    e.typing_into(false);
    assert_eq!(e.typing().unwrap().word, "", "nothing from before");
    spell(&mut e, "me@th", &mut at);
    assert_eq!(e.typing().unwrap().words, [""; 0]);
    spell(&mut e, " th", &mut at);
    assert_eq!(e.typing().unwrap().words.len(), WORDS);
    e.text_moved();
    assert_eq!(e.typing().unwrap().words, [""; 0]);
    e.settings.suggest = false;
    e.typing_into(false);
    spell(&mut e, "th", &mut at);
    assert_eq!(e.typing().unwrap().words, [""; 0]);
}

#[test]
fn up_reaches_the_words_and_b_steps_back_before_it_closes() {
    let (mut e, mut at) = (open(), 0);
    push(&mut e, Button::Up, 5);
    assert_eq!(e.typing().unwrap().chosen, None, "there are none yet");
    spell(&mut e, "a", &mut at);
    push(&mut e, Button::Up, at + 200);
    push(&mut e, Button::Right, at + 400);
    assert_eq!(e.typing().unwrap().chosen, Some(1));
    push(&mut e, Button::East, at + 500);
    assert_eq!(e.typing().unwrap().chosen, None);
    push(&mut e, Button::East, at + 600);
    assert!(e.typing().is_none());
}

#[test]
fn up_starts_at_the_word_as_typed_and_a_sends_it_whatever_it_is() {
    for what in ["hel", "zxqv", "teh", "me@th", "a1", "?"] {
        let (mut e, mut at) = (open(), 0);
        spell(&mut e, what, &mut at);
        assert_eq!(e.typing().unwrap().word, what);
        while e.typing().unwrap().chosen.is_none() {
            at += 200;
            push(&mut e, Button::Up, at);
        }
        assert_eq!(e.typing().unwrap().chosen, Some(0));
        push(&mut e, Button::South, at + 10);
        let sent = e.take();
        assert_eq!(text(sent.clone()), what);
        let t = e.typing().unwrap();
        assert!(t.chosen.is_none() && t.done, "ready for the next");
        // The space comes with it, just the once.
        let mut twin = open();
        let mut then = 0;
        spell(&mut twin, what, &mut then);
        twin.clicked(Click::Word(0), ms(then));
        twin.clicked(Click::Space, ms(then));
        twin.clicked(Click::Key(0, 0), ms(then));
        let a = if what == "?" { "A" } else { "a" };
        assert_eq!(text(twin.take()), format!("{what} {a}"));
        e.clicked(Click::Key(0, 0), ms(at + 20));
        e.clicked(Click::Key(0, 1), ms(at + 30));
        assert_eq!(text([sent, e.take()].concat()), format!("{what} {a}b"));
        for left in [" a", " ", ""] {
            e.clicked(Click::Delete(true), ms(at + 40));
            e.clicked(Click::Delete(false), ms(at + 50));
            assert_eq!(e.take().len(), 2, "X is one letter, or the space: {left:?}");
        }
        assert_eq!(e.typing().unwrap().word, what);
        assert!(!e.typing().unwrap().done);
    }
}

#[test]
fn the_triggers_jump_to_numbers_and_symbols_and_back() {
    let (mut e, mut at) = (open(), 0);
    spell(&mut e, "p", &mut at);
    for t in [Axis::LeftTrigger, Axis::LeftTrigger, Axis::LeftTrigger, Axis::RightTrigger, Axis::RightTrigger] {
        at += 100;
        axis(&mut e, t, 1.0, at);
        axis(&mut e, t, 0.0, at + 10);
        push(&mut e, Button::South, at + 20);
    }
    assert_eq!(typed(&mut e), "p1p1!p");
}

#[test]
fn typing_stops_the_pointer_and_closing_doesnt_throw_it() {
    let mut e = with_pad();
    push(&mut e, Button::LeftStick, 0);
    stick(&mut e, 1.0, 0.0, 10);
    push(&mut e, Button::East, 20);
    e.tick(ms(40));
    assert!(e.typing().is_none());
    assert_eq!(e.take(), [], "the stick is still out");
    stick(&mut e, 0.0, 0.0, 50);
    stick(&mut e, 1.0, 0.0, 60);
    assert!(matches!(e.take()[..], [Out::Move { .. }]));
}

#[test]
fn capitals_by_a_press_and_a_lock_by_holding() {
    let mut e = open();
    let mut at = 100;
    let mut run = |e: &mut Engine, what: &str| {
        for w in what.chars() {
            at += 20;
            match w {
                '(' => press(e, Button::RightStick, true, at),
                ')' => press(e, Button::RightStick, false, at),
                '[' => e.clicked(Click::Capitals(true), ms(at)),
                ']' => e.click_ended(ms(at)),
                '_' => at += 1000,
                _ => push(e, Button::South, at),
            }
            e.tick(ms(at + 6));
        }
        typed(e)
    };
    assert_eq!(run(&mut e, "()aa"), "Aa", "a press is for one letter");
    assert_eq!(run(&mut e, "()()a"), "a", "and another turns it off");
    assert_eq!(run(&mut e, "(_a"), "A", "locked while it's still held");
    assert!(e.typing().unwrap().locked);
    assert_eq!(run(&mut e, ")aa()a"), "AAa", "until a press");
    assert_eq!(run(&mut e, "(_)(_)a"), "a", "however long that press is");
    assert_eq!(run(&mut e, "[]aa[_]aa[]a"), "AaAAa", "the same with a mouse");
    assert!(!e.click_held());
}

#[test]
fn backspace_repeats_and_is_let_go_of_however_typing_ends() {
    for how in 0..4 {
        let mut e = with_pad();
        push(&mut e, Button::LeftStick, 0);
        press(&mut e, Button::West, true, 10);
        e.tick(ms(500));
        assert_eq!(e.take(), [Out::Hold { what: Hold::Backspace, down: true }, Out::Repeat(Hold::Backspace)]);
        match how {
            0 => press(&mut e, Button::West, false, 510),
            1 => e.stop_typing(),
            2 => e.pause(true, None),
            _ => e.input(Input::Disconnected { pad: 1 }, ms(510)),
        }
        assert_eq!(e.take()[0], Out::Hold { what: Hold::Backspace, down: false }, "{how}");
        assert_eq!(e.held().count(), 0);
        assert_eq!(e.typing().is_some(), how == 0);
    }
}

#[test]
fn a_drag_ends_as_the_keyboard_opens_and_menu_is_enter() {
    let mut e = with_pad();
    axis(&mut e, Axis::RightTrigger, 1.0, 0);
    push(&mut e, Button::LeftStick, 10);
    assert_eq!(e.take(), [Out::Hold { what: L, down: true }, Out::Hold { what: L, down: false }]);
    axis(&mut e, Axis::RightTrigger, 0.0, 20);
    push(&mut e, Button::Start, 30);
    push(&mut e, Button::North, 40);
    assert_eq!(e.take(), [Out::Tap(Tap::Enter), Out::Type(' ')]);
}

#[test]
fn back_buttons_click_and_open_the_keyboard_and_type() {
    let mut e = with_pad();
    push(&mut e, Button::UpperLeftPaddle, 0);
    push(&mut e, Button::UpperRightPaddle, 10);
    push(&mut e, Button::LowerRightPaddle, 20);
    let click = |what| [Out::Hold { what, down: true }, Out::Hold { what, down: false }];
    assert_eq!(e.take(), [click(L), click(Hold::RightClick), click(Hold::Enter)].concat());
    push(&mut e, Button::LowerLeftPaddle, 30);
    assert!(e.typing().is_some());
    push(&mut e, Button::UpperLeftPaddle, 40);
    push(&mut e, Button::UpperRightPaddle, 50);
    push(&mut e, Button::LowerRightPaddle, 60);
    assert!(matches!(e.take()[..], [Out::Type(_), Out::Type(' '), Out::Tap(Tap::Enter)]));
    push(&mut e, Button::LowerLeftPaddle, 70);
    assert!(e.typing().is_none());
    assert_eq!(e.take(), []);
}

/// Opened by one and closed by the other, with a click held across both.
#[test]
fn a_back_button_held_as_the_keyboard_opens_is_let_go() {
    let mut e = with_pad();
    press(&mut e, Button::UpperLeftPaddle, true, 0);
    push(&mut e, Button::LowerLeftPaddle, 10);
    assert_eq!(e.take(), [Out::Hold { what: L, down: true }, Out::Hold { what: L, down: false }]);
    push(&mut e, Button::LeftStick, 20);
    press(&mut e, Button::UpperLeftPaddle, false, 30);
    assert!(e.typing().is_none());
    assert_eq!(e.take(), []);
}

#[test]
fn a_mouse_can_do_all_of_it() {
    let (mut e, mut at) = (open(), 0);
    let mut click = |e: &mut Engine, c| {
        at += 1000;
        e.clicked(c, ms(at));
    };
    for c in [Click::Capitals(true), Click::Capitals(false), Click::Key(0, 7), Click::Key(0, 8), Click::Space, Click::Key(1, 6), Click::Key(0, 4), Click::Press, Click::Delete(true), Click::Delete(false)] {
        click(&mut e, c);
    }
    let sent = e.take();
    assert_eq!(sent.iter().filter(|o| matches!(o, Out::Hold { .. })).count(), 2, "pressed and let go");
    assert_eq!(text(sent), "Hi te");
    assert_eq!(e.typing().unwrap().word, "te");
    click(&mut e, Click::Word(9));
    assert_eq!(e.take(), [], "there's no such word");
    let want = e.typing().unwrap().words[1].clone();
    click(&mut e, Click::Word(2));
    assert_eq!(format!("te{}", text(e.take())), want);
    click(&mut e, Click::Jump(NUMBERS));
    click(&mut e, Click::Press);
    assert_eq!(typed(&mut e), " 1");
    // Held, it goes on, and closing lets go.
    e.clicked(Click::Delete(true), ms(90_000));
    assert!(e.click_held() && e.busy());
    for t in 0..400 {
        e.tick(ms(90_000 + t * 4));
    }
    assert!(e.take().iter().filter(|o| matches!(o, Out::Repeat(Hold::Backspace))).count() > 3);
    e.clicked(Click::Along(true), ms(92_000));
    e.clicked(Click::Close, ms(92_001));
    assert!(e.typing().is_none() && !e.click_held());
    assert_eq!(e.take(), [Out::Hold { what: Hold::Backspace, down: false }]);
    e.clicked(Click::Key(0, 0), ms(92_002));
    assert_eq!(e.take(), [], "it's closed");
}

#[test]
fn the_left_stick_opens_and_closes_and_the_right_one_always_scrolls() {
    let mut e = with_pad();
    stick(&mut e, 0.5, 0.0, 0);
    push(&mut e, Button::LeftStick, 10);
    e.typing_into(false);
    e.take();
    e.tick(ms(400));
    assert_eq!(e.typing().unwrap().column, 0, "pressing the stick pushes it too");
    stick(&mut e, 0.0, 0.0, 410);
    axis(&mut e, Axis::RightY, 1.0, 420);
    e.tick(ms(430));
    assert!(matches!(e.take()[..], [Out::Scroll { dx: 0.0, dy }] if dy > 0.0));
    assert_eq!(e.typing().unwrap().row, 0);
    axis(&mut e, Axis::RightY, 0.0, 440);
    push(&mut e, Button::LeftStick, 500);
    assert!(e.typing().is_none());
    push(&mut e, Button::North, 600);
    assert_eq!(e.take(), [], "Y is free");
}

#[test]
fn view_and_the_right_stick_move_the_keyboard_a_step_at_a_time() {
    let mut e = open();
    let right = |e: &mut Engine, x, y, at: u64| {
        axis(e, Axis::RightX, x, at);
        axis(e, Axis::RightY, y, at);
        e.tick(ms(at + 1));
    };
    press(&mut e, Button::Back, true, 0);
    e.tick(ms(5));
    assert!(!e.typing().unwrap().moving, "not for a tap");
    e.tick(ms(200));
    assert!(e.typing().unwrap().moving);
    for (x, y, way) in [(0.0, 1.0, (0, 1)), (1.0, 0.2, (1, 0)), (-0.7, -0.7, (-1, -1))] {
        for t in 0..20 {
            right(&mut e, x, y, 210 + t);
        }
        assert_eq!(e.shoves(), [way], "once a push");
        right(&mut e, 0.0, 0.0, 240);
    }
    right(&mut e, 0.0, 1.0, 250);
    press(&mut e, Button::Back, false, 260);
    e.tick(ms(270));
    assert_eq!(e.take(), [], "neither Escape nor scrolling");
    assert!(!e.typing().unwrap().moving);
    right(&mut e, 0.0, 0.0, 280);
    right(&mut e, 0.0, 1.0, 290);
    assert!(matches!(e.take()[..], [Out::Scroll { .. }]));
    right(&mut e, 0.0, 0.0, 300);
    push(&mut e, Button::Back, 310);
    assert_eq!(e.take(), [Out::Tap(Tap::Escape)]);
}

fn chosen(changes: &[(Button, Action)]) -> Engine {
    let mut e = with_pad();
    for (b, a) in changes {
        assert!(e.settings.buttons.set(*b, *a), "{b:?} {a:?}");
    }
    e
}

#[test]
fn a_button_does_what_its_been_chosen_to() {
    let mut e = chosen(&[(Button::North, Action::Keyboard), (Button::LeftTrigger, Action::RightClick), (Button::LeftShoulder, Action::Slow), (Button::Up, Action::Escape), (Button::LeftStick, Action::Nothing)]);
    axis(&mut e, Axis::LeftTrigger, 1.0, 0);
    axis(&mut e, Axis::LeftTrigger, 0.0, 1);
    push(&mut e, Button::Up, 10);
    e.tick(ms(100));
    let r = Hold::RightClick;
    assert_eq!(e.take(), [Out::Hold { what: r, down: true }, Out::Hold { what: r, down: false }, Out::Tap(Tap::Escape)]);
    // A bumper slows as much as the trigger did all the way in.
    stick(&mut e, 0.5, 0.0, 200);
    e.take();
    let quick = travel(&mut e, 200, 300);
    press(&mut e, Button::LeftShoulder, true, 300);
    let slow = travel(&mut e, 300, 400);
    assert!((slow / quick - 0.25).abs() < 0.05, "{slow} of {quick}");
    press(&mut e, Button::LeftShoulder, false, 400);
    stick(&mut e, 0.0, 0.0, 400);
    push(&mut e, Button::North, 410);
    assert!(e.typing().is_some());
    push(&mut e, Button::LeftStick, 420);
    assert!(e.typing().is_some(), "it's been told to do nothing");
    push(&mut e, Button::East, 430);
    assert!(e.typing().is_none());
}

/// Whatever they do, they still pause, and nothing comes out on the way.
#[test]
fn view_and_menu_always_pause() {
    for action in Action::ALL.map(|a| a.0) {
        let mut e = chosen(&[(Button::Back, action), (Button::Start, action)]);
        press(&mut e, Button::Back, true, 0);
        press(&mut e, Button::Start, true, 10);
        press(&mut e, Button::Start, false, 20);
        press(&mut e, Button::Back, false, 30);
        assert_eq!(e.take(), [Out::Paused { pad: Some(1), paused: true }], "{action:?}");
        assert!(e.typing().is_none());
    }
    let mut e = chosen(&[(Button::Start, Action::Click)]);
    push(&mut e, Button::Start, 0);
    assert_eq!(e.take(), [Out::Hold { what: L, down: true }, Out::Hold { what: L, down: false }]);
}

#[test]
fn something_always_clicks() {
    let mut b = Buttons::default();
    assert!(b.set(Button::RightTrigger, Action::Slow));
    assert!(!b.set(Button::South, Action::Enter), "a paddle isn't enough, since not every controller has one");
    assert_eq!(b.get(Button::South), Action::Click);
    assert!(b.set(Button::LeftShoulder, Action::Click) && b.set(Button::South, Action::Enter));
    assert_eq!(Buttons::from_saved(Hands::Both, &b.saved()), b);
    assert_eq!(b.saved().len(), 3, "only what's changed");
    // A file made by hand, or by a newer version.
    let odd = [("south", "nothing"), ("right-trigger", "nothing"), ("east", "dance"), ("elbow", "click")];
    let odd = Buttons::from_saved(Hands::Both, &odd.map(|(b, a)| (b.to_string(), a.to_string())).into());
    assert_eq!((odd.get(Button::South), odd.get(Button::RightTrigger), odd.get(Button::East)), (Action::Click, Action::Nothing, Action::RightClick));
}

/// The same test for either hand, by what's in the same place.
fn one_handed(hands: Hands, test: impl Fn(Engine, &dyn Fn(Button) -> Button, Axis, Axis)) {
    let mut e = with_pad();
    e.settings.buttons = Buttons::from_saved(hands, &Default::default());
    let all = [Button::LeftShoulder, Button::LeftStick, Button::Up, Button::Down, Button::Left, Button::Right, Button::Back, Button::UpperLeftPaddle, Button::LowerLeftPaddle, Button::RightShoulder, Button::RightStick, Button::North, Button::South, Button::West, Button::East, Button::Start, Button::UpperRightPaddle, Button::LowerRightPaddle];
    let there = |b: Button| all.into_iter().find(|x| hands.as_left(*x) == Some(b)).unwrap();
    let (stick, trigger) = if hands == Hands::Left { (Axis::LeftX, Axis::LeftTrigger) } else { (Axis::RightX, Axis::RightTrigger) };
    test(e, &there, stick, trigger);
}

#[test]
fn one_hand_can_do_everything() {
    for hands in [Hands::Left, Hands::Right] {
        one_handed(hands, |mut e, there, stick, trigger| {
            axis(&mut e, stick, 0.5, 0);
            e.tick(ms(10));
            assert!(matches!(e.take()[..], [Out::Move { dx, .. }] if dx > 0.0), "{hands:?}");
            axis(&mut e, stick, 0.0, 10);
            axis(&mut e, trigger, 1.0, 20);
            axis(&mut e, trigger, 0.0, 30);
            push(&mut e, there(Button::LeftShoulder), 40);
            let click = |what| [Out::Hold { what, down: true }, Out::Hold { what, down: false }];
            assert_eq!(e.take(), [click(L), click(Hold::RightClick)].concat());
            for (button, down, at) in [(Button::Up, false, 100), (Button::Down, true, 500)] {
                press(&mut e, there(button), true, at);
                e.tick(ms(at + 50));
                e.tick(ms(at + 100));
                assert!(e.busy());
                press(&mut e, there(button), false, at + 100);
                e.tick(ms(at + 110));
                e.tick(ms(at + 300));
                assert!(!e.busy());
                let out = e.take();
                assert!(!out.is_empty() && out.iter().all(|o| matches!(o, Out::Scroll { dy, .. } if (*dy > 0.0) == down)), "{out:?}");
            }
            // Slowly enough for a real d-pad to be sure of itself.
            for (at, b) in [Button::Left, Button::Right, Button::Back].into_iter().enumerate() {
                push(&mut e, there(b), 1000 + at as u64 * 100);
                e.tick(ms(1050 + at as u64 * 100));
            }
            assert_eq!(e.take(), [vec![Out::Tap(Tap::Back)], click(Hold::Enter).to_vec(), vec![Out::Tap(Tap::Escape)]].concat());
        });
    }
}

#[test]
fn one_hand_can_type() {
    for hands in [Hands::Left, Hands::Right] {
        for opens in [Button::LeftStick, Button::LowerLeftPaddle] {
            one_handed(hands, |mut e, there, stick, trigger| {
                push(&mut e, there(opens), 0);
                e.typing_into(false);
                e.tick(ms(10));
                assert_eq!(e.typing().unwrap().hands, hands);
                push(&mut e, there(Button::Back), 20);
                axis(&mut e, stick, 1.0, 30);
                e.tick(ms(40));
                axis(&mut e, stick, 0.0, 50);
                e.tick(ms(60));
                axis(&mut e, trigger, 1.0, 70);
                axis(&mut e, trigger, 0.0, 80);
                push(&mut e, there(Button::LeftShoulder), 90);
                push(&mut e, there(Button::Right), 100);
                e.tick(ms(200));
                let out = e.take();
                assert!(matches!(out[..], [Out::Type('B'), Out::Type(' '), Out::Tap(Tap::Enter)]), "{out:?}");
                press(&mut e, there(Button::Left), true, 300);
                e.tick(ms(350));
                press(&mut e, there(Button::Left), false, 360);
                e.tick(ms(400));
                assert_eq!(e.take(), [Out::Hold { what: Hold::Backspace, down: true }, Out::Hold { what: Hold::Backspace, down: false }]);
                // Held, it's caps lock and not a pause.
                press(&mut e, there(Button::Back), true, 500);
                e.tick(ms(1000));
                e.tick(ms(2000));
                press(&mut e, there(Button::Back), false, 2000);
                assert!(!e.paused() && e.typing().unwrap().locked);
                push(&mut e, there(opens), 2100);
                assert!(e.typing().is_none());
                assert_eq!(e.take(), []);
            });
        }
    }
}

#[test]
fn one_hand_pauses_by_holding_and_the_other_half_does_nothing() {
    for (hands, other) in [(Hands::Left, Hands::Right), (Hands::Right, Hands::Left)] {
        one_handed(hands, |mut e, there, _, _| {
            for paused in [true, false] {
                let at = if paused { 0 } else { 5000 };
                press(&mut e, there(Button::Back), true, at);
                e.tick(ms(at + 900));
                assert_eq!(e.take(), []);
                e.tick(ms(at + 1000));
                e.tick(ms(at + 3000));
                press(&mut e, there(Button::Back), false, at + 3001);
                assert_eq!(e.take(), [Out::Paused { pad: Some(1), paused }]);
            }
            use Button::*;
            for typing in [false, true] {
                if typing {
                    push(&mut e, there(LeftStick), 9000);
                }
                let mut at = 10_000;
                for b in [LeftShoulder, LeftStick, Up, Down, Left, Right, Back, UpperLeftPaddle, LowerLeftPaddle, RightShoulder, RightStick, North, South, West, East, Start, UpperRightPaddle, LowerRightPaddle].into_iter().filter(|b| other.reach(*b)) {
                    press(&mut e, b, true, at);
                    e.tick(ms(at + 1500));
                    press(&mut e, b, false, at + 1500);
                    e.tick(ms(at + 1600));
                    at += 2000;
                }
                for a in [if other == Hands::Left { Axis::LeftTrigger } else { Axis::RightTrigger }, if other == Hands::Left { Axis::LeftX } else { Axis::RightX }] {
                    axis(&mut e, a, 1.0, at);
                    e.tick(ms(at + 10));
                }
                assert_eq!(e.take(), [], "{hands:?}, typing {typing}");
                assert_eq!(e.typing().is_some(), typing);
            }
        });
        // Its own trigger is the only thing left to click with.
        let mut b = Buttons::from_saved(hands, &Default::default());
        let trigger = if hands == Hands::Left { Button::LeftTrigger } else { Button::RightTrigger };
        assert!(b.set(if hands == Hands::Left { Button::South } else { Button::Up }, Action::Click));
        assert!(!b.set(trigger, Action::Nothing), "a click out of reach isn't one");
    }
}

#[test]
fn a_button_listened_for_does_nothing_else() {
    let mut e = with_pad();
    e.listen(true);
    // The trigger too, and it's let go of quietly.
    axis(&mut e, Axis::RightTrigger, 1.0, 0);
    assert_eq!((e.heard(), e.heard()), (Some(Button::RightTrigger), None));
    axis(&mut e, Axis::RightTrigger, 0.0, 5);
    e.tick(ms(6));
    assert_eq!(e.take(), []);
    // Then everything is as it was.
    press(&mut e, Button::South, true, 10);
    press(&mut e, Button::South, false, 11);
    assert_eq!(e.take().len(), 2);
    assert_eq!(e.heard(), None);
    // View is let go of quietly too, though that's when it acts.
    e.listen(true);
    press(&mut e, Button::Back, true, 20);
    press(&mut e, Button::Back, false, 21);
    assert_eq!((e.heard(), e.take()), (Some(Button::Back), vec![]));
    // Not after all.
    e.listen(true);
    e.listen(false);
    press(&mut e, Button::LeftShoulder, true, 30);
    assert_eq!((e.heard(), e.take()), (None, vec![Out::Tap(Tap::Back)]));
}

#[test]
fn every_button_has_a_name_of_its_own() {
    for b in [Button::South, Button::Up, Button::Start, Button::LeftTrigger, Button::LowerRightPaddle] {
        assert_eq!(Button::named(b.name()), Some(b));
    }
    assert_eq!(Button::named("front"), None);
}
