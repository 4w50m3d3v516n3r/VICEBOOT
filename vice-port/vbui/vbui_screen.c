/*
 * vbui_screen.c - VICEBOOT settings UI: the 40x25 C64 text screen
 * (Phase 10, ADR 0019).
 *
 * The screen is kept as screen codes + colours and drawn with the glyphs of
 * the CHARGEN ROM VICE has loaded (lower-case set), into VICE's draw buffer at
 * the VIC-II's text area, then rendered by VICE (palette, colour encoding)
 * like an emulated frame.
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */

#include "vice.h"

#include <string.h>

#include "video.h"
#include "videoarch.h"
#include "viewport.h"

#include "vbui.h"

/* The C64 character ROM VICE loaded (4 KiB: upper-case set, then lower-case). */
extern uint8_t mem_chargen_rom[];

uint8_t vbui_scr[VBUI_ROWS][VBUI_COLS];
uint8_t vbui_colr[VBUI_ROWS][VBUI_COLS];

/* ASCII (and VICE's UIFONT control characters, uifonts.h) to screen codes of
 * the lower-case character set. */
uint8_t vbui_ascii_to_sc(unsigned char c)
{
    switch (c) {
        case 0x01: return SC_TEE_R;   /* menu header left */
        case 0x02: return SC_TEE_L;   /* menu header right */
        case 0x03: return '>';        /* submenu marker */
        case 0x04: return SC_SPACE;
        case 0x05: return SC_SPACE;   /* unchecked */
        case 0x06: return SC_CHECK;   /* checked */
        case 0x07: return SC_TL;
        case 0x08: return SC_TR;
        case 0x09: return SC_BL;
        case 0x0a: return SC_BR;
        case 0x0b: return SC_VLINE;
        case 0x0c: return SC_HLINE;
        case 0x0d: return SC_TEE_R;
        case 0x0e: return SC_TEE_L;
        case 0x0f: return SC_CHECKER; /* slider, empty */
        case 0x10: return SC_BLOCK;   /* slider, full */
        case 0x11: return SC_HALF;    /* slider, half */
        case 0x12: return SC_UP;
        case 0x13: return 0x16;       /* "v": there is no down arrow */
        default: break;
    }
    if (c >= 'a' && c <= 'z') {
        return (uint8_t)(c - 'a' + 1);
    }
    if (c >= 'A' && c <= 'Z') {
        return (uint8_t)(c - 'A' + 0x41);
    }
    if (c >= 0x20 && c <= 0x3f) {
        return c;
    }
    switch (c) {
        case '@': return 0x00;
        case '[': return 0x1b;
        case ']': return 0x1d;
        case '^': return 0x1e;
        case '_': return 0x64;
        case '`': return 0x27;
        case '{': return 0x28;
        case '}': return 0x29;
        case '|': return SC_VLINE;
        case '~': return 0x2d;
        case '\\': return 0x2f;
        case 0xa3: return 0x1c;       /* pound sign */
        default: return 0x3f;         /* '?' for what the C64 can't show */
    }
}

void vbui_cls(void)
{
    memset(vbui_scr, SC_SPACE, sizeof vbui_scr);
    memset(vbui_colr, VBUI_TEXT, sizeof vbui_colr);
}

void vbui_put(int x, int y, uint8_t sc, uint8_t color)
{
    if (x >= 0 && x < VBUI_COLS && y >= 0 && y < VBUI_ROWS) {
        vbui_scr[y][x] = sc;
        vbui_colr[y][x] = color;
    }
}

static int print_sc(int x, int y, const char *s, uint8_t color, int max, uint8_t rev)
{
    int n = 0;

    if (s == NULL) {
        return 0;
    }
    if (max < 0) {
        max = VBUI_COLS - x;
    }
    while (*s && n < max && x + n < VBUI_COLS) {
        vbui_put(x + n, y, (uint8_t)(vbui_ascii_to_sc((unsigned char)*s) | rev), color);
        s++;
        n++;
    }
    return n;
}

int vbui_print(int x, int y, const char *s, uint8_t color, int max)
{
    return print_sc(x, y, s, color, max, 0);
}

int vbui_print_rev(int x, int y, const char *s, uint8_t color, int max)
{
    return print_sc(x, y, s, color, max, 0x80);
}

void vbui_fill(int x, int y, int w, uint8_t sc, uint8_t color)
{
    int i;

    for (i = 0; i < w; i++) {
        vbui_put(x + i, y, sc, color);
    }
}

/* Reverse video for a run of cells (the selection bar). */
void vbui_reverse(int x, int y, int w, uint8_t color)
{
    int i;

    for (i = 0; i < w; i++) {
        if (x + i >= 0 && x + i < VBUI_COLS && y >= 0 && y < VBUI_ROWS) {
            vbui_scr[y][x + i] ^= 0x80;
            vbui_colr[y][x + i] = color;
        }
    }
}

/* A PETSCII frame; the caption goes into the top line. */
void vbui_box(int x, int y, int w, int h, uint8_t color, const char *caption)
{
    int i;

    vbui_put(x, y, SC_TL, color);
    vbui_put(x + w - 1, y, SC_TR, color);
    vbui_put(x, y + h - 1, SC_BL, color);
    vbui_put(x + w - 1, y + h - 1, SC_BR, color);
    vbui_fill(x + 1, y, w - 2, SC_HLINE, color);
    vbui_fill(x + 1, y + h - 1, w - 2, SC_HLINE, color);
    for (i = 1; i < h - 1; i++) {
        vbui_put(x, y + i, SC_VLINE, color);
        vbui_fill(x + 1, y + i, w - 2, SC_SPACE, VBUI_TEXT);
        vbui_put(x + w - 1, y + i, SC_VLINE, color);
    }
    if (caption != NULL && caption[0] != 0) {
        int len = (int)strlen(caption);
        if (len > w - 6) {
            len = w - 6;
        }
        vbui_put(x + 2, y, SC_SPACE, VBUI_TITLE);
        vbui_print(x + 3, y, caption, VBUI_TITLE, len);
        vbui_put(x + 3 + len, y, SC_SPACE, VBUI_TITLE);
    }
}

void vbui_page(const char *caption, const char *help)
{
    static const char title[] = "** VICEBOOT  *  VICE " VERSION " **";
    int len;

    vbui_cls();
    len = (int)strlen(title);
    vbui_print((VBUI_COLS - len) / 2, 0, title, VBUI_TITLE, -1);
    vbui_box(0, 2, VBUI_COLS, VBUI_ITEM_ROWS + 2, VBUI_FRAME, caption);
    if (help != NULL) {
        len = (int)strlen(help);
        if (len > VBUI_COLS) {
            len = VBUI_COLS;
        }
        vbui_print((VBUI_COLS - len) / 2, VBUI_ROWS - 1, help, VBUI_DIM, len);
    }
}

/* Draws the screen into VICE's draw buffer and shows it. */
void vbui_present(void)
{
    video_canvas_t *c = vb_active_canvas();
    draw_buffer_t *db;
    uint8_t *base;
    unsigned int pitch, ox, oy;
    int row, col, line, bit;

    if (c == NULL || c->draw_buffer == NULL || c->draw_buffer->draw_buffer == NULL || c->geometry == NULL) {
        return;
    }
    db = c->draw_buffer;
    pitch = db->draw_buffer_pitch;
    memset(db->draw_buffer, VBUI_BORDER, (size_t)pitch * db->draw_buffer_height);
    ox = c->geometry->gfx_position.x + c->geometry->extra_offscreen_border_left;
    oy = c->geometry->gfx_position.y;
    if (ox + VBUI_COLS * 8 > db->draw_buffer_width || oy + VBUI_ROWS * 8 > db->draw_buffer_height) {
        return;
    }
    base = db->draw_buffer + (size_t)oy * pitch + ox;
    for (row = 0; row < VBUI_ROWS; row++) {
        for (col = 0; col < VBUI_COLS; col++) {
            uint8_t sc = vbui_scr[row][col];
            uint8_t fg = vbui_colr[row][col];
            const uint8_t *glyph = &mem_chargen_rom[0x800 + (sc & 0x7f) * 8];
            uint8_t inv = (sc & 0x80) ? 0xff : 0x00;
            for (line = 0; line < 8; line++) {
                uint8_t bits = glyph[line] ^ inv;
                uint8_t *p = base + (size_t)(row * 8 + line) * pitch + (size_t)col * 8;
                for (bit = 0; bit < 8; bit++) {
                    p[bit] = (bits & (0x80 >> bit)) ? fg : VBUI_BG;
                }
            }
        }
    }
    video_canvas_refresh_all(c);
}
