// Can a normal program ask the Elite 2 for its paddles over USB on Windows?
//
// Opens Windows' own channel to Xbox controllers (\\.\XboxGIP), without admin
// rights, prints what arrives, and with --wake sends the one message Linux's
// xpad driver sends every Elite 2. Paddles would then arrive as report 0x0c.
//
//   gip-probe [seconds] [--wake]
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <map>
#include <set>

#pragma pack(push, 1)
struct Header { uint64_t device; uint8_t command, flags, sequence, unknown1; uint32_t length, unknown2; };
#pragma pack(pop)

int main(int argc, char** argv) {
    int seconds = argc > 1 ? atoi(argv[1]) : 60;
    bool wake = argc > 2 && !strcmp(argv[2], "--wake");
    HANDLE h = CreateFileW(L"\\\\.\\XboxGIP", GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, nullptr);
    printf("open: %s (error %lu)\n", h == INVALID_HANDLE_VALUE ? "no" : "yes", h == INVALID_HANDLE_VALUE ? GetLastError() : 0);
    if (h == INVALID_HANDLE_VALUE) return 1;
    DWORD n = 0;
    BOOL ok = DeviceIoControl(h, 0x40001CD0, nullptr, 0, nullptr, 0, &n, nullptr); // list the controllers
    printf("list controllers: %s (error %lu)\n", ok ? "yes" : "no", ok ? 0 : GetLastError());
    HANDLE ev = CreateEventW(nullptr, TRUE, FALSE, nullptr), wev = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    std::map<uint8_t, int> counts;
    std::map<uint8_t, uint8_t[64]> last;
    std::set<uint64_t> asked;
    ULONGLONG t0 = GetTickCount64();
    static uint8_t b[4096];
    while (GetTickCount64() - t0 < seconds * 1000ull) {
        OVERLAPPED o = {}; o.hEvent = ev; ResetEvent(ev);
        DWORD got = 0;
        if (!ReadFile(h, b, sizeof b, &got, &o)) {
            if (GetLastError() != ERROR_IO_PENDING) { printf("read error %lu\n", GetLastError()); break; }
            if (WaitForSingleObject(ev, 500) == WAIT_TIMEOUT) CancelIoEx(h, &o);
            if (!GetOverlappedResult(h, &o, &got, TRUE)) continue;
        }
        if (got < sizeof(Header)) continue;
        Header head; memcpy(&head, b, sizeof head);
        const uint8_t* p = b + sizeof head; size_t len = got - sizeof head;
        double t = (GetTickCount64() - t0) / 1000.0;
        bool fresh = !counts[head.command]++;
        size_t k = len < 64 ? len : 64;
        // Input (0x20) carries the sticks, so only its first one is printed.
        if (fresh || (head.command != 0x20 && memcmp(last[head.command], p, k))) {
            printf("%7.2f  command 0x%02x flags 0x%02x, %zu bytes:", t, head.command, head.flags, len);
            for (size_t i = 0; i < k && i < 32; i++) printf(" %02x", p[i]);
            printf("\n"); fflush(stdout);
        }
        memcpy(last[head.command], p, k);
        if (wake && asked.insert(head.device).second) {
            uint8_t m[sizeof(Header) + 2] = {};
            Header w = {head.device, 0x4d, 0, 1, 0, 2, 0};
            memcpy(m, &w, sizeof w); m[sizeof w] = 0x07;
            OVERLAPPED wo = {}; wo.hEvent = wev; DWORD put = 0;
            BOOL sent = WriteFile(h, m, sizeof m, &put, &wo);
            if (!sent && GetLastError() == ERROR_IO_PENDING) sent = GetOverlappedResult(h, &wo, &put, TRUE);
            printf("%7.2f  sent the paddle message: %s (error %lu)\n", t, sent ? "yes" : "no", sent ? 0 : GetLastError()); fflush(stdout);
        }
    }
    printf("\n===== SUMMARY =====\n");
    for (auto& c : counts) printf("  command 0x%02x: %d\n", c.first, c.second);
}
