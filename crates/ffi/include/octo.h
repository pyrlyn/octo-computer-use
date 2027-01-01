#ifndef OCTO_H
#define OCTO_H

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Check the ABI version before using the rest of this header's API. */
#define OCTO_ABI_VERSION 1U
uint32_t octo_abi_version(void);

/* Always non-null. Borrowed, immutable UTF-8 JSON, NUL terminated, valid until the library
 * unloads. Do not free or mutate. No capability is implied beyond the JSON. */
const char *octo_capabilities_json(void);

/* Additive ABI 1 extension for a synthetic session only. Pass the checked
 * ABI version and a NUL-terminated --fixture=... selector, or --browser=... for the
 * bundled page in a disposable browser. Null on failure.
 * The caller owns the handle, confines it to one thread, and frees it once. */
typedef struct OctoFixture OctoFixture;
OctoFixture *octo_fixture_new_v1(uint32_t abi, const char *option);
/* Request is a UTF-8 byte span (max 65536 bytes). Return value is borrowed
 * NUL-terminated UTF-8 until the next call or free. Invalid arguments or
 * internal failure return NULL. Discard the handle on NULL. Policy failures
 * are ordinary structured replies. Never free the return value. */
const char *octo_fixture_call_v1(OctoFixture *handle, const uint8_t *bytes, size_t len);
/* NULL is a no-op. */
void octo_fixture_free_v1(OctoFixture *handle);

#ifdef __cplusplus
}
#endif
#endif
