/**
 * \file vsyncarch.c
 * \brief VICEBOOT per-frame hooks (replaces the headless UI's vsyncarch.c)
 *
 * Once per frame, before the emulator syncs: read the C64 input events the
 * kernel translated (/dev/vbinput, ADR 0018) and apply them: keyboard matrix,
 * RESTORE, joysticks.
 *
 * Based on the headless UI's vsyncarch.c. VICEBOOT changes: Phase 9.
 */

/* This file is part of VICE, the Versatile Commodore Emulator.
 * See README for copyright notice.
 *
 *  This program is free software; you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation; either version 2 of the License, or
 *  (at your option) any later version.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 */

#include "vice.h"

#include <fcntl.h>
#include <unistd.h>

#include "joyport.h"
#include "joystick.h"
#include "kbdbuf.h"
#include "keyboard.h"
#include "log.h"
#include "machine.h"
#include "mainlock.h"
#include "ui.h"
#include "videoarch.h"
#include "vsyncapi.h"
#include "viceboot.h"

static int pause_pending = 0;
static int vb_input_fd = -2;
/* How many keys currently ask for SHIFT to be held / released. */
static int vb_force_shift, vb_suppress_shift;
static int vb_user_lshift, vb_user_rshift;

/* C64 matrix positions of the two SHIFT keys. */
#define LSHIFT_ROW 1
#define LSHIFT_COL 7
#define RSHIFT_ROW 6
#define RSHIFT_COL 4

static void vb_update_shift(void)
{
    int l = (vb_user_lshift || vb_force_shift) && !vb_suppress_shift;
    int r = vb_user_rshift && !vb_suppress_shift;
    keyboard_set_keyarr_any(LSHIFT_ROW, LSHIFT_COL, l);
    keyboard_set_keyarr_any(RSHIFT_ROW, RSHIFT_COL, r);
}

static void vb_key(int row, int col, int c)
{
    int down = c & VB_KEY_DOWN;

    if (row == LSHIFT_ROW && col == LSHIFT_COL) {
        vb_user_lshift = down;
        vb_update_shift();
        return;
    }
    if (row == RSHIFT_ROW && col == RSHIFT_COL) {
        vb_user_rshift = down;
        vb_update_shift();
        return;
    }
    if (c & VB_KEY_SHIFT_ON) {
        vb_force_shift += down ? 1 : -1;
        if (vb_force_shift < 0) {
            vb_force_shift = 0;
        }
    }
    if (c & VB_KEY_SHIFT_OFF) {
        vb_suppress_shift += down ? 1 : -1;
        if (vb_suppress_shift < 0) {
            vb_suppress_shift = 0;
        }
    }
    vb_update_shift();
    keyboard_set_keyarr_any(row, col, down);
}

static void vb_poll_input(void)
{
    struct vb_event ev[64];
    ssize_t n;
    int i;

    if (vb_input_fd == -2) {
        vb_input_fd = open(VB_DEV_INPUT, O_RDONLY | O_NONBLOCK);
        if (vb_input_fd < 0) {
            log_warning(LOG_DEFAULT, "VICEBOOT: %s not available: no input", VB_DEV_INPUT);
        }
    }
    if (vb_input_fd < 0) {
        return;
    }
    while ((n = read(vb_input_fd, ev, sizeof ev)) > 0) {
        for (i = 0; i < (int)(n / (ssize_t)sizeof ev[0]); i++) {
            switch (ev[i].type) {
                case VB_EV_KEY:
                    vb_key(ev[i].a, ev[i].b, ev[i].c);
                    break;
                case VB_EV_RESTORE:
                    machine_set_restore_key(ev[i].c ? 1 : 0);
                    break;
                case VB_EV_JOY:
                    if (ev[i].a == 1 || ev[i].a == 2) {
                        joystick_set_value_absolute(ev[i].a == 1 ? JOYPORT_1 : JOYPORT_2, (uint16_t)ev[i].value);
                    }
                    break;
                default:
                    break; /* host keys: the settings UI (Phase 10) */
            }
        }
        if (n < (ssize_t)sizeof ev) {
            break;
        }
    }
}

void vb_fastboot_start(void); /* video.c */

void vsyncarch_presync(void)
{
    static int first = 1;

    if (first) {
        first = 0;
        vb_fastboot_start();
    }
    vb_poll_input();
    ui_update_lightpen();
    joystick();
}

void vsyncarch_postsync(void)
{
    /* this function is called once a frame, so this
       handles single frame advance */
    if (pause_pending) {
        ui_pause_enable();
        pause_pending = 0;
    }
}

void vsyncarch_advance_frame(void)
{
    ui_pause_disable();
    pause_pending = 1;
}
