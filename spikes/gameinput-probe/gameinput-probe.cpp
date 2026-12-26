// Phase 0.1, Windows: do the Elite 2's paddles and the Xbox button reach us
// through GameInput, over USB, with another app in front and no admin rights?
//
// Needs GameInput.h (v4) and GameInput.cpp from github.com/microsoftconnect/GameInput
// beside it; they aren't kept in this repository.
//
//   gameinput-probe [seconds]    default 120
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <map>
#include <math.h>
#include <string.h>
#include <mutex>
#include "GameInput.h"
using namespace GameInput::v4;

struct Name { uint32_t bit; const char* name; };
static const Name NAMES[] = {
    {GameInputGamepadPaddleLeft1, "PADDLE left 1"}, {GameInputGamepadPaddleLeft2, "PADDLE left 2"},
    {GameInputGamepadPaddleRight1, "PADDLE right 1"}, {GameInputGamepadPaddleRight2, "PADDLE right 2"},
    {GameInputGamepadA, "A"}, {GameInputGamepadB, "B"}, {GameInputGamepadX, "X"}, {GameInputGamepadY, "Y"},
    {GameInputGamepadC, "C"}, {GameInputGamepadZ, "Z"}, {GameInputGamepadMenu, "Menu"}, {GameInputGamepadView, "View"},
    {GameInputGamepadDPadUp, "d-pad up"}, {GameInputGamepadDPadDown, "d-pad down"},
    {GameInputGamepadDPadLeft, "d-pad left"}, {GameInputGamepadDPadRight, "d-pad right"},
    {GameInputGamepadLeftShoulder, "left bumper"}, {GameInputGamepadRightShoulder, "right bumper"},
    {GameInputGamepadLeftThumbstick, "left stick click"}, {GameInputGamepadRightThumbstick, "right stick click"},
};

static std::mutex lock;
static std::map<IGameInputDevice*, uint32_t> held, system_held;
static std::map<const char*, int> counts;
static float reach[4], pull[2], now_pull[2];
static std::map<IGameInputDevice*, uint64_t> buttons_held;
/// What each byte of the raw reports has been, to tell buttons from sticks.
struct Raw { size_t size = 0; uint8_t last[256] = {}; uint8_t seen[256][32] = {}; int kinds[256] = {}; };
static std::map<std::pair<IGameInputDevice*, uint32_t>, Raw> raws;
static LARGE_INTEGER t0, hz;

static double now() { LARGE_INTEGER t; QueryPerformanceCounter(&t); return double(t.QuadPart - t0.QuadPart) / hz.QuadPart; }

static const char* front() {
    static char out[MAX_PATH];
    DWORD pid = 0, n = MAX_PATH; char path[MAX_PATH] = "";
    GetWindowThreadProcessId(GetForegroundWindow(), &pid);
    if (HANDLE p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid)) { QueryFullProcessImageNameA(p, 0, path, &n); CloseHandle(p); }
    const char* s = strrchr(path, '\\');
    strcpy_s(out, s ? s + 1 : "unknown");
    return out;
}

static void say(const char* what) { counts[what]++; printf("%7.2f  %-18s in front: %s\n", now(), what, front()); fflush(stdout); }

static void raw_report(IGameInputDevice* d, IGameInputReading* r) {
    IGameInputRawDeviceReport* rep = nullptr;
    if (!r->GetRawReport(&rep) || !rep) return;
    GameInputRawDeviceReportInfo info = {};
    rep->GetReportInfo(&info);
    uint8_t b[256];
    size_t n = rep->GetRawData(sizeof b, b);
    rep->Release();
    Raw& w = raws[{d, info.id}];
    bool first = w.size != n;
    if (first) {
        printf("%7.2f  raw report 0x%02x, %zu bytes:", now(), info.id, n);
        for (size_t i = 0; i < n; i++) printf(" %02x", b[i]);
        printf("\n");
        w = Raw();
        w.size = n;
    }
    for (size_t i = 0; i < n; i++) {
        uint8_t was = w.last[i];
        w.last[i] = b[i];
        if (!(w.seen[i][b[i] >> 3] & (1 << (b[i] & 7)))) { w.seen[i][b[i] >> 3] |= 1 << (b[i] & 7); w.kinds[i]++; }
        // Bytes with many values are sticks, triggers and counters.
        if (!first && b[i] != was && w.kinds[i] <= 12) printf("%7.2f    raw 0x%02x byte %zu: %02x -> %02x\n", now(), info.id, i, was, b[i]);
    }
    fflush(stdout);
}

static void CALLBACK on_reading(GameInputCallbackToken, void*, IGameInputReading* r) {
    std::lock_guard<std::mutex> g(lock);
    IGameInputDevice* d = nullptr;
    r->GetDevice(&d);
    if (!d) return;
    raw_report(d, r);
    bool list[64] = {};
    uint32_t n = r->GetControllerButtonState(64, list);
    if (n) {
        uint64_t bits = 0;
        for (uint32_t i = 0; i < n && i < 64; i++) if (list[i]) bits |= 1ull << i;
        uint64_t fresh = bits & ~buttons_held[d];
        buttons_held[d] = bits;
        GameInputLabel l[64] = {};
        if (fresh) d->GetControllerButtonLabels(64, l);
        for (int i = 0; i < 64; i++) if (fresh >> i & 1) printf("%7.2f    button %d, label %d\n", now(), i, int(l[i]));
    }
    GameInputGamepadState s;
    if (r->GetGamepadState(&s)) {
        uint32_t b = s.buttons, fresh = b & ~held[d];
        held[d] = b;
        for (auto& n : NAMES) if (fresh & n.bit) say(n.name);
        float a[4] = {s.leftThumbstickX, s.leftThumbstickY, s.rightThumbstickX, s.rightThumbstickY};
        for (int i = 0; i < 4; i++) if (fabsf(a[i]) > reach[i]) reach[i] = fabsf(a[i]);
        float t[2] = {s.leftTrigger, s.rightTrigger};
        for (int i = 0; i < 2; i++) {
            if (t[i] > pull[i]) pull[i] = t[i];
            if (t[i] > now_pull[i]) now_pull[i] = t[i];
            if (t[i] < 0.02f && now_pull[i] > 0.05f) { printf("%7.2f  %s trigger pull reached %.0f%%\n", now(), i ? "right" : "left", now_pull[i] * 100); now_pull[i] = 0; fflush(stdout); }
        }
    }
    GameInputSystemButtons sys;
    if (r->GetSystemButtonState(&sys)) {
        uint32_t fresh = uint32_t(sys) & ~system_held[d];
        system_held[d] = uint32_t(sys);
        if (fresh & GameInputSystemButtonGuide) say("XBOX BUTTON");
        if (fresh & GameInputSystemButtonShare) say("Share");
    }
    d->Release();
}

/// The Elite 2 keeps quiet about its paddles until it's sent this. Linux's xpad
/// driver sends the same message (command 0x4d, contents 07 00) to every one.
/// They then come in reports of their own, 0x0c.
static void wake_paddles(IGameInputDevice* d) {
    IGameInputRawDeviceReport* rep = nullptr;
    HRESULT hr = d->CreateRawDeviceReport(0x4d, GameInputRawOutputReport, &rep);
    printf("         make the paddle message: 0x%08lx\n", hr);
    if (FAILED(hr) || !rep) return;
    const uint8_t body[2] = {0x07, 0x00};
    bool set = rep->SetRawData(sizeof body, body);
    hr = d->SendRawDeviceOutput(rep);
    printf("         filled in: %s, sent: 0x%08lx\n", set ? "yes" : "no", hr);
    rep->Release();
}

static void list_reports(IGameInputDevice* d) {
    GameInputRawDeviceReportInfo l[64];
    uint32_t n = d->GetInputReportInfo(64, l);
    printf("         reports it sends:");
    for (uint32_t i = 0; i < n && i < 64; i++) printf(" 0x%02x(%u)", l[i].id, l[i].size);
    n = d->GetOutputReportInfo(64, l);
    printf("\n         reports it takes:");
    for (uint32_t i = 0; i < n && i < 64; i++) printf(" 0x%02x(%u)", l[i].id, l[i].size);
    printf("\n");
}

static void CALLBACK on_device(GameInputCallbackToken, void*, GameInputDeviceEvent e, IGameInputDevice* d) {
    if (e != GameInputDeviceEventConnected && e != GameInputDeviceEventDisconnected) return;
    std::lock_guard<std::mutex> g(lock);
    char name[256] = "";
    d->GetDisplayName(sizeof name, name);
    GameInputVersion v = {};
    d->GetFirmwareVersion(&v);
    printf("%7.2f  %s: %s (%04x:%04x), firmware %u.%u.%u.%u, buttons %u, inputs 0x%x, system buttons 0x%x\n", now(),
        e == GameInputDeviceEventConnected ? "connected" : "disconnected", name, d->GetVendorId(), d->GetProductId(),
        v.major, v.minor, v.build, v.revision, d->GetControllerButtonCount(), unsigned(d->GetSupportedInput()), unsigned(d->GetSupportedSystemButtons()));
    if (e == GameInputDeviceEventConnected) {
        GameInputLabel l[64];
        uint32_t n = d->GetControllerButtonLabels(64, l);
        printf("         button labels:");
        for (uint32_t i = 0; i < n && i < 64; i++) printf(" %d", int(l[i]));
        printf("  (21 to 24 are Xbox paddles 1 to 4)\n");
        list_reports(d);
        if (d->GetVendorId() == 0x045e && d->GetProductId() == 0x0b00) wake_paddles(d);
    }
    if (e == GameInputDeviceEventDisconnected)
        printf("         so far: left stick %.2f/%.2f, right stick %.2f/%.2f, triggers %.2f/%.2f\n", reach[0], reach[1], reach[2], reach[3], pull[0], pull[1]);
    fflush(stdout);
}

int main(int argc, char** argv) {
    int seconds = argc > 1 ? atoi(argv[1]) : 120;
    QueryPerformanceFrequency(&hz); QueryPerformanceCounter(&t0);
    IGameInput* gi = nullptr;
    HRESULT hr = GameInputCreate(&gi);
    if (FAILED(hr)) { printf("GameInput 4 could not start: 0x%08lx\n", hr); return 1; }
    gi->EnableBackgroundInput(true);
    GameInputCallbackToken a, b;
    hr = gi->RegisterDeviceCallback(nullptr, GameInputKindGamepad | GameInputKindController | GameInputKindSystemButton, nullptr, on_device, &a);
    printf("watching for controllers: 0x%08lx\n", hr);
    hr = gi->RegisterReadingCallback(nullptr, GameInputKindGamepad | GameInputKindControllerButton | GameInputKindSystemButton | GameInputKindRawDeviceReport, nullptr, on_reading, &b);
    printf("watching for buttons: 0x%08lx\nRunning for %d s. Keep another app in front and press everything.\n\n", hr, seconds);
    fflush(stdout);
    Sleep(seconds * 1000);
    gi->UnregisterCallback(b); gi->UnregisterCallback(a);
    std::lock_guard<std::mutex> g(lock);
    printf("\n===== SUMMARY =====\n");
    for (auto& c : counts) printf("  %-18s %d\n", c.first, c.second);
    printf("  furthest: left stick %.2f/%.2f, right stick %.2f/%.2f, triggers %.2f/%.2f\n", reach[0], reach[1], reach[2], reach[3], pull[0], pull[1]);
}
