// Only the disposable Windows runner. Query actual per-monitor scaling.
#define UNICODE
#include <windows.h>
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

int main(void) {
    if (!SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)) return 4;
    if (!EnumDisplayMonitors(NULL, NULL, show, 0)) return 6;
    return GetSystemMetrics(SM_CMONITORS) == 2 ? 0 : 7;
}
