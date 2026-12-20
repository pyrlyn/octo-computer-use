// Synthetic Windows guest only. Native checkbox with delayed state readback.
#define UNICODE
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#include <windows.h>
#include <stdio.h>
#include <string.h>

static int interactive(void) {
    DWORD session;
    if (!ProcessIdToSessionId(GetCurrentProcessId(), &session) ||
        !session || session != WTSGetActiveConsoleSessionId()) return 0;
    HDESK desktop = OpenInputDesktop(0, FALSE, DESKTOP_READOBJECTS);
    if (!desktop) return 0;
    WCHAR name[64] = {0};
    DWORD size;
    int result = GetUserObjectInformationW(desktop, UOI_NAME, name, sizeof name, &size)
                 && lstrcmpiW(name, L"Default") == 0;
    CloseDesktop(desktop);
    return result;
}

static UINT delay_ms = 120;
static unsigned attempts;
static unsigned dpi_changes;
static int disabled;
static int resize_on_toggle;

static DWORD WINAPI commands(void *arg) {
    HWND window = (HWND)arg;
    int command;
    while ((command = getchar()) != EOF) {
        if (command == 'P' || command == 'L') PostMessageW(window, WM_APP + 3, command, 0);
        if (command == '+') PostMessageW(window, WM_APP + 4, 0, 0);
        if (command == '?') PostMessageW(window, WM_APP, 0, 0);
        if (command == '!') PostMessageW(window, WM_APP + 1, 0, 0);
        if (command == '1') PostMessageW(window, WM_APP + 2, 96, 0);
        if (command == '2') PostMessageW(window, WM_APP + 2, 144, 0);
    }
    PostMessageW(window, WM_CLOSE, 0, 0);
    return 0;
}

// Render two explicit DPI profiles on the same VM without changing the desktop.
static void resize_fixture(HWND window, UINT dpi) {
    RECT rect = {0, 0, MulDiv(350, dpi, 96), MulDiv(180, dpi, 96)};
    UINT flags = SWP_NOZORDER | SWP_NOMOVE | SWP_NOACTIVATE;
    if (!AdjustWindowRectExForDpi(&rect, WS_OVERLAPPEDWINDOW, FALSE, 0, dpi) ||
        !SetWindowPos(window, NULL, 0, 0, rect.right - rect.left, rect.bottom - rect.top, flags) ||
        !SetWindowPos(GetDlgItem(window, 101), NULL, 0, 0, MulDiv(200, dpi, 96),
                      MulDiv(40, dpi, 96), flags) ||
        !GetWindowRect(window, &rect)) {
        puts("resize failed");
    } else {
        printf("%ld %ld\n", rect.right - rect.left, rect.bottom - rect.top);
    }
    fflush(stdout);
}

// Move only this child. Report the actual output and the window's own DPI.
static void place(HWND window, BOOL left) {
    POINT point = {left ? -1 : 0, 120};
    HMONITOR monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONULL);
    MONITORINFO info = {0};
    info.cbSize = sizeof info;
    RECT r;
    UINT flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE;
    if (!monitor || !GetMonitorInfoW(monitor, &info) ||
        !SetWindowPos(window, NULL, info.rcMonitor.left + 96, info.rcMonitor.top + 96,
                      0, 0, flags) || !GetWindowRect(window, &r) ||
        MonitorFromWindow(window, MONITOR_DEFAULTTONULL) != monitor ||
        r.left < info.rcMonitor.left || r.top < info.rcMonitor.top ||
        r.right > info.rcMonitor.right || r.bottom > info.rcMonitor.bottom) {
        puts("placement failed");
    } else {
        RECT area = info.rcMonitor;
        printf("%ld %ld %ld %ld %u %u\n", area.left, area.top, area.right, area.bottom,
               GetDpiForWindow(window), dpi_changes);
    }
    fflush(stdout);
}

static LRESULT CALLBACK events(HWND window, UINT msg, WPARAM w, LPARAM l) {
    switch (msg) {
    case WM_CREATE:
        if (!CreateWindowW(L"BUTTON", L"Notifications",
                      WS_VISIBLE | WS_CHILD | BS_CHECKBOX, 20, 20, 200, 40,
                      window, (HMENU)101, GetModuleHandleW(NULL), NULL)) return -1;
        if (disabled) EnableWindow(GetDlgItem(window, 101), FALSE);
        break;
    case WM_APP:
        printf("%u %d\n", attempts, IsDlgButtonChecked(window, 101) == BST_CHECKED);
        fflush(stdout);
        break;
    case WM_APP + 1:
        puts("blocked");
        fflush(stdout);
        Sleep(8000);
        puts("resumed");
        fflush(stdout);
        break;
    case WM_APP + 2:
        resize_fixture(window, (UINT)w);
        break;
    case WM_APP + 3:
        place(window, w == 'L');
        break;
    case WM_APP + 4: {
        RECT before, after;
        if (!GetWindowRect(window, &before) ||
            !SetWindowPos(window, NULL, 0, 0, before.right - before.left + 1,
                          before.bottom - before.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE) ||
            !GetWindowRect(window, &after) || after.right != before.right + 1) {
            puts("resize failed");
        } else {
            puts("one pixel");
        }
        fflush(stdout);
        break;
    }
    case WM_DPICHANGED: {
        ++dpi_changes;
        const RECT *r = (const RECT *)l;
        SetWindowPos(window, NULL, r->left, r->top, r->right - r->left, r->bottom - r->top,
                     SWP_NOACTIVATE | SWP_NOZORDER);
        break;
    }
    case WM_COMMAND:
        if (LOWORD(w) == 101 && HIWORD(w) == BN_CLICKED) {
            ++attempts;
            puts("attempt");
            fflush(stdout);
            SetTimer(window, 1, delay_ms, NULL);
        }
        break;
    case WM_TIMER:
        KillTimer(window, 1);
        if (resize_on_toggle) resize_fixture(window, 144);
        CheckDlgButton(window, 101, IsDlgButtonChecked(window, 101) == BST_CHECKED
                        ? BST_UNCHECKED : BST_CHECKED);
        puts(IsDlgButtonChecked(window, 101) == BST_CHECKED ? "on" : "off");
        fflush(stdout);
        break;
    case WM_DESTROY:
        PostQuitMessage(0);
        break;
    default:
        return DefWindowProcW(window, msg, w, l);
    }
    return 0;
}
int main(int argc, char **argv) {
    if (!interactive()) {
        fputs("No unlocked console desktop\n", stderr);
        return 3;
    }
    if (!SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)) return 4;
    if (argc == 2 && !strcmp(argv[1], "--desktop")) {
        printf("Default input desktop, monitors=%d, system DPI=%u\n",
               GetSystemMetrics(SM_CMONITORS), GetDpiForSystem());
        return 0;
    }
    if (argc != 2) return 5;
    if (!strcmp(argv[1], "late")) delay_ms = 2800;
    else if (!strcmp(argv[1], "disabled")) disabled = 1;
    else if (!strcmp(argv[1], "resize")) resize_on_toggle = 1;
    else if (strcmp(argv[1], "normal")) return 5;
    WNDCLASSW wc = {0};
    wc.lpfnWndProc = events;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"OctoGuest";
    if (!RegisterClassW(&wc)) return 1;
    HWND window = CreateWindowW(wc.lpszClassName, L"Octo Guest Settings",
                                WS_OVERLAPPEDWINDOW | WS_VISIBLE, CW_USEDEFAULT,
                                CW_USEDEFAULT, 350, 180, NULL, NULL, wc.hInstance, NULL);
    if (!window) return 2;
    HANDLE reader = CreateThread(NULL, 0, commands, window, 0, NULL);
    if (!reader) return 6;
    CloseHandle(reader);
    printf("%lu %p\n", GetCurrentProcessId(), (void *)window);
    fflush(stdout);
    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    return 0;
}
