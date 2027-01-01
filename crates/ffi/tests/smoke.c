#include "octo.h"
#include <stdio.h>
#include <string.h>

int main(void) {
    if (octo_abi_version() != OCTO_ABI_VERSION) return 1;
    const char *value = octo_capabilities_json();
    if (!value || strcmp(value, "{\"abi_version\":1,\"adapters\":[],\"live_input\":false}") != 0) return 2;
    if (octo_fixture_new_v1(0, "--fixture=approved") ||
        octo_fixture_new_v1(1, NULL) || octo_fixture_new_v1(1, "other")) return 3;
    OctoFixture *lab = octo_fixture_new_v1(1, "--fixture=disabled");
    const uint8_t req[] = "{\"version\":1,\"request\":{\"op\":\"open\",\"target\":{\"app\":\"octo.fixture\",\"window\":\"settings\"}}}";
    if (!lab || octo_fixture_call_v1(lab, NULL, 1) ||
        octo_fixture_call_v1(lab, req, 65537)) return 4;
    const char *reply = octo_fixture_call_v1(lab, req, sizeof(req)-1);
    if (!reply || strcmp(reply, "{\"status\":\"disabled\"}")) return 5;
    octo_fixture_free_v1(lab);
    lab = octo_fixture_new_v1(1, "--browser=disabled");
    reply = lab ? octo_fixture_call_v1(lab, req, sizeof(req)-1) : NULL;
    if (!reply || strcmp(reply, "{\"status\":\"disabled\"}")) return 6;
    octo_fixture_free_v1(lab);
    octo_fixture_free_v1(NULL);
    puts(value);
    return 0;
}
