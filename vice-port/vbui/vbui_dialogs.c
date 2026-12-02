/*
 * vbui_dialogs.c - VICEBOOT settings UI: text input, slider and message box
 * dialogs for VICE's SDL menu definitions (Phase 10, ADR 0019).
 *
 * Implements sdl_ui_readline, sdl_ui_text_input_dialog,
 * sdl_ui_slider_input_dialog (uimenu.h) and message_box (uimsgbox.h).
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */

#include "vice.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "lib.h"
#include "uimenu.h"
#include "uimsgbox.h"

#include "vbui.h"

#define LINE_MAX_LEN 255

/* Edits a line in place at x,y over `w` columns; returns 1 on RETURN, 0 on
 * RUN/STOP. */
static int edit_line(char *buf, size_t size, int x, int y, int w)
{
    size_t len = strlen(buf), pos = len, first = 0;

    for (;;) {
        vbui_key_t k;
        size_t i;

        if (pos < first) {
            first = pos;
        }
        if (pos >= first + (size_t)w) {
            first = pos - (size_t)w + 1;
        }
        vbui_fill(x, y, w, SC_SPACE, VBUI_VALUE);
        for (i = 0; i < (size_t)w && first + i < len; i++) {
            vbui_put(x + (int)i, y, vbui_ascii_to_sc((unsigned char)buf[first + i]), VBUI_VALUE);
        }
        vbui_reverse(x + (int)(pos - first), y, 1, VBUI_CURSOR);  /* the cursor */
        vbui_present();

        k = vbui_wait_key();
        switch (k.kind) {
            case VBK_SELECT:
                return 1;
            case VBK_BACK:
            case VBK_EXIT:
                return 0;
            case VBK_LEFT:
                if (pos > 0) {
                    pos--;
                }
                break;
            case VBK_RIGHT:
                if (pos < len) {
                    pos++;
                }
                break;
            case VBK_HOME:
                pos = 0;
                break;
            case VBK_END:
                pos = len;
                break;
            case VBK_DEL:
                if (pos > 0) {
                    memmove(buf + pos - 1, buf + pos, len - pos + 1);
                    pos--;
                    len--;
                }
                break;
            case VBK_CHAR:
                if (len + 1 < size && k.ch >= 0x20 && k.ch < 0x7f) {
                    memmove(buf + pos + 1, buf + pos, len - pos + 1);
                    buf[pos++] = (char)k.ch;
                    len++;
                }
                break;
            default:
                break;
        }
    }
}

char *sdl_ui_readline(const char *previous, int pos_x, int pos_y)
{
    char buf[LINE_MAX_LEN + 1];

    buf[0] = 0;
    if (previous != NULL) {
        strncpy(buf, previous, LINE_MAX_LEN);
        buf[LINE_MAX_LEN] = 0;
    }
    if (pos_x >= VBUI_COLS - 1) {
        pos_x = 1;
    }
    if (!edit_line(buf, sizeof buf, pos_x, pos_y, VBUI_COLS - 1 - pos_x)) {
        return NULL;
    }
    return lib_strdup(buf);
}

char *sdl_ui_text_input_dialog(const char *title, const char *previous)
{
    char buf[LINE_MAX_LEN + 1];

    buf[0] = 0;
    if (previous != NULL) {
        strncpy(buf, previous, LINE_MAX_LEN);
        buf[LINE_MAX_LEN] = 0;
    }
    vbui_box(1, 9, VBUI_COLS - 2, 5, VBUI_FRAME, title);
    vbui_print(3, 12, "RETURN=OK  STOP=Cancel", VBUI_DIM, -1);
    if (!edit_line(buf, sizeof buf, 3, 10, VBUI_COLS - 6)) {
        return NULL;
    }
    return lib_strdup(buf);
}

int sdl_ui_slider_input_dialog(const char *title, const int cur, const int min, const int max)
{
    const int bar = 30;
    int v = cur, step;

    if (max <= min) {
        return cur;
    }
    step = (max - min) / 10;
    if (step < 1) {
        step = 1;
    }
    for (;;) {
        char num[16];
        int filled, i;
        vbui_key_t k;

        vbui_box(1, 9, VBUI_COLS - 2, 6, VBUI_FRAME, title);
        filled = (int)((long long)(v - min) * bar * 2 / (max - min));
        for (i = 0; i < bar; i++) {
            uint8_t sc = (filled >= 2 * (i + 1)) ? SC_BLOCK : (filled == 2 * i + 1) ? SC_HALF : SC_CHECKER;
            vbui_put(3 + i, 10, sc, VBUI_VALUE);
        }
        snprintf(num, sizeof num, "%d", v);
        vbui_print(3, 11, num, VBUI_VALUE, -1);
        vbui_print(3, 13, "CRSR=Change RETURN=OK STOP=Cancel", VBUI_DIM, -1);
        vbui_present();

        k = vbui_wait_key();
        switch (k.kind) {
            case VBK_LEFT:
            case VBK_DOWN:
                v = v > min ? v - 1 : min;
                break;
            case VBK_RIGHT:
            case VBK_UP:
                v = v < max ? v + 1 : max;
                break;
            case VBK_PGDN:
                v = v - step > min ? v - step : min;
                break;
            case VBK_PGUP:
                v = v + step < max ? v + step : max;
                break;
            case VBK_HOME:
                v = min;
                break;
            case VBK_END:
                v = max;
                break;
            case VBK_SELECT:
                return v;
            case VBK_BACK:
            case VBK_EXIT:
                return cur;
            default:
                break;
        }
    }
}

/* Word-wraps `msg` into lines of at most `w` characters; returns the count. */
static int wrap(const char *msg, char lines[][VBUI_COLS], int maxlines, int w)
{
    int n = 0;

    while (*msg && n < maxlines) {
        int len = 0, cut = -1;
        while (msg[len] && msg[len] != '\n' && len < w) {
            if (msg[len] == ' ') {
                cut = len;
            }
            len++;
        }
        if (msg[len] && msg[len] != '\n' && cut > 0) {
            len = cut;
        }
        memcpy(lines[n], msg, (size_t)len);
        lines[n][len] = 0;
        n++;
        msg += len;
        while (*msg == ' ' || *msg == '\n') {
            msg++;
        }
    }
    return n;
}

int message_box(const char *title, char *message, int message_mode)
{
    static const char *ok[] = { "OK", NULL };
    static const char *yesno[] = { "YES", "NO", NULL };
    static const char *units[] = { "8", "9", "10", "11", "SKIP", NULL };
    static const char *jam[] = { "RESET", "HARD RESET", "CONTINUE", "MONITOR", "QUIT", NULL };
    const char **buttons;
    char lines[12][VBUI_COLS];
    int n, nb = 0, cur = 0, i, h, y0;

    switch (message_mode) {
        case MESSAGE_OK: buttons = ok; break;
        case MESSAGE_YESNO: buttons = yesno; break;
        case MESSAGE_UNIT_SELECT: buttons = units; break;
        case MESSAGE_CPUJAM: buttons = jam; break;
        default: return -1;
    }
    while (buttons[nb] != NULL) {
        nb++;
    }
    n = wrap(message != NULL ? message : "", lines, 12, VBUI_COLS - 6);
    h = n + 4;
    y0 = (VBUI_ROWS - h) / 2;
    for (;;) {
        int x;
        vbui_key_t k;

        vbui_box(1, y0, VBUI_COLS - 2, h, VBUI_FRAME, title);
        for (i = 0; i < n; i++) {
            vbui_print(3, y0 + 1 + i, lines[i], VBUI_TEXT, VBUI_COLS - 6);
        }
        x = 3;
        for (i = 0; i < nb; i++) {
            int len = (int)strlen(buttons[i]);
            if (x + len + 2 > VBUI_COLS - 2) {
                break;
            }
            vbui_put(x, y0 + h - 2, SC_SPACE, VBUI_VALUE);
            vbui_print(x + 1, y0 + h - 2, buttons[i], VBUI_VALUE, -1);
            vbui_put(x + 1 + len, y0 + h - 2, SC_SPACE, VBUI_VALUE);
            if (i == cur) {
                vbui_reverse(x, y0 + h - 2, len + 2, VBUI_CURSOR);
            }
            x += len + 3;
        }
        vbui_present();

        k = vbui_wait_key();
        switch (k.kind) {
            case VBK_LEFT:
            case VBK_UP:
                cur = (cur + nb - 1) % nb;
                break;
            case VBK_RIGHT:
            case VBK_DOWN:
                cur = (cur + 1) % nb;
                break;
            case VBK_SELECT:
                return cur;
            case VBK_BACK:
            case VBK_EXIT:
                return -1;
            default:
                break;
        }
    }
}
