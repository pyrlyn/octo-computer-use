// Only for the nested KWin 5 + Zink + Xvfb guest seat. Software swaps
// damage the output without the Present completion KWin waits for. Ask
// Xvfb for its media stream counter once per batch of output updates.
// This connection never requests pixels or sends input.
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <xcb/damage.h>
#include <xcb/present.h>

static void notify_updates(xcb_connection_t *c, xcb_window_t output) {
    const xcb_query_extension_reply_t *damage = xcb_get_extension_data(c, &xcb_damage_id);
    if (!damage || !damage->present) return;
    xcb_damage_query_version_reply_t *dv =
        xcb_damage_query_version_reply(c, xcb_damage_query_version(c, 1, 1), NULL);
    xcb_present_query_version_reply_t *pv =
        xcb_present_query_version_reply(c, xcb_present_query_version(c, 1, 0), NULL);
    bool supported = dv && pv && dv->major_version >= 1 && pv->major_version >= 1;
    free(dv);
    free(pv);
    if (!supported) return;

    xcb_damage_damage_t token = xcb_generate_id(c);
    xcb_damage_create(c, token, output, XCB_DAMAGE_REPORT_LEVEL_NON_EMPTY);
    uint32_t serial = 0;
    while (xcb_flush(c) > 0) {
        xcb_generic_event_t *event = xcb_wait_for_event(c);
        if (!event) break;
        uint8_t type = event->response_type;
        free(event);
        if (!type) break;
        if (type == damage->first_event + XCB_DAMAGE_NOTIFY) {
            xcb_damage_subtract(c, token, XCB_NONE, XCB_NONE);
            xcb_present_notify_msc(c, output, ++serial, 0, 0, 0);
        }
    }
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char *end;
    unsigned long id = strtoul(argv[1], &end, 16);
    if (*end || !id || id > UINT32_MAX) return 2;

    xcb_connection_t *c = xcb_connect(NULL, NULL);
    if (!xcb_connection_has_error(c)) notify_updates(c, (xcb_window_t)id);
    xcb_disconnect(c);
    fputs("KDE guest display timing connection ended\n", stderr);
    return 1;
}
