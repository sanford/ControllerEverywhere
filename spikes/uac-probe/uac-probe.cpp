// Phase 0.2: can a helper running as the system read a controller and click on
// a real Windows permission prompt?
//
// Started by uac-test.ps1. Nothing here runs until the user approves it.
//
//   uac-probe --install   (as administrator) copies itself to a folder only
//                         administrators can change, starts a temporary service
//                         already marked for deletion, waits, and removes both
//   uac-probe --service   started by Windows; starts --drive in the user's session
//   uac-probe --drive     reads the controller; left stick moves, A clicks
//   uac-probe --harmless  what the test prompts are for: does nothing
//
// The accessibility version (access-test.ps1) needs no service. It registers
// uac-access.exe, this same program without a console window, and Windows
// starts it with --access at each prompt:
//   uac-probe --access-install / --access-remove   (as administrator)
//
// Rules for --drive: it acts only while Windows' own consent.exe has its prompt
// on the secure desktop and the PC isn't locked. It takes nothing from other
// programs except a request to stop. It ends by itself after ten minutes.
//
// Following what alto's screen-admin does; needs GameInput.h (v4) and
// GameInput.cpp from github.com/microsoftconnect/GameInput beside it.
#include <windows.h>
#include <math.h>
#include <sddl.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>
#include <tlhelp32.h>
#include <wtsapi32.h>
#include <xinput.h>
#include "GameInput.h"
using namespace GameInput::v4;
#pragma comment(lib, "gdi32.lib")
#pragma comment(lib, "user32.lib")

static const wchar_t* SERVICE = L"ControllerUacTest";
static const wchar_t* DIR = L"C:\\Program Files\\ControllerUacTest";
static const wchar_t* EXE = L"C:\\Program Files\\ControllerUacTest\\uac-probe.exe";
static const wchar_t* LOG = L"C:\\Program Files\\ControllerUacTest\\log.txt";
static const wchar_t* ACCESS_DIR = L"C:\\Program Files\\ControllerAccessTest";
static const wchar_t* ACCESS_EXE = L"C:\\Program Files\\ControllerAccessTest\\uac-access.exe";
static const wchar_t* ACCESS_LOG = L"C:\\Program Files\\ControllerAccessTest\\log.txt";
static const wchar_t* ACCESS_KEY = L"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Accessibility\\ATs\\controlleraccesstest";
static bool access_mode;
static const wchar_t* STOP = L"Global\\ControllerUacTestStop";
static const ULONGLONG LIMIT = 10 * 60 * 1000;

static HANDLE log_file = INVALID_HANDLE_VALUE;
static ULONGLONG t0 = GetTickCount64();

static void say(const char* f, ...) {
    char b[600]; int n;
    if (access_mode) { SYSTEMTIME c; GetLocalTime(&c); n = sprintf_s(b, "%02d:%02d:%02d.%03d [%lu]  ", c.wHour, c.wMinute, c.wSecond, c.wMilliseconds, GetCurrentProcessId()); }
    else n = sprintf_s(b, "%7.2f  ", (GetTickCount64() - t0) / 1000.0);
    va_list a; va_start(a, f); n += vsprintf_s(b + n, sizeof b - n - 2, f, a); va_end(a);
    b[n++] = '\r'; b[n++] = '\n';
    DWORD put;
    if (log_file != INVALID_HANDLE_VALUE) WriteFile(log_file, b, n, &put, nullptr);
    else fwrite(b, 1, n, stdout);
}

static void open_log(DWORD how) {
    log_file = CreateFileW(access_mode ? ACCESS_LOG : LOG, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, how, FILE_ATTRIBUTE_NORMAL, nullptr);
}

// ---------------------------------------------------------------- the driver

static FILETIME prompt_born;
static double since(FILETIME f) {
    FILETIME n; GetSystemTimeAsFileTime(&n);
    return double(LONGLONG((ULONGLONG(n.dwHighDateTime) << 32 | n.dwLowDateTime) - (ULONGLONG(f.dwHighDateTime) << 32 | f.dwLowDateTime))) / 1e7;
}

/// Windows' own prompt is up in this session, and nobody has locked the PC.
static bool prompt_showing() {
    DWORD mine = 0; ProcessIdToSessionId(GetCurrentProcessId(), &mine);
    wchar_t want[MAX_PATH]; GetSystemDirectoryW(want, MAX_PATH); wcscat_s(want, L"\\consent.exe");
    bool consent = false, locked = false;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return false;
    PROCESSENTRY32W e = {sizeof e};
    for (BOOL ok = Process32FirstW(snap, &e); ok; ok = Process32NextW(snap, &e)) {
        bool c = !_wcsicmp(e.szExeFile, L"consent.exe"), l = !_wcsicmp(e.szExeFile, L"LogonUI.exe");
        DWORD s = 0;
        if ((!c && !l) || !ProcessIdToSessionId(e.th32ProcessID, &s) || s != mine) continue;
        if (l) { locked = true; continue; }
        if (HANDLE p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, e.th32ProcessID)) {
            wchar_t path[MAX_PATH]; DWORD n = MAX_PATH;
            if (QueryFullProcessImageNameW(p, 0, path, &n) && !_wcsicmp(path, want)) { consent = true; FILETIME a, b, c; GetProcessTimes(p, &prompt_born, &a, &b, &c); }
            CloseHandle(p);
        }
    }
    CloseHandle(snap);
    return consent && !locked;
}

struct Pad { bool seen, a, view; float x, y; };

static float dead(float v) { float m = fabsf(v); return m < 0.18f ? 0 : (m - 0.18f) / 0.82f * (v < 0 ? -1 : 1); }

static Pad from_xinput(decltype(&XInputGetState) get) {
    Pad p = {};
    for (DWORD i = 0; get && i < XUSER_MAX_COUNT; i++) {
        XINPUT_STATE s;
        if (get(i, &s) != ERROR_SUCCESS) continue;
        p.seen = true;
        p.a |= (s.Gamepad.wButtons & XINPUT_GAMEPAD_A) != 0;
        p.view |= (s.Gamepad.wButtons & XINPUT_GAMEPAD_BACK) != 0;
        float x = dead(s.Gamepad.sThumbLX / 32767.0f), y = dead(s.Gamepad.sThumbLY / 32767.0f);
        if (hypotf(x, y) > hypotf(p.x, p.y)) p.x = x, p.y = y;
    }
    return p;
}

static Pad from_gameinput(IGameInput* gi) {
    Pad p = {};
    IGameInputReading* r = nullptr;
    if (!gi || FAILED(gi->GetCurrentReading(GameInputKindGamepad, nullptr, &r))) return p;
    GameInputGamepadState s;
    if (r->GetGamepadState(&s)) p = {true, (s.buttons & GameInputGamepadA) != 0, (s.buttons & GameInputGamepadView) != 0, dead(s.leftThumbstickX), dead(s.leftThumbstickY)};
    r->Release();
    return p;
}

static volatile LONG clicking, a_down;

// A whole click, sent only once A is up. A click brings the prompt to the front,
// and if A is still held then, Windows presses the highlighted button itself.
static void click() {
    Sleep(30); // Lets Windows see that A is up too.
    clicking = 1;
    INPUT i = {INPUT_MOUSE}; i.mi.dwFlags = MOUSEEVENTF_LEFTDOWN;
    UINT n = SendInput(1, &i, sizeof i); DWORD e = n ? 0 : GetLastError();
    Sleep(40);
    i.mi.dwFlags = MOUSEEVENTF_LEFTUP; UINT up = SendInput(1, &i, sizeof i);
    Sleep(20);
    clicking = 0;
    POINT p = {}; GetCursorPos(&p);
    say("click at %ld,%ld: %s (error %lu)", p.x, p.y, n && up ? "sent" : "REFUSED", e);
}

// Windows also turns the controller into "gamepad keys" that move between
// buttons and press them, so A could press Yes while the pointer is on No.
// These are swallowed. Such a hook sees only the desktop its thread is on, so
// each desktop gets its own.
static volatile LONG swallowed, nav_keys, typed;
static HANDLE quiet_thread;
static DWORD quiet_id;

static LRESULT CALLBACK on_key(int code, WPARAM w, LPARAM l) {
    if (code == HC_ACTION) {
        DWORD vk = reinterpret_cast<KBDLLHOOKSTRUCT*>(l)->vkCode;
        // Someone is using a real keyboard (which key isn't noted).
        if (w == WM_KEYDOWN && !(reinterpret_cast<KBDLLHOOKSTRUCT*>(l)->flags & LLKHF_INJECTED) && !(vk >= VK_GAMEPAD_A && vk <= VK_GAMEPAD_RIGHT_THUMBSTICK_LEFT)) InterlockedExchange(&typed, 1);
        // Only whether the prompt's own navigation keys arrive, never what's typed.
        if (w == WM_KEYDOWN && (vk == VK_TAB || vk == VK_RETURN || (vk >= VK_LEFT && vk <= VK_DOWN))) InterlockedIncrement(&nav_keys);
        if (vk >= VK_GAMEPAD_A && vk <= VK_GAMEPAD_RIGHT_THUMBSTICK_LEFT) { if (w == WM_KEYDOWN) InterlockedIncrement(&swallowed); return 1; }
    }
    return CallNextHookEx(nullptr, code, w, l);
}

static DWORD WINAPI quiet_main(void* ready) {
    MSG m; PeekMessageW(&m, nullptr, WM_USER, WM_USER, PM_NOREMOVE); // Makes the queue before anyone posts to it.
    HDESK d = OpenInputDesktop(0, FALSE, GENERIC_ALL);
    bool ok = d && SetThreadDesktop(d);
    HHOOK h = ok ? SetWindowsHookExW(WH_KEYBOARD_LL, on_key, GetModuleHandleW(nullptr), 0) : nullptr;
    say("blocking Windows' controller navigation here: %s (error %lu)", h ? "yes" : "NO", h ? 0 : GetLastError());
    SetEvent(ready);
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {}
    if (h) UnhookWindowsHookEx(h);
    return 0;
}

static void quiet_stop() {
    if (!quiet_thread) return;
    PostThreadMessageW(quiet_id, WM_QUIT, 0, 0);
    WaitForSingleObject(quiet_thread, 1000);
    CloseHandle(quiet_thread); quiet_thread = nullptr;
    LONG n = InterlockedExchange(&swallowed, 0);
    say("gamepad keys stopped there: %ld; tab, enter and arrow keys seen: %ld", n, InterlockedExchange(&nav_keys, 0));
}

static void quiet_start() {
    quiet_stop();
    HANDLE ready = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    quiet_thread = CreateThread(nullptr, 0, quiet_main, ready, 0, &quiet_id);
    WaitForSingleObject(ready, 1000);
    // Left open if the thread was slow, as it may still signal it.
    if (WaitForSingleObject(ready, 0) == WAIT_OBJECT_0) CloseHandle(ready);
}

// Windows sends its controller navigation to the window in front, by a route the
// hook can't see at a prompt. So a small window of ours takes the front spot
// and gets it instead. Mouse clicks still reach the prompt. It also says what
// the controls do. The first real key press hands the front spot back.
static volatile LONG front_keys, front_taken, front_lost;
static HANDLE front_thread;
static DWORD front_id;

static LRESULT CALLBACK front_proc(HWND h, UINT m, WPARAM w, LPARAM l) {
    if (m == WM_KEYDOWN && w >= VK_GAMEPAD_A && w <= VK_GAMEPAD_RIGHT_THUMBSTICK_LEFT) InterlockedIncrement(&front_keys);
    if (m == WM_PAINT) {
        PAINTSTRUCT ps; HDC dc = BeginPaint(h, &ps); RECT r; GetClientRect(h, &r);
        FillRect(dc, &r, static_cast<HBRUSH>(GetStockObject(BLACK_BRUSH)));
        HFONT f = CreateFontW(-(r.bottom * 2 / 5), 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
        HGDIOBJ old = SelectObject(dc, f); SetTextColor(dc, RGB(255, 255, 255)); SetBkMode(dc, TRANSPARENT);
        DrawTextW(dc, L"Left stick moves the pointer.  A clicks.", -1, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, old); DeleteObject(f); EndPaint(h, &ps); return 0;
    }
    return DefWindowProcW(h, m, w, l);
}

static bool to_front(HWND h) {
    if (GetForegroundWindow() == h) return true;
    SetForegroundWindow(h);
    if (GetForegroundWindow() == h) return true;
    DWORD other = GetWindowThreadProcessId(GetForegroundWindow(), nullptr), me = GetCurrentThreadId();
    if (other && other != me && AttachThreadInput(me, other, TRUE)) { SetForegroundWindow(h); SetFocus(h); AttachThreadInput(me, other, FALSE); }
    return GetForegroundWindow() == h;
}

static DWORD WINAPI front_main(void*) {
    MSG m; PeekMessageW(&m, nullptr, WM_USER, WM_USER, PM_NOREMOVE);
    HDESK d = OpenInputDesktop(0, FALSE, GENERIC_ALL);
    if (!d || !SetThreadDesktop(d)) { say("front window: no desktop (error %lu)", GetLastError()); return 0; }
    WNDCLASSW c = {}; c.lpfnWndProc = front_proc; c.hInstance = GetModuleHandleW(nullptr); c.lpszClassName = L"ControllerUacFront"; c.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    RegisterClassW(&c);
    HWND before = GetForegroundWindow();
    int sw = GetSystemMetrics(SM_CXSCREEN), sh = GetSystemMetrics(SM_CYSCREEN), w = sh * 3 / 5, h = sh / 18;
    HWND me = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, c.lpszClassName, L"Controller help", WS_POPUP, (sw - w) / 2, sh - h * 2, w, h, nullptr, nullptr, c.hInstance, nullptr);
    if (!me) { say("front window: not made (error %lu)", GetLastError()); return 0; }
    ShowWindow(me, SW_SHOW);
    bool ok = to_front(me), gave_back = false;
    say("front window: shown, in front: %s", ok ? "yes" : "NO");
    SetTimer(me, 1, 30, nullptr);
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        if (m.message == WM_TIMER && !gave_back) {
            if (typed) { gave_back = true; if (before) SetForegroundWindow(before); say("front window: keyboard used, front spot handed back"); }
            else if (GetForegroundWindow() != me && !clicking) { InterlockedIncrement(&front_lost); say("front window: was behind%s", a_down ? ", WHILE A WAS HELD" : ""); if (to_front(me)) InterlockedIncrement(&front_taken); }
        }
        TranslateMessage(&m); DispatchMessageW(&m);
    }
    DestroyWindow(me);
    return 0;
}

static void front_stop() {
    if (!front_thread) return;
    PostThreadMessageW(front_id, WM_QUIT, 0, 0);
    WaitForSingleObject(front_thread, 1000); CloseHandle(front_thread); front_thread = nullptr;
    say("front window: got %ld gamepad keys; found itself behind %ld times, took the front back %ld times", front_keys, front_lost, front_taken);
}
static void front_start() {
    front_stop(); front_keys = front_lost = front_taken = typed = 0;
    front_thread = CreateThread(nullptr, 0, front_main, nullptr, 0, &front_id);
}

static LONG WINAPI on_crash(EXCEPTION_POINTERS* e) {
    say("CRASHED: 0x%08lx at offset 0x%llx", e->ExceptionRecord->ExceptionCode, ULONGLONG(e->ExceptionRecord->ExceptionAddress) - ULONGLONG(GetModuleHandleW(nullptr)));
    return EXCEPTION_EXECUTE_HANDLER;
}

static int drive() {
    open_log(OPEN_ALWAYS);
    SetUnhandledExceptionFilter(on_crash);
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    PSECURITY_DESCRIPTOR sd = nullptr;
    // Anyone may ask it to stop; that's all anyone may ask.
    ConvertStringSecurityDescriptorToSecurityDescriptorW(L"D:(A;;GA;;;SY)(A;;0x100002;;;WD)", SDDL_REVISION_1, &sd, nullptr);
    SECURITY_ATTRIBUTES sa = {sizeof sa, sd, FALSE};
    // The accessibility version takes no requests at all: Windows ends it.
    HANDLE stop = access_mode ? CreateEventW(nullptr, TRUE, FALSE, nullptr) : CreateEventW(&sa, TRUE, FALSE, STOP);
    bool old_stop = !access_mode && GetLastError() == ERROR_ALREADY_EXISTS;
    if (!stop) { say("no stop event: %lu", GetLastError()); return 1; }
    // Still open somewhere from the last run, and still saying stop.
    if (old_stop) { ResetEvent(stop); say("cleared an old stop request"); }

    HMODULE xi = LoadLibraryExW(L"xinput1_4.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    auto get = xi ? reinterpret_cast<decltype(&XInputGetState)>(GetProcAddress(xi, "XInputGetState")) : nullptr;
    IGameInput* gi = nullptr;
    HRESULT hr = GameInputCreate(&gi);
    if (SUCCEEDED(hr)) gi->EnableBackgroundInput(true); else gi = nullptr;
    char who[64] = ""; DWORD n = sizeof who; GetUserNameA(who, &n);
    DWORD session = 0; ProcessIdToSessionId(GetCurrentProcessId(), &session);
    say("driver ready: running as %s, session %lu, XInput %s, GameInput 0x%08lx", who, session, get ? "yes" : "no", hr);

    HDESK desk = nullptr;
    wchar_t name[64] = L"";
    bool been_there = false, on = false, holding = false, armed = false, seen_x = false, seen_g = false, moved_x = false, moved_g = false;
    float fx = 0, fy = 0;
    ULONGLONG view_since = 0, checked = 0;
    LARGE_INTEGER hz, last, now;
    QueryPerformanceFrequency(&hz); QueryPerformanceCounter(&last);
    while (WaitForSingleObject(stop, 4) == WAIT_TIMEOUT && (access_mode || GetTickCount64() - t0 < LIMIT)) {
        QueryPerformanceCounter(&now);
        float dt = min(0.05f, float(now.QuadPart - last.QuadPart) / hz.QuadPart); last = now;
        ULONGLONG t = GetTickCount64();
        if (t - checked >= 50) {
            checked = t;
            wchar_t is[64] = L"?"; DWORD got;
            HDESK d = OpenInputDesktop(0, FALSE, GENERIC_ALL);
            if (d) GetUserObjectInformationW(d, UOI_NAME, is, sizeof is, &got);
            if (wcscmp(is, name) && !(access_mode && wcscmp(is, L"Winlogon"))) {
                bool ok = d && SetThreadDesktop(d);
                say("desktop showing: %ls, joined: %s", is, ok ? "yes" : "no");
                if (ok) { if (desk) CloseDesktop(desk); desk = d; d = nullptr; wcscpy_s(name, is); quiet_start(); }
            }
            if (d) CloseDesktop(d);
            // Only for the secure desktop; back on the ordinary one, it's finished.
            if (!wcscmp(is, L"Winlogon")) been_there = true;
            else if (access_mode && (been_there || t - t0 > 5000)) { say("secure desktop gone"); break; }
            bool should = !wcscmp(name, L"Winlogon") && prompt_showing();
            if (should != on) {
                if (!should && holding) { holding = false; say("the prompt closed WHILE A WAS HELD, not by a click of ours"); }
                on = should; armed = false; seen_x = seen_g = moved_x = moved_g = false;
                POINT p = {}; GetCursorPos(&p); fx = float(p.x); fy = float(p.y);
                if (on) { // Does the block work here at all? Right stick left moves nothing.
                    INPUT k[2] = {{INPUT_KEYBOARD}, {INPUT_KEYBOARD}};
                    k[0].ki.wVk = k[1].ki.wVk = VK_GAMEPAD_RIGHT_THUMBSTICK_LEFT; k[1].ki.dwFlags = KEYEVENTF_KEYUP;
                    LONG had = swallowed; UINT n = SendInput(2, k, sizeof(INPUT)); Sleep(30);
                    say("a test gamepad key of ours: %u sent, %ld stopped", n, swallowed - had);
                }
                if (on) front_start(); else front_stop();
                say(on ? "PROMPT UP: the controller drives it" : "prompt gone: hands off");
                if (on) say("ready %.2f s after Windows started the prompt", since(prompt_born));
            }
        }
        Pad x = from_xinput(get), g = from_gameinput(gi);
        bool view = x.view || g.view;
        if (!view) view_since = 0; else if (!view_since) view_since = t; else if (t - view_since > 2000) { say("View held: stopping"); break; }
        if (!on) continue;
        if (x.seen && !seen_x) { seen_x = true; say("XInput sees a controller at the prompt"); }
        if (g.seen && !seen_g) { seen_g = true; say("GameInput sees a controller at the prompt"); }
        if ((x.x || x.y || x.a) && !moved_x) { moved_x = true; say("XInput: live input at the prompt"); }
        if ((g.x || g.y || g.a) && !moved_g) { moved_g = true; say("GameInput: live input at the prompt"); }
        float sx = hypotf(x.x, x.y) >= hypotf(g.x, g.y) ? x.x : g.x, sy = hypotf(x.x, x.y) >= hypotf(g.x, g.y) ? x.y : g.y;
        bool a = x.a || g.a; a_down = a;
        if (sx || sy) {
            float m = min(1.0f, hypotf(sx, sy)), speed = 1500 * m;
            int l = GetSystemMetrics(SM_XVIRTUALSCREEN), top = GetSystemMetrics(SM_YVIRTUALSCREEN), w = GetSystemMetrics(SM_CXVIRTUALSCREEN), h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            fx = max(float(l), min(float(l + w - 1), fx + sx * speed * dt));
            fy = max(float(top), min(float(top + h - 1), fy - sy * speed * dt));
            INPUT i = {INPUT_MOUSE};
            i.mi.dx = LONG((fx - l + 0.5f) * 65536 / w); i.mi.dy = LONG((fy - top + 0.5f) * 65536 / h);
            i.mi.dwFlags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
            if (!SendInput(1, &i, sizeof i)) say("move REFUSED (error %lu)", GetLastError());
        }
        // A button already held as the prompt came up doesn't count.
        if (!a) armed = true;
        if (a && armed && !holding) { holding = true; say("A down"); }
        if (!a && holding) { holding = false; click(); }
    }
    front_stop();
    quiet_stop();
    say("driver done: %s", WaitForSingleObject(stop, 0) == WAIT_OBJECT_0 ? "asked to stop" : GetTickCount64() - t0 >= LIMIT ? "time is up" : "View was held");
    return 0;
}

// --------------------------------------------------------------- the service

static SERVICE_STATUS_HANDLE status_handle;
static HANDLE service_stop;
static void report(DWORD s) {
    SERVICE_STATUS st = {SERVICE_WIN32_OWN_PROCESS, s, s == SERVICE_RUNNING ? DWORD(SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN) : 0, 0, 0, 0, s == SERVICE_START_PENDING ? 5000u : 0u};
    SetServiceStatus(status_handle, &st);
}
static void WINAPI on_control(DWORD c) { if (c == SERVICE_CONTROL_STOP || c == SERVICE_CONTROL_SHUTDOWN) SetEvent(service_stop); }

// Microsoft's own switch for controller navigation, for the whole PC. With
// --nav-off it's off while the service runs, then put back as it was.
static const wchar_t* NAV = L"SOFTWARE\\Microsoft\\Input\\Settings\\ControllerProcessor\\ControllerToVKMapping";
static bool nav_off, nav_key_made, nav_had; static DWORD nav_was;

static void nav_change() {
    HKEY k; DWORD did = 0, n = sizeof nav_was, zero = 0;
    LONG e = RegCreateKeyExW(HKEY_LOCAL_MACHINE, NAV, 0, nullptr, 0, KEY_READ | KEY_WRITE, nullptr, &k, &did);
    if (e) { say("navigation switch: error %ld", e); nav_off = false; return; }
    nav_key_made = did == REG_CREATED_NEW_KEY;
    e = RegGetValueW(k, nullptr, L"Enabled", RRF_RT_REG_DWORD, nullptr, &nav_was, &n);
    nav_had = !e;
    // Something there that can't be read couldn't be put back, so it's left.
    if (e && e != ERROR_FILE_NOT_FOUND) { say("navigation switch: can't read it (%ld), left alone", e); nav_off = false; RegCloseKey(k); return; }
    e = RegSetValueExW(k, L"Enabled", 0, REG_DWORD, reinterpret_cast<BYTE*>(&zero), sizeof zero);
    say("navigation switch: turned off (%ld), before: %s", e, nav_had ? nav_was ? "on" : "off" : "not set");
    RegCloseKey(k);
}
static void nav_restore() {
    HKEY k; if (!nav_off || RegOpenKeyExW(HKEY_LOCAL_MACHINE, NAV, 0, KEY_WRITE, &k)) return;
    LONG e = nav_had ? RegSetValueExW(k, L"Enabled", 0, REG_DWORD, reinterpret_cast<BYTE*>(&nav_was), sizeof nav_was) : RegDeleteValueW(k, L"Enabled");
    RegCloseKey(k);
    if (nav_key_made) RegDeleteKeyW(HKEY_LOCAL_MACHINE, NAV);
    say("navigation switch: put back (%ld)", e);
}

static void WINAPI service_main(DWORD, wchar_t**) {
    status_handle = RegisterServiceCtrlHandlerW(SERVICE, on_control);
    service_stop = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    report(SERVICE_RUNNING);
    open_log(OPEN_ALWAYS);
    if (nav_off) nav_change();
    HANDLE mine = nullptr, token = nullptr;
    DWORD session = WTSGetActiveConsoleSessionId();
    PROCESS_INFORMATION p = {};
    // Ends the driver if this service goes, whatever the reason.
    HANDLE job = CreateJobObjectW(nullptr, nullptr);
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION lim = {}; lim.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    wchar_t cmd[MAX_PATH]; swprintf_s(cmd, L"\"%s\" --drive", EXE);
    STARTUPINFOW si = {sizeof si}; wchar_t desktop[] = L"winsta0\\default"; si.lpDesktop = desktop;
    const char* at = "job";
    bool ok = job && SetInformationJobObject(job, JobObjectExtendedLimitInformation, &lim, sizeof lim)
        && (at = "token", OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mine))
        && DuplicateTokenEx(mine, TOKEN_ALL_ACCESS, nullptr, SecurityImpersonation, TokenPrimary, &token)
        && (at = "session", SetTokenInformation(token, TokenSessionId, &session, sizeof session))
        && (at = "start", CreateProcessAsUserW(token, EXE, cmd, nullptr, nullptr, FALSE, CREATE_NO_WINDOW | CREATE_SUSPENDED, nullptr, DIR, &si, &p));
    if (!ok) say("service: could not start the driver (%s, error %lu)", at, GetLastError());
    else {
        if (!AssignProcessToJobObject(job, p.hProcess)) { say("service: job refused (%lu)", GetLastError()); TerminateProcess(p.hProcess, 1); }
        ResumeThread(p.hThread);
        say("service: driver started in session %lu", session);
        HANDLE w[2] = {p.hProcess, service_stop};
        WaitForMultipleObjects(2, w, FALSE, DWORD(LIMIT + 15000));
        DWORD code = 0; GetExitCodeProcess(p.hProcess, &code);
        say("service: driver ended, code 0x%08lx%s", code, WaitForSingleObject(service_stop, 0) == WAIT_OBJECT_0 ? ", service was told to stop" : "");
    }
    if (job) CloseHandle(job);
    nav_restore();
    report(SERVICE_STOPPED);
}

// ------------------------------------------------------------- set up, clean up

static int install() {
    wchar_t me[MAX_PATH]; GetModuleFileNameW(nullptr, me, MAX_PATH);
    printf("Setting up the UAC test. This window closes by itself at the end.\n\n");
    SC_HANDLE m = OpenSCManagerW(nullptr, nullptr, SC_MANAGER_CREATE_SERVICE | SC_MANAGER_CONNECT);
    if (!m) { printf("Needs administrator rights (error %lu)\n", GetLastError()); Sleep(5000); return 1; }
    if (!CreateDirectoryW(DIR, nullptr) && GetLastError() != ERROR_ALREADY_EXISTS) { printf("folder: error %lu\n", GetLastError()); Sleep(5000); return 1; }
    DeleteFileW(LOG);
    int result = 1;
    SC_HANDLE s = nullptr;
    if (!CopyFileW(me, EXE, FALSE)) printf("copy: error %lu\n", GetLastError());
    else {
        wchar_t cmd[MAX_PATH]; swprintf_s(cmd, L"\"%s\" --service%s", EXE, nav_off ? L" --nav-off" : L"");
        s = CreateServiceW(m, SERVICE, L"Controller UAC test (temporary)", SERVICE_START | SERVICE_QUERY_STATUS | SERVICE_STOP | DELETE, SERVICE_WIN32_OWN_PROCESS, SERVICE_DEMAND_START, SERVICE_ERROR_NORMAL, cmd, nullptr, nullptr, nullptr, nullptr, nullptr);
        if (!s) printf("service: error %lu\n", GetLastError());
        else {
            bool started = StartServiceW(s, 0, nullptr);
            if (!started) printf("start: error %lu\n", GetLastError());
            // Marked for deletion now, so it goes even if this window is closed.
            printf("Temporary service %s, and %s.\n", started ? "running" : "NOT running", DeleteService(s) ? "marked for deletion" : "NOT MARKED FOR DELETION");
            SERVICE_STATUS st = {};
            while (started && QueryServiceStatus(s, &st) && st.dwCurrentState != SERVICE_STOPPED) Sleep(250);
            result = started ? 0 : 1;
            CloseServiceHandle(s);
        }
    }
    CloseServiceHandle(m);
    Sleep(4000); // Lets the test script copy the log.
    bool gone = false;
    for (int i = 0; i < 20 && !gone; i++) { DeleteFileW(EXE); DeleteFileW(LOG); gone = RemoveDirectoryW(DIR) || GetLastError() == ERROR_FILE_NOT_FOUND; if (!gone) Sleep(250); }
    printf(gone ? "Removed the service and its folder.\n" : "COULD NOT REMOVE %ls (error %lu)\n", DIR, GetLastError());
    Sleep(gone ? 2000 : 15000);
    return result;
}

// --------------------------------------------------- the accessibility version

static int access_run() {
    access_mode = true;
    BYTE sid[SECURITY_MAX_SID_SIZE], user[256]; DWORD n = sizeof sid, got; HANDLE t = nullptr;
    bool system = CreateWellKnownSid(WinLocalSystemSid, nullptr, sid, &n) && OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &t)
        && GetTokenInformation(t, TokenUser, user, sizeof user, &got) && EqualSid(reinterpret_cast<TOKEN_USER*>(user)->User.Sid, sid);
    // Windows also starts one on the ordinary desktop. The real app goes there;
    // this one only waits for Windows to end it.
    if (!system) { WaitForSingleObject(GetCurrentProcess(), INFINITE); return 0; }
    return drive();
}

static int access_end_all() {
    int n = 0; HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0); PROCESSENTRY32W e = {sizeof e};
    for (BOOL ok = Process32FirstW(snap, &e); ok; ok = Process32NextW(snap, &e)) {
        if (_wcsicmp(e.szExeFile, L"uac-access.exe")) continue;
        if (HANDLE p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | SYNCHRONIZE, FALSE, e.th32ProcessID)) {
            wchar_t path[MAX_PATH]; DWORD c = MAX_PATH;
            if (QueryFullProcessImageNameW(p, 0, path, &c) && !_wcsicmp(path, ACCESS_EXE) && TerminateProcess(p, 0)) { WaitForSingleObject(p, 2000); n++; }
            CloseHandle(p);
        }
    }
    CloseHandle(snap); return n;
}

static int access_remove() {
    LONG e = RegDeleteKeyW(HKEY_LOCAL_MACHINE, ACCESS_KEY);
    printf("Accessibility entry: %s\n", e == 0 ? "removed" : e == ERROR_FILE_NOT_FOUND ? "wasn't there" : "COULD NOT REMOVE");
    printf("Copies ended: %d\n", access_end_all());
    bool gone = false;
    for (int i = 0; i < 20 && !gone; i++) {
        DeleteFileW(ACCESS_EXE); DeleteFileW(ACCESS_LOG);
        gone = RemoveDirectoryW(ACCESS_DIR) || GetLastError() == ERROR_FILE_NOT_FOUND;
        if (!gone) { Sleep(250); access_end_all(); }
    }
    printf("Folder: %s\n", gone ? "removed" : "COULD NOT REMOVE");
    bool ok = gone && (e == 0 || e == ERROR_FILE_NOT_FOUND);
    Sleep(ok ? 1500 : 10000); return ok ? 0 : 1;
}

static int access_install() {
    wchar_t from[MAX_PATH]; GetModuleFileNameW(nullptr, from, MAX_PATH);
    if (wchar_t* slash = wcsrchr(from, L'\\')) wcscpy_s(slash + 1, MAX_PATH - (slash + 1 - from), L"uac-access.exe");
    if (!CreateDirectoryW(ACCESS_DIR, nullptr) && GetLastError() != ERROR_ALREADY_EXISTS) { printf("folder: error %lu\n", GetLastError()); Sleep(8000); return 1; }
    access_end_all();
    HKEY k = nullptr;
    bool ok = CopyFileW(from, ACCESS_EXE, FALSE);
    if (!ok) printf("copy: error %lu\n", GetLastError());
    ok = ok && !RegCreateKeyExW(HKEY_LOCAL_MACHINE, ACCESS_KEY, 0, nullptr, 0, KEY_WRITE, nullptr, &k, nullptr);
    auto text = [&](const wchar_t* n, const wchar_t* v) { ok = ok && !RegSetValueExW(k, n, 0, REG_SZ, reinterpret_cast<const BYTE*>(v), DWORD((wcslen(v) + 1) * 2)); };
    text(L"ApplicationName", L"Controller access test");
    text(L"ATExe", L"uac-access.exe");
    text(L"Description", L"Use a game controller at permission prompts (test)");
    text(L"Profile", L"<HCIModel><Accommodation type=\"severe dexterity\" /><Accommodation type=\"mild dexterity\" /></HCIModel>");
    text(L"SimpleProfile", L"controller");
    text(L"StartExe", ACCESS_EXE);
    text(L"StartParams", L"--access");
    DWORD one = 1; // Windows ends it and starts a fresh one at each change of desktop.
    ok = ok && !RegSetValueExW(k, L"TerminateOnDesktopSwitch", 0, REG_DWORD, reinterpret_cast<BYTE*>(&one), sizeof one);
    if (k) RegCloseKey(k);
    if (!ok) { printf("Setup failed, so I'm removing it again.\n"); access_remove(); return 1; }
    printf("Installed.\n"); Sleep(1000); return 0;
}

int wmain(int argc, wchar_t** argv) {
    const wchar_t* a = argc > 1 ? argv[1] : L"";
    nav_off = argc > 2 && !wcscmp(argv[2], L"--nav-off");
    if (!wcscmp(a, L"--harmless")) return 0;
    if (!wcscmp(a, L"--install")) return install();
    if (!wcscmp(a, L"--access")) return access_run();
    if (!wcscmp(a, L"--access-install")) return access_install();
    if (!wcscmp(a, L"--access-remove")) return access_remove();
    if (!wcscmp(a, L"--drive")) return drive();
    if (!wcscmp(a, L"--service")) { wchar_t n[32]; wcscpy_s(n, SERVICE); SERVICE_TABLE_ENTRYW t[] = {{n, service_main}, {nullptr, nullptr}}; return StartServiceCtrlDispatcherW(t) ? 0 : 1; }
    printf("Run uac-test.ps1 instead.\n");
    return 2;
}
