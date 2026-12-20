// Only the disposable Windows runner. Stage a signed root display device.
#define UNICODE
#include <windows.h>
#include <setupapi.h>
#include <newdev.h>
#include <shellscalingapi.h>
#include <stdio.h>

static BOOL CALLBACK show(HMONITOR monitor, HDC dc, LPRECT rect, LPARAM data) {
    (void)dc;
    (void)data;
    UINT x, y;
    if (FAILED(GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &x, &y))) return FALSE;
    printf("Display (%ld,%ld) %ldx%ld DPI=%u\n", rect->left, rect->top,
           rect->right - rect->left, rect->bottom - rect->top, x);
    return TRUE;
}

static int install(void) {
    const WCHAR id[] = L"Root\\MttVDD\0";
    const WCHAR inf[] = L"C:\\VirtualDisplayDriver\\MttVDD.inf";
    GUID guid;
    WCHAR name[64];
    if (!SetupDiGetINFClassW(inf, &guid, name, 64, NULL)) return 1;
    HDEVINFO list = SetupDiCreateDeviceInfoList(&guid, NULL);
    if (list == INVALID_HANDLE_VALUE) return 2;
    SP_DEVINFO_DATA device = {0};
    device.cbSize = sizeof device;
    BOOL reboot = FALSE;
    BOOL ok = SetupDiCreateDeviceInfoW(list, name, &guid, NULL, NULL, DICD_GENERATE_ID, &device)
        && SetupDiSetDeviceRegistryPropertyW(list, &device, SPDRP_HARDWAREID, (const BYTE *)id, sizeof id)
        && SetupDiCallClassInstaller(DIF_REGISTERDEVICE, list, &device)
        && UpdateDriverForPlugAndPlayDevicesW(NULL, id, inf, INSTALLFLAG_NONINTERACTIVE, &reboot);
    if (!ok) fprintf(stderr, "Display setup failed %lu\n", GetLastError());
    SetupDiDestroyDeviceInfoList(list);
    return ok && !reboot ? 0 : 3;
}

int main(int argc, char **argv) {
    if (!SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)) return 4;
    if (argc == 2 && !strcmp(argv[1], "--install")) {
        WCHAR runner[32] = {0};
        DWORD n = GetEnvironmentVariableW(L"RUNNER_ENVIRONMENT", runner, ARRAYSIZE(runner));
        if (!n || n >= ARRAYSIZE(runner) || wcscmp(runner, L"github-hosted")
                || GetSystemMetrics(SM_CMONITORS) != 1) return 5;
        return install();
    }
    if (!EnumDisplayMonitors(NULL, NULL, show, 0)) return 6;
    return GetSystemMetrics(SM_CMONITORS) == 2 ? 0 : 7;
}
