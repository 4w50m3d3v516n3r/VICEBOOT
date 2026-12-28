/*
 * dynlib.c - VICE's loading of libraries, on VICEBOOT (Phase 11.1, ADR 0031).
 *
 * Replaces src/arch/shared/dynlib.c. VICE is linked statically against musl,
 * whose dlopen loads nothing. The one library VICE needs at run time on
 * VICEBOOT is OpenCBM, for real disk drives (src/opencbmlib.c), and its 13
 * functions are part of VICE here (vbui/opencbm_vb.c, one ioctl on /dev/iec0
 * each). Asked for by OpenCBM's name, this file hands them out; any other
 * library is not there, as before.
 *
 * The OpenCBM "library" is always there, with an adapter or without. VICE
 * fills its table of functions once, at start-up (realdevice_init), and
 * calls through it without looking (its asserts are compiled out): so a
 * unit that is a real drive in the saved settings must never meet an empty
 * table. Without an adapter the functions fail, and VICE falls back to the
 * file system device when the user picks the real drive.
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */
#include "vice.h"

#include <string.h>

#include "archdep.h"
#include "dynlib.h"
#include "opencbm_vb.h"

static const struct {
    const char *name;
    void *function;
} opencbm[] = {
    { "cbm_driver_open", (void *)cbm_driver_open },
    { "cbm_driver_close", (void *)cbm_driver_close },
    { "cbm_get_driver_name", (void *)cbm_get_driver_name },
    { "cbm_listen", (void *)cbm_listen },
    { "cbm_talk", (void *)cbm_talk },
    { "cbm_open", (void *)cbm_open },
    { "cbm_close", (void *)cbm_close },
    { "cbm_raw_read", (void *)cbm_raw_read },
    { "cbm_raw_write", (void *)cbm_raw_write },
    { "cbm_unlisten", (void *)cbm_unlisten },
    { "cbm_untalk", (void *)cbm_untalk },
    { "cbm_get_eoi", (void *)cbm_get_eoi },
    { "cbm_reset", (void *)cbm_reset },
};

/* What vice_dynlib_open gives for OpenCBM: only its address counts. */
static char opencbm_handle;

static const char *last_error = "no error";

void *vice_dynlib_open(const char *name)
{
    if (strcmp(name, ARCHDEP_OPENCBM_SO_NAME) == 0) {
        last_error = "no error";
        return &opencbm_handle;
    }
    last_error = "VICEBOOT's VICE is linked statically: it loads no libraries";
    return NULL;
}

void *vice_dynlib_symbol(void *handle, const char *name)
{
    size_t i;

    if (handle == &opencbm_handle) {
        for (i = 0; i < sizeof opencbm / sizeof opencbm[0]; i++) {
            if (strcmp(name, opencbm[i].name) == 0) {
                return opencbm[i].function;
            }
        }
    }
    last_error = "no such function";
    return NULL;
}

char *vice_dynlib_error(void)
{
    return (char *)last_error;
}

int vice_dynlib_close(void *handle)
{
    return handle == &opencbm_handle ? 0 : -1;
}
