//! Phase 0.1 probe. It has no window, so any input it sees arrived while some
//! other app had focus. Prints each press, and a summary per controller that
//! says which apps were in front while input arrived.
//!
//!   pad-probe [SECONDS]     default: until Ctrl+C is pressed, or 600 seconds

#[cfg(target_os = "macos")]
mod switch2;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sdl3_sys::everything::*;

#[derive(Default)]
struct Pad {
    title: String,
    presses: BTreeMap<String, u32>,
    held: BTreeSet<String>,
    /// Touch sensors (a thumb on a stick, a hand on a grip), not presses.
    touches: BTreeMap<String, u32>,
    /// Every button this controller says it has.
    has: BTreeSet<String>,
    /// Triggers past half, by axis.
    pulled: BTreeSet<i32>,
    /// How far each trigger got in the pull under way, by axis.
    pull: BTreeMap<i32, i32>,
    unmatched: u32,
    axis_events: u64,
    axis_peak: BTreeMap<String, i32>,
    gyro_events: u64,
    touch_events: u64,
    apps: BTreeMap<String, u64>,
    disconnects: u32,
}

fn is_steam(g: *mut SDL_Gamepad) -> bool {
    unsafe { SDL_GetGamepadVendor(g) == 0x28de && matches!(SDL_GetGamepadProduct(g), 0x1302..=0x1305) }
}

/// SDL's name for a button, but for the Steam Controller (2026), whose extra
/// inputs SDL can only call misc2 to misc6: from the mapping in SDL_gamepad.c
/// and SDL_hidapi_steam_triton.c, 3.4.22. True for a touch sensor.
fn button_name(steam: bool, b: SDL_GamepadButton) -> (String, bool) {
    let name = text(unsafe { SDL_GetGamepadStringForButton(b) });
    if steam {
        let (named, touch) = match name.as_str() {
            "misc1" => ("quick access", false),
            "paddle1" => ("R4", false),
            "paddle2" => ("L4", false),
            "paddle3" => ("R5", false),
            "paddle4" => ("L5", false),
            "touchpad" => ("left pad click", false),
            "misc2" => ("right pad click", false),
            "misc3" => ("left stick touch", true),
            "misc4" => ("right stick touch", true),
            "misc5" => ("left grip touch", true),
            "misc6" => ("right grip touch", true),
            _ => return (name, false),
        };
        return (named.into(), touch);
    }
    (name, false)
}

fn text(p: *const std::ffi::c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

#[cfg(target_os = "macos")]
fn front_app() -> Option<String> {
    let run = |args: &[&str]| std::process::Command::new("lsappinfo").args(args).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let asn = run(&["front"])?;
    let info = run(&["info", asn.trim()])?;
    // The first line is `"iTerm2" ASN:0x0-0x8d08d: (in front)`.
    info.lines().find_map(|l| l.trim().strip_prefix('"')?.split('"').next().map(str::to_string))
}

#[cfg(windows)]
fn front_app() -> Option<String> {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*, UI::WindowsAndMessaging::*};
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\').next().unwrap_or("").to_string())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn front_app() -> Option<String> {
    None
}

/// Apple's controller framework delivers on the main run loop, which nothing
/// else turns in a program without a window.
#[cfg(target_os = "macos")]
fn turn_run_loop() {
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: *const std::ffi::c_void;
        fn CFRunLoopRunInMode(mode: *const std::ffi::c_void, seconds: f64, one: u8) -> i32;
    }
    unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.0, 0) };
}
#[cfg(not(target_os = "macos"))]
fn turn_run_loop() {}

fn main() {
    let limit = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(600u64);
    let front = Arc::new(Mutex::new(String::from("unknown")));
    let stop = Arc::new(AtomicBool::new(false));
    let watcher = {
        let (front, stop) = (front.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                *front.lock().unwrap() = front_app().unwrap_or_else(|| "unknown".into());
                std::thread::sleep(Duration::from_millis(300));
            }
        })
    };

    // Keyed by the device's id while connected; moved to `gone` after.
    let mut pads: BTreeMap<u32, Pad> = BTreeMap::new();
    let mut gone: Vec<Pad> = Vec::new();
    unsafe {
        SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1".as_ptr());
        SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_STEAM, c"1".as_ptr());
        #[cfg(target_os = "macos")]
        {
            // SDL's own driver for it needs root on a Mac. See switch2.rs.
            SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_SWITCH2, c"0".as_ptr());
            let map = std::ffi::CString::new(switch2::mappings()).unwrap();
            SDL_SetHint(SDL_HINT_GAMECONTROLLERCONFIG, map.as_ptr());
            std::thread::spawn(switch2::watch);
        }
        // SDL raises SDL_EVENT_QUIT on Ctrl+C, so the summary still prints.
        if !SDL_Init(SDL_INIT_GAMEPAD) {
            eprintln!("SDL could not start: {}", text(SDL_GetError()));
            std::process::exit(1);
        }
        let v = SDL_GetVersion();
        println!("SDL {}.{}.{} on {}. Running for {limit}s; Ctrl+C ends it with a summary.", v / 1_000_000, v / 1000 % 1000, v % 1000, text(SDL_GetPlatform()));
        println!("Connect a controller, click into another app, then press every button and move both sticks.\n");

        let start = Instant::now();
        'run: while start.elapsed() < Duration::from_secs(limit) {
            turn_run_loop();
            let mut e = SDL_Event::default();
            while SDL_PollEvent(&mut e) {
                let at = start.elapsed().as_secs_f32();
                match SDL_EventType(e.r#type) {
                    SDL_EVENT_QUIT => break 'run,
                    SDL_EVENT_JOYSTICK_ADDED => {
                        let id = e.jdevice.which;
                        if !SDL_IsGamepad(id) {
                            println!("{at:7.2}  seen, but not usable as a gamepad: {} ({:04x}:{:04x})", text(SDL_GetJoystickNameForID(id)), SDL_GetJoystickVendorForID(id), SDL_GetJoystickProductForID(id));
                        }
                    }
                    SDL_EVENT_GAMEPAD_ADDED => {
                        let id = e.gdevice.which;
                        let g = SDL_OpenGamepad(id);
                        if g.is_null() {
                            println!("{at:7.2}  could not open a controller: {}", text(SDL_GetError()));
                            continue;
                        }
                        let link = match SDL_GetGamepadConnectionState(g) {
                            SDL_JOYSTICK_CONNECTION_WIRED => "wired",
                            SDL_JOYSTICK_CONNECTION_WIRELESS => "wireless",
                            _ => "link unknown",
                        };
                        let gyro = SDL_GamepadHasSensor(g, SDL_SENSOR_GYRO);
                        if gyro {
                            SDL_SetGamepadSensorEnabled(g, SDL_SENSOR_GYRO, true);
                        }
                        let rumble = SDL_GetBooleanProperty(SDL_GetGamepadProperties(g), SDL_PROP_GAMEPAD_CAP_RUMBLE_BOOLEAN, false);
                        let paddles = [SDL_GAMEPAD_BUTTON_RIGHT_PADDLE1, SDL_GAMEPAD_BUTTON_LEFT_PADDLE1, SDL_GAMEPAD_BUTTON_RIGHT_PADDLE2, SDL_GAMEPAD_BUTTON_LEFT_PADDLE2].into_iter().filter(|b| SDL_GamepadHasButton(g, *b)).count();
                        let title = format!(
                            "{} ({:04x}:{:04x}, {link}, type {}, touchpads {}, gyro {}, rumble {}, paddles {paddles})",
                            text(SDL_GetGamepadName(g)), SDL_GetGamepadVendor(g), SDL_GetGamepadProduct(g),
                            text(SDL_GetGamepadStringForType(SDL_GetGamepadType(g))), SDL_GetNumGamepadTouchpads(g),
                            if gyro { "yes" } else { "no" }, if rumble { "yes" } else { "no" },
                        );
                        println!("{at:7.2}  connected: {title}");
                        let steam = is_steam(g);
                        let mut has: BTreeSet<String> = (0..SDL_GAMEPAD_BUTTON_COUNT.0)
                            .map(SDL_GamepadButton)
                            .filter(|b| SDL_GamepadHasButton(g, *b))
                            .map(|b| button_name(steam, b))
                            .filter(|(_, touch)| !touch)
                            .map(|(n, _)| n)
                            .collect();
                        for a in [SDL_GAMEPAD_AXIS_LEFT_TRIGGER, SDL_GAMEPAD_AXIS_RIGHT_TRIGGER] {
                            if SDL_GamepadHasAxis(g, a) {
                                has.insert(text(SDL_GetGamepadStringForAxis(a)));
                            }
                        }
                        pads.insert(id.0, Pad { title, has, ..Default::default() });
                    }
                    SDL_EVENT_GAMEPAD_REMOVED => {
                        if let Some(mut p) = pads.remove(&e.gdevice.which.0) {
                            println!("{at:7.2}  disconnected: {}", p.title);
                            p.disconnects += 1;
                            gone.push(p);
                        }
                    }
                    SDL_EVENT_GAMEPAD_BUTTON_DOWN | SDL_EVENT_GAMEPAD_BUTTON_UP => {
                        let steam = is_steam(SDL_GetGamepadFromID(e.gbutton.which));
                        let (b, touch) = button_name(steam, SDL_GamepadButton(e.gbutton.button as i32));
                        if let Some(p) = pads.get_mut(&e.gbutton.which.0) {
                            if touch {
                                if e.gbutton.down {
                                    *p.touches.entry(b).or_default() += 1;
                                }
                                continue;
                            }
                            let app = front.lock().unwrap().clone();
                            *p.apps.entry(app.clone()).or_default() += 1;
                            if e.gbutton.down {
                                println!("{at:7.2}  {b:<16} while in front: {app}");
                                *p.presses.entry(b.clone()).or_default() += 1;
                                if !p.held.insert(b) {
                                    p.unmatched += 1;
                                }
                            } else if !p.held.remove(&b) {
                                p.unmatched += 1;
                            }
                        }
                    }
                    SDL_EVENT_GAMEPAD_AXIS_MOTION => {
                        if let Some(p) = pads.get_mut(&e.gaxis.which.0) {
                            let v = (e.gaxis.value as i32).abs();
                            p.axis_events += 1;
                            let axis = SDL_GamepadAxis(e.gaxis.axis as i32);
                            if axis == SDL_GAMEPAD_AXIS_LEFT_TRIGGER || axis == SDL_GAMEPAD_AXIS_RIGHT_TRIGGER {
                                // Every pull, however weak, with how far it got: one that
                                // stops short looks the same as none otherwise.
                                let far = p.pull.entry(axis.0).or_default();
                                *far = (*far).max(v);
                                if v < 600 {
                                    if *far > 1300 {
                                        println!("{at:7.2}  {} pull reached {}%", text(SDL_GetGamepadStringForAxis(axis)), *far * 100 / 32767);
                                    }
                                    *far = 0;
                                }
                                // Down past half, up below a third, so it can't chatter.
                                if v > 16384 && p.pulled.insert(axis.0) {
                                    let b = text(SDL_GetGamepadStringForAxis(axis));
                                    println!("{at:7.2}  {b:<16} while in front: {}", front.lock().unwrap());
                                    *p.presses.entry(b).or_default() += 1;
                                } else if v < 10922 {
                                    p.pulled.remove(&axis.0);
                                }
                            }
                            let peak = p.axis_peak.entry(text(SDL_GetGamepadStringForAxis(SDL_GamepadAxis(e.gaxis.axis as i32)))).or_default();
                            *peak = (*peak).max(v);
                            // Past a quarter tilt, so an idle stick's drift isn't counted.
                            if v > 8000 {
                                *p.apps.entry(front.lock().unwrap().clone()).or_default() += 1;
                            }
                        }
                    }
                    SDL_EVENT_GAMEPAD_SENSOR_UPDATE => {
                        if let Some(p) = pads.get_mut(&e.gsensor.which.0) {
                            p.gyro_events += 1;
                        }
                    }
                    SDL_EVENT_GAMEPAD_TOUCHPAD_DOWN | SDL_EVENT_GAMEPAD_TOUCHPAD_MOTION => {
                        if let Some(p) = pads.get_mut(&e.gtouchpad.which.0) {
                            p.touch_events += 1;
                        }
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }

        println!("\n===== SUMMARY after {:.0}s =====", start.elapsed().as_secs_f32());
        SDL_Quit();
    }
    stop.store(true, Ordering::Relaxed);
    let _ = watcher.join();

    gone.extend(pads.into_values());
    if gone.is_empty() {
        println!("No controllers were seen.");
    }
    for p in gone {
        println!("\n{}", p.title);
        println!("  buttons:     {}", p.presses.iter().map(|(b, n)| format!("{b} x{n}")).collect::<Vec<_>>().join(", "));
        let missed: Vec<_> = p.has.iter().filter(|b| !p.presses.contains_key(*b)).cloned().collect();
        println!("  NOT SEEN:    {}", if missed.is_empty() { "nothing, every button registered".into() } else { missed.join(", ") });
        if !p.touches.is_empty() {
            println!("  touch:       {}", p.touches.iter().map(|(b, n)| format!("{b} x{n}")).collect::<Vec<_>>().join(", "));
        }
        println!("  axis peaks:  {}", p.axis_peak.iter().map(|(a, v)| format!("{a} {}%", v * 100 / 32767)).collect::<Vec<_>>().join(", "));
        println!("  events:      {} axis, {} gyro, {} touchpad", p.axis_events, p.gyro_events, p.touch_events);
        println!("  in front:    {}", p.apps.iter().map(|(a, n)| format!("{a} ({n})")).collect::<Vec<_>>().join(", "));
        println!("  problems:    {} press/release mismatches, {} disconnects, still held: {:?}", p.unmatched, p.disconnects, p.held);
    }
}
