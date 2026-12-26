// Elite 2 paddles over USB on Windows, with no driver and no admin rights.
//
// The controller keeps quiet about its paddles until it's sent a short message
// (0x4d, contents 07 00). Windows.Gaming.Input.Custom, a documented Windows
// interface, can send it, and hands us the paddle reports (0x0c) that follow.
// Windows turns them off again whenever another app comes to the front, so the
// message is sent again then. It only starts talking to a program that has been
// in front, so this has a small window to click, which shows each press.
//
// The method, and the undocumented setup interface below, were worked out by
// hifihedgehog's SDL fork for PadForge (SDL_xinput_paddle_wgi.cpp, zlib
// licence). This is a separate, much smaller program.
//
//   paddle-probe [seconds] [log file]
#include <windows.h>
#include <roapi.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <atomic>
#include <mutex>
#include <wrl.h>
#include <wrl/wrappers/corewrappers.h>
#include <windows.gaming.input.h>
#include <windows.gaming.input.custom.h>
namespace input = ABI::Windows::Gaming::Input;
namespace custom = ABI::Windows::Gaming::Input::Custom;
using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Wrappers::HStringReference;

/// How Windows ties our controller object to its own.
MIDL_INTERFACE("06e58977-7684-4dc5-bad1-cda52a4aa06d") ControllerInitialize : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE Initialize(IInspectable*, custom::IGameControllerProvider*) = 0;
};

static std::mutex lock;
static LARGE_INTEGER t0, hz;
static std::atomic<ULONGLONG> last_input, last_paddles, last_sent;
static ComPtr<custom::IGipGameControllerProvider> pad;
static bool ready;
static int presses[4], inputs, paddle_reports, sends, failed, pauses;

static HWND window;
static bool closing;
static char status[600] = "1. Click here.\n2. Move a stick, then press each paddle.";

static LRESULT CALLBACK on_window(HWND h, UINT m, WPARAM w, LPARAM l) {
    if (m == WM_PAINT) {
        PAINTSTRUCT p; HDC dc = BeginPaint(h, &p);
        RECT r; GetClientRect(h, &r); InflateRect(&r, -20, -20);
        static HFONT font = CreateFontA(30, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, "Segoe UI");
        SelectObject(dc, font); SetBkMode(dc, TRANSPARENT);
        char s[600]; { std::lock_guard<std::mutex> g(lock); strcpy_s(s, status); }
        DrawTextA(dc, s, -1, &r, DT_LEFT | DT_WORDBREAK);
        EndPaint(h, &p);
        return 0;
    }
    if (m == WM_CLOSE) { closing = true; return 0; }
    return DefWindowProcA(h, m, w, l);
}

static double now() { LARGE_INTEGER t; QueryPerformanceCounter(&t); return double(t.QuadPart - t0.QuadPart) / hz.QuadPart; }

static DWORD front(char* out) {
    DWORD pid = 0, n = MAX_PATH; char path[MAX_PATH] = "";
    GetWindowThreadProcessId(GetForegroundWindow(), &pid);
    if (HANDLE p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid)) { QueryFullProcessImageNameA(p, 0, path, &n); CloseHandle(p); }
    const char* s = strrchr(path, '\\');
    strcpy_s(out, MAX_PATH, s ? s + 1 : "unknown");
    return pid;
}

static void on_message(int kind, BYTE id, UINT32 size, const BYTE* b) {
    // Bits of byte 14, as SDL and PadForge read them.
    static const char* NAMES[4] = {"PADDLE upper right", "PADDLE lower right", "PADDLE upper left", "PADDLE lower left"};
    static BYTE held;
    std::lock_guard<std::mutex> g(lock);
    if (kind == custom::GipMessageClass_LowLatency && id == 0) {
        if (!inputs++) printf("%7.2f  first ordinary report, %u bytes\n", now(), size);
        last_input = GetTickCount64();
        ready = true;
    } else if (kind == custom::GipMessageClass_Command && id == 0x0c && size >= 16) {
        if (!paddle_reports++) printf("%7.2f  FIRST PADDLE REPORT, %u bytes, profile %d\n", now(), size, b[15]);
        last_paddles = GetTickCount64();
        BYTE m = b[14] & 15, fresh = m & ~held;
        held = m;
        char f[MAX_PATH];
        for (int i = 0; i < 4; i++) if (fresh & (1 << i)) { presses[i]++; front(f); printf("%7.2f  %-20s profile %d, in front: %s\n", now(), NAMES[i], b[15], f); }
    }
    fflush(stdout);
}

static void note(const char* what) { std::lock_guard<std::mutex> g(lock); char f[MAX_PATH]; front(f); printf("%7.2f  %s, in front: %s\n", now(), what, f); fflush(stdout); }

/// Our half of the controller object. Windows wraps it in its own, which the
/// two sinks answer to.
class Inner final : public ControllerInitialize {
    template<class I> struct Sink : I {
        Inner& in;
        explicit Sink(Inner& i) : in(i) {}
        STDMETHODIMP QueryInterface(REFIID id, void** v) noexcept override { return in.outer->QueryInterface(id, v); }
        STDMETHODIMP_(ULONG) AddRef() noexcept override { return in.outer->AddRef(); }
        STDMETHODIMP_(ULONG) Release() noexcept override { return in.outer->Release(); }
        STDMETHODIMP GetIids(ULONG* n, IID** ids) noexcept override { return in.outer->GetIids(n, ids); }
        STDMETHODIMP GetRuntimeClassName(HSTRING* s) noexcept override { return in.outer->GetRuntimeClassName(s); }
        STDMETHODIMP GetTrustLevel(TrustLevel* t) noexcept override { return in.outer->GetTrustLevel(t); }
    };
    struct InputSink final : Sink<custom::IGameControllerInputSink> {
        using Sink::Sink;
        STDMETHODIMP OnInputResumed(UINT64) noexcept override { note("Windows resumed our input"); return S_OK; }
        STDMETHODIMP OnInputSuspended(UINT64) noexcept override { pauses++; note("Windows paused our input"); return S_OK; }
    } input_sink{*this};
    struct GipSink final : Sink<custom::IGipGameControllerInputSink> {
        using Sink::Sink;
        STDMETHODIMP OnKeyReceived(UINT64, BYTE key, boolean down) noexcept override { if (down) { char s[40]; sprintf_s(s, "key 0x%02x", key); note(s); } return S_OK; }
        STDMETHODIMP OnMessageReceived(UINT64, custom::GipMessageClass c, BYTE id, BYTE, UINT32 n, BYTE* b) noexcept override { if (n && !b) return E_POINTER; on_message(c, id, n, b); return S_OK; }
    } gip_sink{*this};
    std::atomic<ULONG> refs{1};
    IInspectable* outer = nullptr; // Not counted: it owns us.
public:
    STDMETHODIMP QueryInterface(REFIID id, void** v) noexcept override {
        if (!v) return E_POINTER;
        *v = nullptr;
        if (id == __uuidof(IUnknown) || id == __uuidof(IInspectable) || id == __uuidof(ControllerInitialize)) { *v = static_cast<ControllerInitialize*>(this); AddRef(); return S_OK; }
        IInspectable* s = id == __uuidof(custom::IGameControllerInputSink) ? static_cast<IInspectable*>(&input_sink) : id == __uuidof(custom::IGipGameControllerInputSink) ? static_cast<IInspectable*>(&gip_sink) : nullptr;
        if (!s) return E_NOINTERFACE;
        if (!outer) return E_UNEXPECTED;
        s->AddRef(); *v = s; return S_OK;
    }
    STDMETHODIMP_(ULONG) AddRef() noexcept override { return ++refs; }
    STDMETHODIMP_(ULONG) Release() noexcept override { ULONG n = --refs; if (!n) delete this; return n; }
    STDMETHODIMP GetIids(ULONG* n, IID** ids) noexcept override {
        if (!n || !ids) return E_POINTER;
        const IID mine[] = {__uuidof(ControllerInitialize), __uuidof(custom::IGameControllerInputSink), __uuidof(custom::IGipGameControllerInputSink)};
        *n = 0; *ids = static_cast<IID*>(CoTaskMemAlloc(sizeof mine));
        if (!*ids) return E_OUTOFMEMORY;
        memcpy(*ids, mine, sizeof mine); *n = 3; return S_OK;
    }
    STDMETHODIMP GetRuntimeClassName(HSTRING* s) noexcept override { if (s) *s = nullptr; return E_NOTIMPL; }
    STDMETHODIMP GetTrustLevel(TrustLevel* t) noexcept override { if (!t) return E_POINTER; *t = BaseTrust; return S_OK; }
    STDMETHODIMP Initialize(IInspectable* o, custom::IGameControllerProvider*) noexcept override { if (!o) return E_POINTER; if (outer) return E_UNEXPECTED; outer = o; return S_OK; }
};

class Factory final : public Microsoft::WRL::RuntimeClass<Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::WinRt>, custom::ICustomGameControllerFactory, Microsoft::WRL::FtmBase> {
    InspectableClass(L"PaddleProbe.Factory", BaseTrust);
public:
    STDMETHODIMP CreateGameController(custom::IGameControllerProvider* p, IInspectable** v) noexcept override {
        if (!p || !v) return E_POINTER;
        *v = nullptr;
        USHORT vid = 0, pid = 0;
        p->get_HardwareVendorId(&vid); p->get_HardwareProductId(&pid);
        ComPtr<custom::IGipGameControllerProvider> gip;
        HRESULT hr = p->QueryInterface(IID_PPV_ARGS(&gip));
        { std::lock_guard<std::mutex> g(lock); printf("%7.2f  controller %04x:%04x, direct channel: 0x%08lx\n", now(), vid, pid, hr); fflush(stdout); if (SUCCEEDED(hr)) { pad = gip; ready = false; } }
        if (FAILED(hr)) return hr;
        *v = new Inner();
        return S_OK;
    }
    STDMETHODIMP OnGameControllerAdded(input::IGameController*) noexcept override { note("controller added"); return S_OK; }
    STDMETHODIMP OnGameControllerRemoved(input::IGameController*) noexcept override { note("controller removed"); std::lock_guard<std::mutex> g(lock); pad.Reset(); ready = false; return S_OK; }
};

static void turn_on(const char* why) {
    ComPtr<custom::IGipGameControllerProvider> p;
    { std::lock_guard<std::mutex> g(lock); p = pad; }
    if (!p) return;
    BYTE ask[2] = {0x07, 0x00}, answer[64] = {};
    last_sent = GetTickCount64();
    // Class StandardLatency, message 0x0d, is what goes out as 0x4d.
    HRESULT hr = p->SendReceiveMessage(custom::GipMessageClass_StandardLatency, 0x0d, sizeof ask, ask, sizeof answer, answer);
    std::lock_guard<std::mutex> g(lock);
    sends++;
    if (FAILED(hr)) failed++;
    if (sends <= 10 || FAILED(hr)) { printf("%7.2f  asked for the paddles (%s): 0x%08lx\n", now(), why, hr); fflush(stdout); }
}

int main(int argc, char** argv) {
    int seconds = argc > 1 ? atoi(argv[1]) : 120;
    if (argc > 2) { FILE* out; freopen_s(&out, argv[2], "w", stdout); }
    HANDLE token; TOKEN_ELEVATION up = {}; DWORD got = 0;
    if (OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) { GetTokenInformation(token, TokenElevation, &up, sizeof up, &got); CloseHandle(token); }
    printf("running as administrator: %s\n", up.TokenIsElevated ? "yes" : "no");
    QueryPerformanceFrequency(&hz); QueryPerformanceCounter(&t0);
    HRESULT hr = RoInitialize(RO_INIT_MULTITHREADED);
    ComPtr<custom::IGameControllerFactoryManagerStatics> manager;
    if (SUCCEEDED(hr)) hr = RoGetActivationFactory(HStringReference(RuntimeClass_Windows_Gaming_Input_Custom_GameControllerFactoryManager).Get(), IID_PPV_ARGS(&manager));
    auto factory = Microsoft::WRL::Make<Factory>();
    if (SUCCEEDED(hr)) hr = manager->RegisterCustomFactoryForHardwareId(factory.Get(), 0x045e, 0x0b00);
    printf("ready: 0x%08lx. Running for %d s.\n", hr, seconds); fflush(stdout);
    if (FAILED(hr)) return 1;
    char f[MAX_PATH]; DWORD was = front(f); ULONGLONG changed = 0, start = GetTickCount64();
    WNDCLASSA c = {}; c.lpfnWndProc = on_window; c.hInstance = GetModuleHandleA(nullptr); c.lpszClassName = "PaddleProbe";
    c.hCursor = LoadCursorA(nullptr, (LPCSTR)IDC_ARROW); c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    RegisterClassA(&c);
    window = CreateWindowExA(0, "PaddleProbe", up.TokenIsElevated ? "Paddle test (administrator)" : "Paddle test", WS_OVERLAPPEDWINDOW, 200, 200, 640, 400, nullptr, nullptr, c.hInstance, nullptr);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    int drawn = -1;
    bool first = true;
    while (!closing && GetTickCount64() - start < seconds * 1000ull) {
        MsgWaitForMultipleObjects(0, nullptr, FALSE, 20, QS_ALLINPUT);
        MSG m; while (PeekMessageA(&m, nullptr, 0, 0, PM_REMOVE)) { TranslateMessage(&m); DispatchMessageA(&m); }
        {
            std::lock_guard<std::mutex> g(lock);
            int total = presses[0] + presses[1] + presses[2] + presses[3] + (inputs ? 1000 : 0) + (paddle_reports ? 2000 : 0);
            if (total != drawn && total) {
                drawn = total;
                sprintf_s(status, "Controller heard: %s\nPaddles switched on: %s\n\nUpper left %d      Upper right %d\nLower left %d      Lower right %d\n\nNow click another app and press them again.",
                    inputs ? "yes" : "not yet", paddle_reports ? "YES" : "not yet", presses[2], presses[0], presses[3], presses[1]);
                InvalidateRect(window, nullptr, TRUE);
            }
        }
        ULONGLONG t = GetTickCount64();
        DWORD pid = front(f);
        if (pid != was) { was = pid; changed = t; std::lock_guard<std::mutex> g(lock); printf("%7.2f  now in front: %s\n", now(), f); fflush(stdout); }
        bool go; { std::lock_guard<std::mutex> g(lock); go = ready || (pad && (!first || t - start > 2000)); }
        if (!go || t - last_sent < 250) continue;
        if (first) { first = false; turn_on(ready ? "first time" : "first time, nothing pressed yet"); }
        else if (changed && t - changed > 100) { changed = 0; turn_on("another app came to the front"); }
        else if (last_input > last_paddles + 50 && t - last_input < 200) turn_on("paddle reports stopped");
    }
    std::lock_guard<std::mutex> g(lock);
    printf("\n===== SUMMARY =====\nordinary reports %d, paddle reports %d, asked %d times (%d failed), paused %d times\n", inputs, paddle_reports, sends, failed, pauses);
    printf("presses: upper right %d, lower right %d, upper left %d, lower left %d\n", presses[0], presses[1], presses[2], presses[3]);
    fflush(stdout);
    ExitProcess(0); // Windows has no way to take the factory back.
}
