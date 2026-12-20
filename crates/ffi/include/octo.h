#ifndef OCTO_H
#define OCTO_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Check the ABI version before using the rest of this header's API. */
#define OCTO_ABI_VERSION 1U
uint32_t octo_abi_version(void);

/* Always non-null. Borrowed, immutable UTF-8 JSON, NUL terminated, valid until the library
 * unloads. Do not free or mutate. No capability is implied beyond the JSON. */
const char *octo_capabilities_json(void);

#ifdef __cplusplus
}
#endif
#endif
