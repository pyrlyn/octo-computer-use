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

static LRESULT CALLBACK events(HWND window, UINT msg, WPARAM w, LPARAM l) {
    switch (msg) {
    case WM_CREATE:
        CreateWindowW(L"BUTTON", L"Notifications",
                      WS_VISIBLE | WS_CHILD | BS_CHECKBOX, 20, 20, 200, 40,
                      window, (HMENU)101, GetModuleHandleW(NULL), NULL);
        break;
    case WM_COMMAND:
        if (LOWORD(w) == 101 && HIWORD(w) == BN_CLICKED) {
            puts("attempt");
            fflush(stdout);
            SetTimer(window, 1, 120, NULL);
        }
        break;
    case WM_TIMER:
        KillTimer(window, 1);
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
    WNDCLASSW wc = {0};
    wc.lpfnWndProc = events;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"OctoGuest";
    if (!RegisterClassW(&wc)) return 1;
    HWND window = CreateWindowW(wc.lpszClassName, L"Octo Guest Settings",
                                WS_OVERLAPPEDWINDOW | WS_VISIBLE, CW_USEDEFAULT,
                                CW_USEDEFAULT, 350, 180, NULL, NULL, wc.hInstance, NULL);
    if (!window) return 2;
    printf("%lu %p\n", GetCurrentProcessId(), (void *)window);
    fflush(stdout);
    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    return 0;
}
