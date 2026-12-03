/*
 * vbui_input.c - VICEBOOT settings UI: keyboard, joystick and mouse input
 * (Phase 10, ADR 0019).
 *
 * While the menu is open /dev/vbinput is in UI mode: every key arrives as a
 * host key (HID usage, modifiers, the character it types in the configured
 * layout), the mouse is reported, gamepads keep sending joystick bits.
 * Navigation keys and joystick directions repeat while held.
 *
 * Tests replay a key script instead (-vbuiscript, see vbui_script_set()).
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */

#include "vice.h"

#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <time.h>
#include <unistd.h>

#include "archdep.h"
#include "lib.h"
#include "log.h"
#include "main.h"

#include "viceboot.h"
#include "vbui.h"

extern int vbui_menu_key_usage; /* vbui_main.c */

#define REPEAT_DELAY_MS 400
#define REPEAT_RATE_MS  70
#define MOUSE_STEP      24   /* mouse counts per menu line */

static int ui_mode;

/* Keys decoded but not returned yet. */
#define KQ 32
static vbui_key_t kq[KQ];
static unsigned int kq_head, kq_tail;

/* Auto-repeat: the key held, and when it fires next. */
static vbui_key_t rep_key;
static int rep_usage = -1;   /* keyboard usage, or -2 for the joystick */
static long long rep_next;
static unsigned int joy_bits;
static int mouse_acc;

static long long now_ms(void)
{
    struct timespec ts;

    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static void push(vbui_key_kind_t kind, unsigned int ch, int usage)
{
    if (kq_tail - kq_head < KQ) {
        kq[kq_tail % KQ].kind = kind;
        kq[kq_tail % KQ].ch = ch;
        kq[kq_tail % KQ].raw_usage = usage;
        kq_tail++;
    }
}

static void start_repeat(vbui_key_kind_t kind, unsigned int ch, int usage)
{
    rep_key.kind = kind;
    rep_key.ch = ch;
    rep_key.raw_usage = usage >= 0 ? usage : -1;
    rep_usage = usage;
    rep_next = now_ms() + REPEAT_DELAY_MS;
}

static vbui_key_kind_t usage_kind(int usage)
{
    if (usage == vbui_menu_key_usage) {
        return VBK_EXIT;
    }
    switch (usage) {
        case 0x52: return VBK_UP;
        case 0x51: return VBK_DOWN;
        case 0x50: return VBK_LEFT;
        case 0x4f: return VBK_RIGHT;
        case 0x28: /* RETURN */
        case 0x58: return VBK_SELECT; /* keypad ENTER */
        case 0x29: return VBK_BACK;   /* ESC = RUN/STOP */
        case 0x2a: return VBK_DEL;    /* backspace = INST/DEL */
        case 0x4c: return VBK_DEL;    /* delete */
        case 0x4b: return VBK_PGUP;
        case 0x4e: return VBK_PGDN;
        case 0x4a: return VBK_HOME;
        case 0x4d: return VBK_END;
        case 0x3a: return VBK_HELP;   /* F1 */
        default: return VBK_NONE;
    }
}

static void decode(const struct vb_event *e)
{
    vbui_key_kind_t k;
    unsigned int changed, pressed;

    switch (e->type) {
        case VB_EV_HOSTKEY:
            if (!e->c) {
                if (rep_usage == e->a) {
                    rep_usage = -1;
                }
                return;
            }
            k = usage_kind(e->a);
            if (k == VBK_NONE && e->value >= 0x20 && e->value < 0x100 && !(e->b & (VB_MOD_CTRL | VB_MOD_ALT))) {
                push(VBK_CHAR, e->value, e->a);
                start_repeat(VBK_CHAR, e->value, e->a);
            } else if (k != VBK_NONE) {
                push(k, 0, e->a);
                if (k != VBK_SELECT && k != VBK_BACK && k != VBK_EXIT && k != VBK_HELP) {
                    start_repeat(k, 0, e->a);
                }
            }
            return;
        case VB_EV_JOY:
            changed = e->value ^ joy_bits;
            pressed = changed & e->value;
            joy_bits = e->value;
            if (pressed & VB_JOY_FIRE) {
                push(VBK_SELECT, 0, -1);
            }
            k = (pressed & VB_JOY_UP) ? VBK_UP : (pressed & VB_JOY_DOWN) ? VBK_DOWN :
                (pressed & VB_JOY_LEFT) ? VBK_LEFT : (pressed & VB_JOY_RIGHT) ? VBK_RIGHT : VBK_NONE;
            if (k != VBK_NONE) {
                push(k, 0, -1);
                start_repeat(k, 0, -2);
            } else if (rep_usage == -2 && !(joy_bits & (VB_JOY_UP | VB_JOY_DOWN | VB_JOY_LEFT | VB_JOY_RIGHT))) {
                rep_usage = -1;
            }
            return;
        case VB_EV_MOUSE:
            mouse_acc += (int16_t)(e->value >> 16);
            while (mouse_acc <= -MOUSE_STEP) {
                push(VBK_UP, 0, -1);
                mouse_acc += MOUSE_STEP;
            }
            while (mouse_acc >= MOUSE_STEP) {
                push(VBK_DOWN, 0, -1);
                mouse_acc -= MOUSE_STEP;
            }
            return;
        case VB_EV_MOUSEBUTTON:
            if (e->c) {
                push(e->a == 0 ? VBK_SELECT : VBK_BACK, 0, -1);
            }
            return;
        case VB_EV_WHEEL:
            if ((int32_t)e->value > 0) {
                push(VBK_UP, 0, -1);
            } else if ((int32_t)e->value < 0) {
                push(VBK_DOWN, 0, -1);
            }
            return;
        default:
            return;
    }
}

static void poll_device(void)
{
    struct vb_event ev[32];
    int fd = vb_input_fd();
    ssize_t n;
    int i;

    if (fd < 0) {
        return;
    }
    while ((n = read(fd, ev, sizeof ev)) > 0) {
        for (i = 0; i < (int)(n / (ssize_t)sizeof ev[0]); i++) {
            decode(&ev[i]);
        }
        if (n < (ssize_t)sizeof ev) {
            break;
        }
    }
}

void vbui_input_open(void)
{
    int fd = vb_input_fd();

    vb_input_flush();
    if (fd >= 0) {
        ioctl(fd, VB_IOC_INPUT_MODE, 1UL);
    }
    ui_mode = 1;
    kq_head = kq_tail = 0;
    rep_usage = -1;
    joy_bits = 0;
    mouse_acc = 0;
}

void vbui_input_close(void)
{
    int fd = vb_input_fd();

    if (fd >= 0) {
        ioctl(fd, VB_IOC_INPUT_MODE, 0UL);
    }
    ui_mode = 0;
    /* Nothing pressed in the menu may reach the C64. */
    vb_input_flush();
}

/* ------------------------------------------------------------------ */
/* Test script: comma-separated keys, replayed one per wait.            */
/*   UP DOWN LEFT RIGHT RET STOP EXIT PGUP PGDN HOME END DEL F1          */
/*   T:text   (types the characters)                                    */
/*   DUMP     (prints the text screen to the log)                        */
/*   QUIT     (prints the text screen, then VICE exits: the last frame  */
/*             is the menu, VICEBOOT_LASTFRAME keeps it)                 */
/*   RUN      (ends the script: the menu closes, the C64 keeps running) */

static char *script;
static char *script_pos;

void vbui_script_set(const char *s)
{
    lib_free(script);
    script = (s != NULL && s[0] != 0) ? lib_strdup(s) : NULL;
    script_pos = script;
}

int vbui_script_active(void)
{
    return script != NULL;
}

static void dump_screen(void)
{
    int y, x;
    char line[VBUI_COLS + 1];

    for (y = 0; y < VBUI_ROWS; y++) {
        for (x = 0; x < VBUI_COLS; x++) {
            uint8_t sc = vbui_scr[y][x] & 0x7f;
            char c;
            if (sc >= 0x01 && sc <= 0x1a) {
                c = (char)('a' + sc - 1);
            } else if (sc >= 0x41 && sc <= 0x5a) {
                c = (char)('A' + sc - 0x41);
            } else if (sc >= 0x20 && sc <= 0x3f) {
                c = (char)sc;
            } else if (sc == 0x00) {
                c = '@';
            } else {
                c = '#';  /* graphics */
            }
            line[x] = c;
        }
        line[VBUI_COLS] = 0;
        log_message(LOG_DEFAULT, "VBUI|%s|", line);
    }
}

static vbui_key_t script_next(void)
{
    vbui_key_t k = { VBK_NONE, 0, -1 };
    char tok[64];
    size_t n = 0;
    static const char *typing;

    if (typing != NULL && *typing) {
        k.kind = VBK_CHAR;
        k.ch = (unsigned char)*typing++;
        return k;
    }
    typing = NULL;
    for (;;) {
        while (script_pos != NULL && (*script_pos == ',' || *script_pos == ' ')) {
            script_pos++;
        }
        if (script_pos == NULL || *script_pos == 0) {
            strcpy(tok, "QUIT");
        } else {
            n = 0;
            while (*script_pos && *script_pos != ',' && n < sizeof tok - 1) {
                tok[n++] = *script_pos++;
            }
            tok[n] = 0;
        }
        if (!strcmp(tok, "UP")) { k.kind = VBK_UP; }
        else if (!strcmp(tok, "DOWN")) { k.kind = VBK_DOWN; }
        else if (!strcmp(tok, "LEFT")) { k.kind = VBK_LEFT; }
        else if (!strcmp(tok, "RIGHT")) { k.kind = VBK_RIGHT; }
        else if (!strcmp(tok, "RET")) { k.kind = VBK_SELECT; }
        else if (!strcmp(tok, "STOP")) { k.kind = VBK_BACK; }
        else if (!strcmp(tok, "EXIT")) { k.kind = VBK_EXIT; }
        else if (!strcmp(tok, "PGUP")) { k.kind = VBK_PGUP; }
        else if (!strcmp(tok, "PGDN")) { k.kind = VBK_PGDN; }
        else if (!strcmp(tok, "HOME")) { k.kind = VBK_HOME; }
        else if (!strcmp(tok, "END")) { k.kind = VBK_END; }
        else if (!strcmp(tok, "DEL")) { k.kind = VBK_DEL; }
        else if (!strcmp(tok, "F1")) { k.kind = VBK_HELP; }
        else if (!strncmp(tok, "T:", 2)) {
            static char text[64];
            strcpy(text, tok + 2);
            if (text[0] == 0) {
                continue;
            }
            typing = text + 1;
            k.kind = VBK_CHAR;
            k.ch = (unsigned char)text[0];
            return k;
        }
        else if (!strcmp(tok, "DUMP")) { dump_screen(); continue; }
        else if (!strcmp(tok, "RUN")) {
            /* End of the script without quitting: close the menu and let the
             * C64 run (e.g. what the file browser autostarted). */
            log_message(LOG_DEFAULT, "VICEBOOT: UI script done, emulation continues");
            lib_free(script);
            script = NULL;
            script_pos = NULL;
            k.kind = VBK_EXIT;
        }
        else if (!strcmp(tok, "QUIT")) {
            dump_screen();
            log_message(LOG_DEFAULT, "VICEBOOT: UI script done");
            lib_free(script);
            script = NULL;
            archdep_vice_exit(0);
        } else {
            log_warning(LOG_DEFAULT, "VICEBOOT: UI script: unknown key '%s'", tok);
            continue;
        }
        return k;
    }
}

vbui_key_t vbui_wait_key_ms(int ms)
{
    long long start = now_ms();
    vbui_key_t k = { VBK_NONE, 0, -1 };

    if (script != NULL) {
        return script_next();
    }
    for (;;) {
        poll_device();
        if (kq_head != kq_tail) {
            return kq[kq_head++ % KQ];
        }
        if (rep_usage != -1 && now_ms() >= rep_next) {
            rep_next = now_ms() + REPEAT_RATE_MS;
            return rep_key;
        }
        if (ms >= 0 && now_ms() - start >= ms) {
            return k;
        }
        usleep(10000);
    }
}

vbui_key_t vbui_wait_key(void)
{
    return vbui_wait_key_ms(-1);
}
