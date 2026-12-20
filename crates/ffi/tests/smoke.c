#include "octo.h"
#include <stdio.h>
#include <string.h>

int main(void) {
    if (octo_abi_version() != OCTO_ABI_VERSION) return 1;
    const char *value = octo_capabilities_json();
    if (!value || strcmp(value, "{\"abi_version\":1,\"adapters\":[],\"live_input\":false}") != 0) return 2;
    puts(value);
    return 0;
}
