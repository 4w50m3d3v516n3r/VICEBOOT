/**
 * \file vsyncarch.c
 * \brief VICEBOOT per-frame hooks (replaces the headless UI's vsyncarch.c)
 *
 * Once per frame, before the emulator syncs: read the C64 input events the
 * kernel translated (/dev/vbinput, ADR 0018) and apply them: keyboard matrix,
 * RESTORE, joysticks. The settings menu key opens the menu (Phase 10,
 * ADR 0019).
 *
 * Based on the headless UI's vsyncarch.c. VICEBOOT changes: Phase 9, 10.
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
#include <string.h>
#include <unistd.h>

#include "joyport.h"
#include "joystick.h"
#include "kbdbuf.h"
#include "keyboard.h"
#include "log.h"
#include "machine.h"
#include "mainlock.h"
#include "mouse.h"
#include "mousedrv.h"
#include "ui.h"
#include "videoarch.h"
#include "vsyncapi.h"
#include "viceboot.h"
#include "vbui/vbui.h"

static int pause_pending = 0;
static int vb_input_fd_ = -2;
extern int vbui_menu_key_usage; /* vbui_main.c */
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

/* Events read from the kernel but not applied yet. Per frame each key (and
 * RESTORE, each joystick port) changes at most once: a key pressed and
 * released between two frames would otherwise never be seen by the KERNAL's
 * keyboard scan (every 1/60 s), and the key would be lost. */
#define VB_QUEUE 512
static struct vb_event vb_queue[VB_QUEUE];
static unsigned int vb_q_head, vb_q_tail;

/* Identifies what an event changes: matrix position, RESTORE, joy port. */
static int vb_event_target(const struct vb_event *e)
{
    switch (e->type) {
        case VB_EV_KEY:
            return (e->a & 7) * 8 + (e->b & 7);
        case VB_EV_RESTORE:
            return 64;
        case VB_EV_JOY:
            return 65 + (e->a & 1);
        default:
            return -1;
    }
}

/* The input device, opened on first use (-1: not on VICEBOOT). */
int vb_input_fd(void)
{
    if (vb_input_fd_ == -2) {
        vb_input_fd_ = open(VB_DEV_INPUT, O_RDONLY | O_NONBLOCK);
        if (vb_input_fd_ < 0) {
            log_warning(LOG_DEFAULT, "VICEBOOT: %s not available: no input", VB_DEV_INPUT);
        }
    }
    return vb_input_fd_;
}

/* Drops queued C64 events and releases every key, RESTORE and the joystick
 * ports: around the settings menu nothing may stay pressed. */
void vb_input_flush(void)
{
    vb_q_head = vb_q_tail;
    keyboard_key_clear();
    vb_force_shift = vb_suppress_shift = vb_user_lshift = vb_user_rshift = 0;
    machine_set_restore_key(0);
    joystick_set_value_absolute(JOYPORT_1, 0);
    joystick_set_value_absolute(JOYPORT_2, 0);
    mouse_button(0, 0);
    mouse_button(1, 0);
    mouse_button(2, 0);
}

static void vb_apply(const struct vb_event *e)
{
    int32_t wheel;

    switch (e->type) {
        case VB_EV_KEY:
            vb_key(e->a, e->b, e->c);
            break;
        case VB_EV_RESTORE:
            machine_set_restore_key(e->c ? 1 : 0);
            break;
        case VB_EV_JOY:
            if (e->a == 1 || e->a == 2) {
                joystick_set_value_absolute(e->a == 1 ? JOYPORT_1 : JOYPORT_2, (uint16_t)e->value);
            }
            break;
        case VB_EV_HOSTKEY:
            if (e->c && e->a == vbui_menu_key_usage) {
                vbui_open_menu();
            } else if (e->c && e->a == vbui_floppy_key()) {
                /* "A new floppy is in the real drive" (F11). */
                vbui_floppy_changed();
            }
            break;
        /* Mouse (only sent while VICE's "Mouse" is on, mousedrv.c): +y is
         * down, as VICE's mouse_move() expects from a UI. */
        case VB_EV_MOUSE:
            mouse_move((float)(int16_t)(e->value & 0xFFFF), (float)(int16_t)(e->value >> 16));
            break;
        case VB_EV_MOUSEBUTTON:
            mouse_button(e->a, e->c ? 1 : 0);
            break;
        case VB_EV_WHEEL:
            /* One click of the wheel button per detent (Micromys). */
            wheel = (int32_t)e->value;
            wheel = wheel > 16 ? 16 : wheel < -16 ? -16 : wheel;
            for (; wheel != 0; wheel += wheel > 0 ? -1 : 1) {
                mouse_button(wheel > 0 ? 3 : 4, 1);
                mouse_button(wheel > 0 ? 3 : 4, 0);
            }
            break;
        default:
            break;
    }
}

static void vb_poll_input(void)
{
    struct vb_event ev[64];
    ssize_t n;
    int i;
    uint8_t changed[67];

    int fd = vb_input_fd();

    if (fd < 0) {
        return;
    }
    /* Fetch what the kernel has, as far as the queue takes it. */
    while (vb_q_tail - vb_q_head <= VB_QUEUE - 64 && (n = read(fd, ev, sizeof ev)) > 0) {
        for (i = 0; i < (int)(n / (ssize_t)sizeof ev[0]); i++) {
            vb_queue[vb_q_tail++ % VB_QUEUE] = ev[i];
        }
        if (n < (ssize_t)sizeof ev) {
            break;
        }
    }
    /* Apply in order, until something would change a second time this frame. */
    memset(changed, 0, sizeof changed);
    while (vb_q_head != vb_q_tail) {
        const struct vb_event *e = &vb_queue[vb_q_head % VB_QUEUE];
        int t = vb_event_target(e);
        if (t >= 0) {
            if (changed[t]) {
                break;
            }
            changed[t] = 1;
        }
        vb_apply(e);
        vb_q_head++;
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
    vbui_frame_hook((int)(vb_frames_since_ready() > 1000 ? 1000 : vb_frames_since_ready()));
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
