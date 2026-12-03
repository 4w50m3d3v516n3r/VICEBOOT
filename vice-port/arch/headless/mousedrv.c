/*
 * mousedrv.c - VICEBOOT mouse driver (F5, docs/vice-features.md): the PC
 * mouse drives VICE's mouse emulation (1351, NEOS, Amiga/Atari ST mice,
 * Micromys wheel, paddles) while the "Mouse" resource is on.
 *
 * Replaces src/arch/headless/mousedrv.c (which does nothing). Events come
 * from /dev/vbinput (vsyncarch.c reads them); this file tells the kernel to
 * send mouse events in C64 mode and passes buttons to VICE.
 *
 * Based on VICE's headless and SDL mouse drivers. GPL-2.0-or-later.
 */

#include "vice.h"

#include <stddef.h>
#include <sys/ioctl.h>

#include "mouse.h"
#include "mousedrv.h"
#include "viceboot.h"
#include "vbui/vbui.h"

static mouse_func_t mouse_funcs;

void mousedrv_init(void)
{
}

/* Called by VICE when "Mouse" changes (and at start-up). */
void mousedrv_mouse_changed(void)
{
    int fd = vb_input_fd();

    if (fd >= 0) {
        ioctl(fd, VB_IOC_MOUSE, (unsigned long)(_mouse_enabled ? 1 : 0));
    }
}

int mousedrv_resources_init(const mouse_func_t *funcs)
{
    mouse_funcs = *funcs;
    return 0;
}

int mousedrv_cmdline_options_init(void)
{
    return 0;
}

/* bnumber: 0 left, 1 right, 2 middle (as /dev/vbinput), 3 wheel up,
 * 4 wheel down. */
void mouse_button(int bnumber, int state)
{
    void (*f)(int) = NULL;

    switch (bnumber) {
        case 0: f = mouse_funcs.mbl; break;
        case 1: f = mouse_funcs.mbr; break;
        case 2: f = mouse_funcs.mbm; break;
        case 3: f = mouse_funcs.mbu; break;
        case 4: f = mouse_funcs.mbd; break;
        default: break;
    }
    if (f != NULL) {
        f(state);
    }
}
