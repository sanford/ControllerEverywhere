//! Controllers, through SDL. Everything here stays on the thread that made it.

#[cfg(target_os = "macos")]
mod switch2;

use std::collections::BTreeMap;
use std::ffi::{CStr, c_char};
use std::marker::PhantomData;

use ce_core::{Axis, Button, Input, PadId};
use sdl3_sys::everything::*;

pub struct Controllers {
    open: BTreeMap<PadId, *mut SDL_Gamepad>,
    _here: PhantomData<*mut ()>,
}

fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

fn button(b: SDL_GamepadButton) -> Option<Button> {
    Some(match b {
        SDL_GAMEPAD_BUTTON_SOUTH => Button::South,
        SDL_GAMEPAD_BUTTON_EAST => Button::East,
        SDL_GAMEPAD_BUTTON_WEST => Button::West,
        SDL_GAMEPAD_BUTTON_NORTH => Button::North,
        SDL_GAMEPAD_BUTTON_BACK => Button::Back,
        SDL_GAMEPAD_BUTTON_START => Button::Start,
        SDL_GAMEPAD_BUTTON_GUIDE => Button::Guide,
        SDL_GAMEPAD_BUTTON_LEFT_STICK => Button::LeftStick,
        SDL_GAMEPAD_BUTTON_RIGHT_STICK => Button::RightStick,
        SDL_GAMEPAD_BUTTON_LEFT_SHOULDER => Button::LeftShoulder,
        SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER => Button::RightShoulder,
        SDL_GAMEPAD_BUTTON_DPAD_UP => Button::Up,
        SDL_GAMEPAD_BUTTON_DPAD_DOWN => Button::Down,
        SDL_GAMEPAD_BUTTON_DPAD_LEFT => Button::Left,
        SDL_GAMEPAD_BUTTON_DPAD_RIGHT => Button::Right,
        SDL_GAMEPAD_BUTTON_RIGHT_PADDLE1 => Button::UpperRightPaddle,
        SDL_GAMEPAD_BUTTON_LEFT_PADDLE1 => Button::UpperLeftPaddle,
        SDL_GAMEPAD_BUTTON_RIGHT_PADDLE2 => Button::LowerRightPaddle,
        SDL_GAMEPAD_BUTTON_LEFT_PADDLE2 => Button::LowerLeftPaddle,
        SDL_GAMEPAD_BUTTON_TOUCHPAD => Button::Touchpad,
        _ => return None,
    })
}

fn axis(a: SDL_GamepadAxis) -> Option<Axis> {
    Some(match a {
        SDL_GAMEPAD_AXIS_LEFTX => Axis::LeftX,
        SDL_GAMEPAD_AXIS_LEFTY => Axis::LeftY,
        SDL_GAMEPAD_AXIS_RIGHTX => Axis::RightX,
        SDL_GAMEPAD_AXIS_RIGHTY => Axis::RightY,
        SDL_GAMEPAD_AXIS_LEFT_TRIGGER => Axis::LeftTrigger,
        SDL_GAMEPAD_AXIS_RIGHT_TRIGGER => Axis::RightTrigger,
        _ => return None,
    })
}

impl Controllers {
    /// `steam`: whether Steam's controllers may be read. See `read_steam`.
    pub fn new(steam: bool) -> Result<Self, String> {
        // SAFETY: plain SDL set-up, on the thread that will use it.
        unsafe {
            SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1".as_ptr());
            SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_STEAM, if steam { c"1" } else { c"0" }.as_ptr());
            // Ctrl+C is the app's to handle.
            SDL_SetHint(SDL_HINT_NO_SIGNAL_HANDLERS, c"1".as_ptr());
            #[cfg(target_os = "macos")]
            {
                // Apple's framework hides the Elite 2's paddles, and answers only
                // on the main thread.
                SDL_SetHint(SDL_HINT_JOYSTICK_MFI, c"0".as_ptr());
                // SDL's own driver for it needs root on a Mac. See switch2.rs.
                SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_SWITCH2, c"0".as_ptr());
                if let Ok(map) = std::ffi::CString::new(switch2::mappings()) {
                    SDL_SetHint(SDL_HINT_GAMECONTROLLERCONFIG, map.as_ptr());
                }
                std::thread::spawn(switch2::watch);
            }
            if !SDL_Init(SDL_INIT_GAMEPAD) {
                return Err(text(SDL_GetError()));
            }
        }
        Ok(Self { open: BTreeMap::new(), _here: PhantomData })
    }

    /// Steam's controllers also say they're a mouse. On a Mac that takes a
    /// permission, and trying without it makes macOS refuse us others as well.
    pub fn read_steam(&mut self) {
        // SAFETY: SDL looks again, on its own thread.
        unsafe { SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_STEAM, c"1".as_ptr()) };
    }

    /// Whether one of Valve's controllers is plugged in, found without opening it.
    pub fn steam_is_here(&self) -> bool {
        const VALVE: u16 = 0x28de;
        // SAFETY: a list made and let go.
        unsafe {
            let list = SDL_hid_enumerate(VALVE, 0);
            SDL_hid_free_enumeration(list);
            !list.is_null()
        }
    }

    /// Everything that's happened since the last call.
    pub fn poll(&mut self, mut each: impl FnMut(Input)) {
        // SAFETY: events are read as the kind they say they are.
        unsafe {
            let mut e = SDL_Event::default();
            while SDL_PollEvent(&mut e) {
                match SDL_EventType(e.r#type) {
                    SDL_EVENT_GAMEPAD_ADDED => {
                        let id = e.gdevice.which;
                        let g = SDL_OpenGamepad(id);
                        if g.is_null() {
                            eprintln!("couldn't open a controller: {}", text(SDL_GetError()));
                            continue;
                        }
                        self.open.insert(id.0, g);
                        each(Input::Connected { pad: id.0, name: text(SDL_GetGamepadName(g)) });
                    }
                    SDL_EVENT_GAMEPAD_REMOVED => {
                        let id = e.gdevice.which.0;
                        if let Some(g) = self.open.remove(&id) {
                            each(Input::Disconnected { pad: id });
                            SDL_CloseGamepad(g);
                        }
                    }
                    SDL_EVENT_GAMEPAD_BUTTON_DOWN | SDL_EVENT_GAMEPAD_BUTTON_UP => {
                        if let Some(button) = button(SDL_GamepadButton(e.gbutton.button as i32)) {
                            each(Input::Button { pad: e.gbutton.which.0, button, down: e.gbutton.down });
                        }
                    }
                    SDL_EVENT_GAMEPAD_AXIS_MOTION => {
                        if let Some(axis) = axis(SDL_GamepadAxis(e.gaxis.axis as i32)) {
                            each(Input::Axis { pad: e.gaxis.which.0, axis, value: (e.gaxis.value as f32 / 32767.0).max(-1.0) });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// A short buzz, on controllers that can.
    pub fn rumble(&self, pad: PadId, strength: f32, ms: u32) {
        if let Some(g) = self.open.get(&pad) {
            let s = (strength.clamp(0.0, 1.0) * 65535.0) as u16;
            // SAFETY: an open controller, on its own thread.
            unsafe { SDL_RumbleGamepad(*g, s, s, ms) };
        }
    }
}

impl Drop for Controllers {
    fn drop(&mut self) {
        // SAFETY: the last use of SDL on this thread.
        unsafe { SDL_Quit() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SDL's own pretend controller, read on a thread other than the first, as
    /// the app does: connected, pressed, moved and pulled out.
    #[test]
    fn a_pretend_controller_comes_through() {
        std::thread::spawn(|| unsafe {
            let mut c = Controllers::new(false).unwrap();
            let mut desc: SDL_VirtualJoystickDesc = std::mem::zeroed();
            desc.version = std::mem::size_of::<SDL_VirtualJoystickDesc>() as u32;
            desc.r#type = SDL_JOYSTICK_TYPE_GAMEPAD.0 as u16;
            desc.naxes = SDL_GAMEPAD_AXIS_COUNT.0 as u16;
            desc.nbuttons = SDL_GAMEPAD_BUTTON_COUNT.0 as u16;
            desc.name = c"Pretend".as_ptr();
            let id = SDL_AttachVirtualJoystick(&desc);
            assert_ne!(id.0, 0, "{}", text(SDL_GetError()));
            let mut got = Vec::new();
            let mut settle = |c: &mut Controllers| {
                for _ in 0..20 {
                    c.poll(|i| got.push(i));
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                // Real controllers plugged in here aren't part of this.
                got.retain(|i| matches!(i, Input::Connected { pad, .. } | Input::Disconnected { pad } | Input::Button { pad, .. } | Input::Axis { pad, .. } if *pad == id.0));
                std::mem::take(&mut got)
            };
            assert!(matches!(&settle(&mut c)[0], Input::Connected { name, .. } if name == "Pretend"));
            let j = SDL_GetJoystickFromID(id);
            SDL_SetJoystickVirtualButton(j, SDL_GAMEPAD_BUTTON_SOUTH.0, true);
            SDL_SetJoystickVirtualAxis(j, SDL_GAMEPAD_AXIS_LEFTX.0, 32767);
            let moved = settle(&mut c);
            assert!(moved.contains(&Input::Button { pad: id.0, button: Button::South, down: true }), "{moved:?}");
            assert!(moved.contains(&Input::Axis { pad: id.0, axis: Axis::LeftX, value: 1.0 }), "{moved:?}");
            SDL_DetachVirtualJoystick(id);
            assert!(settle(&mut c).contains(&Input::Disconnected { pad: id.0 }));
        })
        .join()
        .unwrap();
    }
}
