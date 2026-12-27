//! Windows.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use ce_core::{Hold, Tap};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, LRESULT, POINT, STILL_ACTIVE, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CreateMutexW, GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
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

/// The key that types this in the program in front, with Shift if it needs it.
fn keys_for(c: char) -> Option<Vec<INPUT>> {
    let unit = u16::try_from(c as u32).ok()?;
    // SAFETY: plain questions, and the buffers outlive them.
    unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut()));
        // Chinese, Japanese and Korean input would make something else of it,
        // and Caps Lock would swap the capitals.
        if matches!(layout as usize & 0x3ff, 0x04 | 0x11 | 0x12) || GetKeyState(VK_CAPITAL as i32) & 1 != 0 {
            return None;
        }
        let [vk, with] = VkKeyScanExW(unit, layout).to_le_bytes();
        if with > 1 {
            return None;
        }
        let scan = MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, layout) as u16;
        let mut state = [0u8; 256];
        state[VK_SHIFT as usize] = if with == 1 { 0x80 } else { 0 };
        // Not one that waits for the next letter, as ^ does on some. The 4
        // leaves whatever is waiting alone.
        let mut typed = [0u16; 4];
        if scan == 0 || ToUnicodeEx(vk as u32, scan as u32, state.as_ptr(), typed.as_mut_ptr(), 4, 4, layout) != 1 || typed[0] != unit {
            return None;
        }
        let key = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk as u16, wScan: scan, dwFlags: up, time: 0, dwExtraInfo: OURS } } };
        let mut keys = vec![key(0), key(KEYEVENTF_KEYUP)];
        if with == 1 {
            keys.insert(0, keyboard(VK_SHIFT, true));
            keys.push(keyboard(VK_SHIFT, false));
        }
        Some(keys)
    }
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
        Hold::Backspace => keyboard(VK_BACK, down),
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

    /// As the key for it if there is one, since shortcuts look for that, or
    /// else by what it is, so any keyboard layout will do.
    pub fn type_char(&mut self, c: char) {
        if c == ' ' {
            // The real key, which also presses buttons and plays videos.
            send(&[keyboard(VK_SPACE, true), keyboard(VK_SPACE, false)]);
            return;
        }
        if let Some(keys) = keys_for(c) {
            send(&keys);
            return;
        }
        let key = |unit, up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: unit, dwFlags: KEYEVENTF_UNICODE | up, time: 0, dwExtraInfo: OURS } } };
        let mut units = [0; 2];
        let all: Vec<_> = c.encode_utf16(&mut units).iter().flat_map(|u| [key(*u, 0), key(*u, KEYEVENTF_KEYUP)]).collect();
        send(&all);
    }

    pub fn tap(&mut self, what: Tap) {
        let vk = match what {
            Tap::Escape => VK_ESCAPE,
            Tap::Enter => VK_RETURN,
            Tap::Backspace => VK_BACK,
            Tap::Back => VK_BROWSER_BACK,
            Tap::Forward => VK_BROWSER_FORWARD,
            Tap::Launcher => VK_LWIN,
        };
        send(&[keyboard(vk, true), keyboard(vk, false)]);
    }
}

/// Asks what's being typed into. Programs can be slow to say, so a thread of its
/// own does the asking, and only while typing.
#[derive(Default)]
pub struct Focus {
    ask: Option<std::sync::mpsc::Sender<u32>>,
    told: Option<std::sync::mpsc::Receiver<(u32, crate::Focused)>>,
    /// Which time the keyboard is open. Anything about an earlier one is old.
    turn: u32,
    asked: Option<Instant>,
    known: Option<crate::Focused>,
}

impl Focus {
    /// `None` until it's known. Where the text cursor is, is from when typing
    /// started.
    pub fn look(&mut self, typing: bool) -> Option<crate::Focused> {
        if !typing {
            if self.asked.take().is_some() {
                self.turn += 1;
                self.known = None;
            }
            return None;
        }
        if self.ask.is_none() {
            let (ask, asked) = std::sync::mpsc::channel();
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || answer(asked, tell));
            (self.ask, self.told) = (Some(ask), Some(told));
        }
        let turn = self.turn;
        if let Some((_, f)) = self.told.as_ref().and_then(|t| t.try_iter().filter(|t| t.0 == turn).last()) {
            let text = self.known.and_then(|k| k.text).or(f.text);
            (self.known, self.asked) = (Some(crate::Focused { text, ..f }), Some(Instant::now()));
        } else if self.asked.is_none_or(|t| t.elapsed() > Duration::from_millis(if self.known.is_some_and(|k| k.text.is_none()) { 40 } else { 150 })) {
            let _ = self.ask.as_ref().map(|a| a.send(turn));
            self.asked = Some(Instant::now());
        }
        self.known
    }
}

fn answer(asked: std::sync::mpsc::Receiver<u32>, tell: std::sync::mpsc::Sender<(u32, crate::Focused)>) {
    use ::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
    use ::windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
    // SAFETY: COM is started here, and everything made with it is gone before it ends.
    unsafe {
        let started = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(ui) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
            // The time it's for, and how often it's been asked where the text is.
            let mut last = (0, 0);
            while let Ok(mut turn) = asked.recv() {
                while let Ok(newer) = asked.try_recv() {
                    turn = newer;
                }
                let on = ui.GetFocusedElement();
                // If a program won't say, it gets no suggestions.
                let private = on.as_ref().map_or(true, |e| e.CurrentIsPassword().map_or(true, |p| p.as_bool()));
                // Browsers only start to say once they've been asked, so more than
                // once, but the keyboard doesn't chase it.
                last = if last.0 == turn { (turn, last.1 + 1) } else { (turn, 0) };
                let text = if last.1 > 8 { None } else { classic_caret().or_else(|| on.ok().and_then(|e| caret(&e))) };
                if tell.send((turn, crate::Focused { private, text })).is_err() {
                    break;
                }
            }
        }
        if started.is_ok() {
            CoUninitialize();
        }
    }
}

/// Where Windows itself draws the text cursor, for programs that let it.
fn classic_caret() -> Option<(i32, i32)> {
    // SAFETY: plain queries into structs of the right size.
    unsafe {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..std::mem::zeroed() };
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        if thread == 0 || GetGUIThreadInfo(thread, &mut info) == 0 || info.hwndCaret.is_null() || info.rcCaret.bottom <= info.rcCaret.top {
            return None;
        }
        let mut p = POINT { x: info.rcCaret.left, y: (info.rcCaret.top + info.rcCaret.bottom) / 2 };
        (ClientToScreen(info.hwndCaret, &mut p) != 0).then_some((p.x, p.y))
    }
}

/// Where the text cursor is by what a program tells screen readers, or else the
/// box, if it's too small for that to matter.
fn caret(on: &::windows::Win32::UI::Accessibility::IUIAutomationElement) -> Option<(i32, i32)> {
    use ::windows::Win32::UI::Accessibility::*;
    // SAFETY: calls on live objects, whose results own themselves.
    unsafe {
        let two = on.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id).and_then(|p| p.GetCaretRange(&mut Default::default()));
        let range = two.or_else(|_| on.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)?.GetSelection()?.GetElement(0));
        let at = range.ok().and_then(|r| {
            first_box(&r).or_else(|| {
                // A cursor has no width, but the letter it's at does.
                r.ExpandToEnclosingUnit(TextUnit_Character).ok()?;
                first_box(&r)
            })
        });
        at.or_else(|| {
            let b = on.CurrentBoundingRectangle().ok()?;
            (b.bottom > b.top && b.bottom - b.top <= 160).then_some((b.left, (b.top + b.bottom) / 2))
        })
    }
}

fn first_box(range: &::windows::Win32::UI::Accessibility::IUIAutomationTextRange) -> Option<(i32, i32)> {
    use ::windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetElement};
    // SAFETY: the array is of doubles, left, top, width and height by turns, and
    // is ours to let go of.
    unsafe {
        let boxes = range.GetBoundingRectangles().ok().filter(|b| !b.is_null())?;
        let mut n = [0f64; 4];
        let whole = (0..4).all(|i| SafeArrayGetElement(boxes, &(i as i32), (&raw mut n[i]).cast()).is_ok());
        let _ = SafeArrayDestroy(boxes);
        (whole && n[3] > 0.0).then_some((n[0] as i32, (n[1] + n[3] / 2.0) as i32))
    }
}

/// Whether any mouse button is down, or was since the last time.
pub fn mouse_down() -> bool {
    // All three are asked, so that none is left over for next time.
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().fold(false, |down, b| (unsafe { GetAsyncKeyState(b as i32) } as u16 & 0x8001 != 0) | down)
}

pub fn near_pointer() -> Option<crate::Near> {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: a plain query into a struct of the right size.
    if unsafe { GetCursorPos(&mut p) } == 0 { None } else { near((p.x, p.y)) }
}

pub fn near((x, y): (i32, i32)) -> Option<crate::Near> {
    // SAFETY: plain queries into structs of the right size.
    unsafe {
        let p = POINT { x, y };
        let screen = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        let (mut dpi, mut same) = (96, 96);
        if GetMonitorInfoW(screen, &mut info) == 0 || GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) != 0 {
            return None;
        }
        let v = |n: i32| n as f32 * 96.0 / dpi as f32;
        let (w, m) = (info.rcWork, info.rcMonitor);
        Some(crate::Near { screen: screen as u64, at: (v(x), v(y)), global: (x, y), room: (v(w.left), v(w.top), v(w.right), v(w.bottom)), height: v(m.bottom - m.top) })
    }
}

/// The program in front. It's asked only where it's installed, which games that
/// guard against cheating allow. `None` when there's none, or it won't say.
pub fn front() -> Option<crate::Front> {
    // SAFETY: plain queries, with room for what they give and its size, and the
    // process is closed again.
    unsafe {
        let window = GetForegroundWindow();
        let mut process = 0;
        if window.is_null() || GetWindowThreadProcessId(window, &mut process) == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let (mut path, mut length) = ([0u16; 1024], 1024);
        let known = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) != 0;
        CloseHandle(handle);
        if !known {
            return None;
        }
        let path = std::path::PathBuf::from(String::from_utf16_lossy(&path[..length as usize]));
        let (mut w, mut info): (_, MONITORINFO) = (std::mem::zeroed(), std::mem::zeroed());
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let s = &mut info;
        // Maximized windows reach past the edges, but keep a title bar.
        let fills = GetWindowRect(window, &mut w) != 0
            && GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), s) != 0
            && w.left <= s.rcMonitor.left
            && w.top <= s.rcMonitor.top
            && w.right >= s.rcMonitor.right
            && w.bottom >= s.rcMonitor.bottom
            && GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION;
        Some(crate::Front { process, path, fills, game: false })
    }
}

/// Folders games are installed in, beyond the ones known by name: GOG's.
pub fn game_folders() -> Vec<std::path::PathBuf> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut found = Vec::new();
    // SAFETY: names that end in zero, buffers with their sizes, and a key that's
    // closed again.
    unsafe {
        let mut games: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide(r"SOFTWARE\GOG.com\Games").as_ptr(), 0, KEY_READ | KEY_WOW64_32KEY, &mut games) != 0 {
            return found;
        }
        for i in 0.. {
            let (mut name, mut length) = ([0u16; 256], 256);
            if RegEnumKeyExW(games, i, name.as_mut_ptr(), &mut length, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                break;
            }
            let (mut path, mut size) = ([0u16; 1024], 2048);
            if RegGetValueW(games, name.as_ptr(), wide("path").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), path.as_mut_ptr().cast(), &mut size) == 0 {
                let end = path.iter().position(|c| *c == 0).unwrap_or(path.len());
                found.push(String::from_utf16_lossy(&path[..end]).into());
            }
        }
        RegCloseKey(games);
    }
    found
}

/// Keeps a window from ever taking focus, even when it's clicked.
///
/// # Safety
/// `hwnd` is a live window of this thread's.
pub unsafe fn float(hwnd: *mut core::ffi::c_void) {
    // SAFETY: as above.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | (WS_EX_LAYERED | WS_EX_NOACTIVATE) as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        // GPUI leaves a title bar style on, which draws a thin line along the top.
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) & !(WS_CAPTION as isize) | WS_POPUP as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        // GPUI asks to be brought to the front by a click, whatever its style.
        SetWindowSubclass(hwnd, Some(unfocused), 1, 0);
    }
}

/// Puts a window at this place and size, given like `near`'s. GPUI hears
/// of it at once, so not while it's busy.
///
/// # Safety
/// `hwnd` is a live window of this thread's.
pub unsafe fn move_window(hwnd: *mut core::ffi::c_void, near: &crate::Near, (x, y, w, h): (f32, f32, f32, f32)) {
    // SAFETY: as above.
    unsafe {
        let (mut dpi, mut same) = (96, 96);
        GetDpiForMonitor(near.screen as _, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        let v = |n: f32| (n * dpi as f32 / 96.0).round() as i32;
        SetWindowPos(hwnd, std::ptr::null_mut(), v(x), v(y), v(w), v(h), SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Puts the pointer somewhere in a window of ours, `at` from the top left of what
/// it draws.
///
/// # Safety
/// `hwnd` is a live window of this thread's.
pub unsafe fn point_in(hwnd: *mut core::ffi::c_void, at: (f32, f32), _height: f32, scale: f32) {
    let mut p = POINT { x: (at.0 * scale) as i32, y: (at.1 * scale) as i32 };
    // SAFETY: as above.
    unsafe {
        if ClientToScreen(hwnd, &mut p) != 0 {
            SetCursorPos(p.x, p.y);
        }
    }
}

unsafe extern "system" fn unfocused(hwnd: *mut core::ffi::c_void, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    // SAFETY: what Windows handed over, handed on.
    unsafe { DefSubclassProc(hwnd, message, w, l) }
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
/// Only asked where reading one takes a permission.
pub fn steam_controller() -> bool {
    false
}
pub fn may_listen() -> bool {
    true
}
#[derive(Default)]
pub struct Listening(());
impl Listening {
    pub fn look(&mut self) -> bool {
        true
    }
}
pub fn ask_permission(_: crate::Permission) {}
pub fn open_privacy(_: crate::Permission) {}
pub fn adds_by_hand() -> bool {
    false
}
/// Only a Mac needs it.
///
/// # Safety
/// None needed here.
pub unsafe fn set_beside(_: *mut std::ffi::c_void, _: (f32, f32), _: bool) {}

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

/// Lets another program of ours take the front, just after a click on us.
pub fn let_front(pid: u32) {
    unsafe { AllowSetForegroundWindow(pid) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// So the guard has no window, and outlives a closed terminal.
pub fn detach(c: &mut std::process::Command) {
    std::os::windows::process::CommandExt::creation_flags(c, CREATE_NO_WINDOW);
}

/// Whether a program is whole, and signed by Awesome Machinery with a certificate
/// Windows trusts.
pub fn check_signed(program: &std::path::Path) -> Result<(), String> {
    use windows_sys::Win32::Security::Cryptography::{CERT_NAME_ATTR_TYPE, CertGetNameStringW};
    use windows_sys::Win32::Security::WinTrust::*;
    let path: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(program.as_os_str()).chain([0]).collect();
    let mut file = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: path.as_ptr(), ..Default::default() };
    // SAFETY: zeroes are none of each, and all that's needed is set below.
    let mut asked: WINTRUST_DATA = unsafe { std::mem::zeroed() };
    asked.cbStruct = size_of::<WINTRUST_DATA>() as u32;
    asked.dwUIChoice = WTD_UI_NONE;
    asked.fdwRevocationChecks = WTD_REVOKE_NONE;
    asked.dwUnionChoice = WTD_CHOICE_FILE;
    asked.Anonymous.pFile = &mut file;
    asked.dwStateAction = WTD_STATEACTION_VERIFY;
    let mut kind = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: structures with their sizes that outlive the calls, pointers checked
    // before they're followed, and what was opened is closed.
    unsafe {
        let said = WinVerifyTrust(std::ptr::null_mut(), &mut kind, (&raw mut asked).cast());
        let mut by = String::new();
        let found = WTHelperProvDataFromStateData(asked.hWVTStateData);
        if said == 0 && !found.is_null() {
            let signer = WTHelperGetProvSignerFromChain(found, 0, 0, 0);
            if !signer.is_null() && (*signer).csCertChain > 0 && !(*signer).pasCertChain.is_null() {
                let mut name = [0u16; 256];
                let organization = c"2.5.4.10";
                let n = CertGetNameStringW((*(*signer).pasCertChain).pCert, CERT_NAME_ATTR_TYPE, 0, organization.as_ptr().cast(), name.as_mut_ptr(), name.len() as u32);
                by = String::from_utf16_lossy(&name[..(n as usize).saturating_sub(1)]);
            }
        }
        asked.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(std::ptr::null_mut(), &mut kind, (&raw mut asked).cast());
        match said {
            0 if by == "Awesome Machinery, LLC" => Ok(()),
            0 => Err(format!("signed by someone else: {by}")),
            _ => Err(format!("not signed: {said:#x}")),
        }
    }
}

/// Windows ends it by its handle.
pub fn end_in(_: &std::path::Path) {}

/// Ends another copy of this app that's running for the same person. Not the
/// copies it started: its guard lets go of what it held, and they end after it.
pub fn end_other() {
    let session = |pid| {
        let mut s = 0;
        // SAFETY: room for the answer.
        (unsafe { ProcessIdToSessionId(pid, &mut s) } != 0).then_some(s)
    };
    let mut ours = Vec::new();
    // SAFETY: a list that's closed again, read with its documented calls.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(list, &mut p);
        while more != 0 {
            let end = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            if String::from_utf16_lossy(&p.szExeFile[..end]).eq_ignore_ascii_case("ControllerEverywhere.exe") {
                ours.push((p.th32ProcessID, p.th32ParentProcessID));
            }
            more = Process32NextW(list, &mut p);
        }
        CloseHandle(list);
    }
    let me = std::process::id();
    for (pid, parent) in &ours {
        if *pid != me && !ours.iter().any(|(p, _)| p == parent) && session(*pid) == session(me) {
            // SAFETY: a process opened for this alone, and closed again.
            unsafe {
                let handle = OpenProcess(PROCESS_TERMINATE, 0, *pid);
                if !handle.is_null() {
                    TerminateProcess(handle, 1);
                    CloseHandle(handle);
                }
            }
        }
    }
}

/// Whether a program is still running.
pub fn running(process: u32) -> bool {
    // SAFETY: a process opened for this alone, and closed again.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return false;
        }
        let mut code = 0;
        let known = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        known && code == STILL_ACTIVE as u32
    }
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

/// Notices Steam moving the pointer or clicking, while it's asked to. Windows
/// says what a program sent, and what we sent has our mark. Keys aren't looked at.
#[derive(Default)]
pub struct Others(Option<u32>, bool);

static OTHERS: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows passes this struct for HC_ACTION.
        let m = unsafe { &*(l as *const MSLLHOOKSTRUCT) };
        if m.flags & LLMHF_INJECTED != 0 && m.dwExtraInfo != OURS {
            OTHERS.store(true, Relaxed);
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

/// Asks its thread to start looking, or to stop.
const LOOKING: u32 = WM_APP + 1;

impl Others {
    /// Looks only while `on`, on a thread of its own, so nobody's mouse waits.
    pub fn set(&mut self, on: bool) {
        if on == self.1 {
            return;
        }
        let thread = *self.0.get_or_insert_with(|| {
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || unsafe {
                let mut m: MSG = std::mem::zeroed();
                // Asking for a message is what makes somewhere to send them.
                PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                let _ = tell.send(windows_sys::Win32::System::Threading::GetCurrentThreadId());
                let mut hook: HHOOK = std::ptr::null_mut();
                while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                    if m.message != LOOKING {
                        continue;
                    }
                    if m.wParam == 1 && hook.is_null() {
                        hook = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), GetModuleHandleW(std::ptr::null()), 0);
                    } else if m.wParam == 0 && !hook.is_null() {
                        UnhookWindowsHookEx(hook);
                        hook = std::ptr::null_mut();
                    }
                }
            });
            told.recv().unwrap_or(0)
        });
        // SAFETY: a message with a number in it, to our own thread.
        self.1 = if unsafe { PostThreadMessageW(thread, LOOKING, on as usize, 0) } != 0 { on } else { self.1 };
    }

    /// Whether anything has moved since the last call.
    pub fn moved(&self) -> bool {
        OTHERS.swap(false, Relaxed)
    }

    /// Whether Steam is running, as it tells its own programs.
    pub fn steam() -> bool {
        let (key, name) = (wide(r"Software\Valve\Steam\ActiveProcess"), wide("pid"));
        let (mut process, mut size) = (0u32, 4u32);
        // SAFETY: names that end in zero, and a number of the size given.
        let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut process).cast(), &mut size) };
        found == 0 && process != 0 && running(process)
    }
}
