//! Windows.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use ce_core::{Hold, Tap};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CreateMutexW};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Marks what we send, so our own hook could tell it apart.
const OURS: usize = 0x4343_0001;

/// Whether Windows took it. It takes nothing while a permission prompt or the
/// lock screen is up.
fn send(inputs: &[INPUT]) -> bool {
    // SAFETY: a slice of whole INPUTs and its length.
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) == inputs.len() as u32 }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}

/// With its scan code, which some programs read in place of the key.
fn keyboard(vk: u16, down: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) };
    let extended = if scan & 0xff00 != 0 || matches!(vk, VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_LWIN) { KEYEVENTF_EXTENDEDKEY } else { 0 };
    let flags = extended | if down { 0 } else { KEYEVENTF_KEYUP };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan as u16 & 0xff, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}

fn hold_input(what: Hold, down: bool) -> INPUT {
    let click = |d, u| mouse(0, 0, 0, if down { d } else { u });
    // Someone who swapped their mouse buttons still means the main one.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    match what {
        Hold::LeftClick if !swapped => click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        Hold::RightClick if swapped => click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        Hold::LeftClick | Hold::RightClick => click(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        Hold::MiddleClick => click(MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        Hold::Enter => keyboard(VK_RETURN, down),
        Hold::Up => keyboard(VK_UP, down),
        Hold::Down => keyboard(VK_DOWN, down),
        Hold::Left => keyboard(VK_LEFT, down),
        Hold::Right => keyboard(VK_RIGHT, down),
    }
}

#[derive(Default)]
pub struct Output {
    /// Where we put the pointer, finer than it's reported.
    at: (f64, f64),
    scroll: (f64, f64),
    scrolled: Option<Instant>,
    /// Let go of, but Windows wouldn't take it yet.
    owed: Vec<Hold>,
}

impl Output {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn move_by(&mut self, dx: f32, dy: f32) {
        // SAFETY: plain queries.
        let (left, top, w, h, scale) = unsafe {
            let mut p = POINT { x: 0, y: 0 };
            // Fails on the secure desktop, which isn't ours to touch.
            if GetCursorPos(&mut p) == 0 {
                return;
            }
            // Moved by something else, a mouse for one: go on from there.
            if (p.x as f64 - self.at.0).abs() > 1.5 || (p.y as f64 - self.at.1).abs() > 1.5 {
                self.at = (p.x as f64, p.y as f64);
            }
            let m = |i| GetSystemMetrics(i) as f64;
            (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN), (m(SM_CYSCREEN) / 1080.0).clamp(0.6, 4.0))
        };
        if w < 1.0 || h < 1.0 {
            return;
        }
        self.at.0 = (self.at.0 + dx as f64 * scale).clamp(left, left + w - 1.0);
        self.at.1 = (self.at.1 + dy as f64 * scale).clamp(top, top + h - 1.0);
        let to = |v: f64, from: f64, size: f64| (((v - from).floor() + 0.5) * 65536.0 / size) as i32;
        send(&[mouse(to(self.at.0, left, w), to(self.at.1, top, h), 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)]);
    }

    /// In quarter notches at most 60 times a second: smooth, and still a size
    /// that older programs make sense of.
    pub fn scroll(&mut self, dx: f32, dy: f32) {
        // A notch is 120, and about 100 points in most programs.
        self.scroll.0 += dx as f64 * 1.2;
        self.scroll.1 -= dy as f64 * 1.2;
        if self.scrolled.is_some_and(|t| t.elapsed() < Duration::from_millis(16)) {
            return;
        }
        let step = |v: &mut f64| {
            let n = (*v / 30.0).trunc() * 30.0;
            *v -= n;
            n as i32
        };
        let (x, y) = (step(&mut self.scroll.0), step(&mut self.scroll.1));
        let mut all = Vec::new();
        if y != 0 {
            all.push(mouse(0, 0, y, MOUSEEVENTF_WHEEL));
        }
        if x != 0 {
            all.push(mouse(0, 0, x, MOUSEEVENTF_HWHEEL));
        }
        if !all.is_empty() {
            self.scrolled = Some(Instant::now());
            send(&all);
        }
    }

    pub fn hold(&mut self, what: Hold, down: bool) {
        self.owed.retain(|o| *o != what);
        if !send(&[hold_input(what, down)]) && !down {
            self.owed.push(what);
        }
    }

    /// Call often: tries again to let go of what's still owed.
    pub fn settle(&mut self) {
        self.owed.retain(|o| !send(&[hold_input(*o, false)]));
    }

    pub fn repeat(&mut self, what: Hold) {
        if !matches!(what, Hold::LeftClick | Hold::RightClick | Hold::MiddleClick) {
            send(&[hold_input(what, true)]);
        }
    }

    pub fn tap(&mut self, what: Tap) {
        let vk = match what {
            Tap::Escape => VK_ESCAPE,
            Tap::Back => VK_BROWSER_BACK,
            Tap::Forward => VK_BROWSER_FORWARD,
            Tap::Launcher => VK_LWIN,
        };
        send(&[keyboard(vk, true), keyboard(vk, false)]);
    }
}

/// Lets go of something another process left held.
pub fn release(what: Hold) {
    send(&[hold_input(what, false)]);
}

/// Windows asks for nothing, though it ignores us over programs that run as
/// administrator.
pub fn allowed() -> bool {
    true
}
pub fn ask_permission() {}

/// Before anything else: real pixels, on every screen.
pub fn prepare() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}
pub fn stay_responsive() {}

/// Ends the busy circle Windows shows beside the pointer for a new program. It
/// waits up to 5 s for the program's first look at its messages, and one with
/// no window never looks.
pub fn started() {
    unsafe {
        let mut m = std::mem::zeroed();
        PostQuitMessage(0);
        GetMessageW(&mut m, std::ptr::null_mut(), 0, 0);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Whether the taskbar is light, so the icon on it has to be dark.
pub fn light_taskbar() -> bool {
    let (path, name) = (wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), wide("SystemUsesLightTheme"));
    let (mut light, mut size) = (0u32, 4u32);
    // SAFETY: names that end in zero, and a number with its size.
    let e = unsafe { RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut light).cast(), &mut size) };
    e == 0 && light != 0
}

/// So the guard has no window, and outlives a closed terminal.
pub fn detach(c: &mut std::process::Command) {
    std::os::windows::process::CommandExt::creation_flags(c, CREATE_NO_WINDOW);
}

pub struct SingleInstance(HANDLE);

impl SingleInstance {
    /// `None` when another copy is running. Freed by the system if this one dies.
    pub fn take() -> Option<Self> {
        let name = wide("Local\\ControllerEverywhere");
        // SAFETY: a name that ends in zero; the handle is kept or closed.
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            if h.is_null() {
                return None;
            }
            if taken {
                CloseHandle(h);
                return None;
            }
            Some(Self(h))
        }
    }
}
impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Keeps Windows' own menus from also reacting to the controller, by dropping
/// the "gamepad keys" it makes. Needs no admin rights, changes no setting, and
/// ends with the app. It can't see keys going to programs run as administrator.
pub struct Quiet;

static QUIET: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && QUIET.load(Relaxed) {
        // SAFETY: Windows passes this struct for HC_ACTION.
        let vk = unsafe { (*(l as *const KBDLLHOOKSTRUCT)).vkCode };
        if (VK_GAMEPAD_A as u32..=VK_GAMEPAD_RIGHT_THUMBSTICK_LEFT as u32).contains(&vk) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

impl Quiet {
    /// On a thread of its own, so nothing here ever delays anyone's typing.
    pub fn start() -> Self {
        std::thread::spawn(|| unsafe {
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), GetModuleHandleW(std::ptr::null()), 0);
            if hook.is_null() {
                eprintln!("Windows' own menus will also react to the controller (error {})", GetLastError());
            }
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {}
        });
        Self
    }
    pub fn set(&self, on: bool) {
        QUIET.store(on, Relaxed);
    }
}
