/**
 * \file video.c
 * \brief VICEBOOT video output (replaces the headless UI's video.c)
 *
 * The emulator core draws into its palette-indexed draw buffer; on every
 * refresh the changed area is rendered into a 32-bit 0x00RRGGBB frame with
 * VICE's own renderer (palette, colour encoding) and the frame is handed to
 * the kernel (/dev/vbvideo), which scales it to the screen (ADR 0014, 0018).
 *
 * Based on the headless UI's video.c by Marco van den Heuvel and Michael C.
 * Martin. VICEBOOT changes: Phase 9.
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
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <time.h>
#include <unistd.h>

#include "cmdline.h"
#include "lib.h"
#include "log.h"
#include "machine.h"
#include "palette.h"
#include "resources.h"
#include "video.h"
#include "viewport.h"
#include "mem.h"
#include "maincpu.h"
#include "vsync.h"
#include "videoarch.h"
#include "viceboot.h"
#include "vbui/vbui.h"

static int vb_video_fd = -1;
static uint32_t *vb_frame;
static unsigned int vb_w, vb_h;
/* VICEBOOT resources: pixel aspect correction, scanlines, fast cold start. */
static int vb_aspect, vb_scanlines, vb_fastboot;
/* Fast cold start: warp from power-on until READY (or FASTBOOT_MAX_FRAMES),
 * only if warp wasn't on already. The C64's RAM test and BASIC start take
 * 2.3 s of C64 time with nothing to see; afterwards the screen is the same. */
#define FASTBOOT_MAX_CYCLES (3 * 985248)
static int vb_fastboot_active;
/* Frames presented (the first one is logged). */
static unsigned long vb_frames;

/* Tests: with VICEBOOT_LASTFRAME=<file>, the last rendered frame is written
 * there by video_shutdown() ("VBFRAME1", width, height as 32-bit little endian, then
 * 0x00RRGGBB pixels). The same binary does the same on Linux, so the two
 * files can be compared byte for byte (ADR 0018). */
static void vb_dump_last_frame(void)
{
    const char *path = getenv("VICEBOOT_LASTFRAME");
    FILE *f;
    uint32_t hdr[2];

    if (path == NULL || vb_frame == NULL) {
        return;
    }
    f = fopen(path, "wb");
    if (f == NULL) {
        return;
    }
    hdr[0] = vb_w;
    hdr[1] = vb_h;
    fwrite("VBFRAME1", 1, 8, f);
    fwrite(hdr, sizeof hdr, 1, f);
    fwrite(vb_frame, sizeof(uint32_t), (size_t)vb_w * vb_h, f);
    fclose(f);
}

/* The SDK's animations (ADR 0080, D3): with VICEBOOT_FRAMES=<file>, the frames
 * from cycle VICEBOOT_FRAMES_FROM on, every VICEBOOT_FRAMES_EVERY-th (default 1),
 * VICEBOOT_FRAMES_COUNT of them (default 50), are appended to <file>: each
 * "VBFRAME2", width and height (32-bit), the cycle (64-bit), little endian, then
 * 0x00RRGGBB pixels. The cycles show whether a frame was left out. */
static FILE *vb_rec;
static int vb_rec_state;  /* 0 not asked yet, 1 recording, 2 off or done */
static unsigned long long vb_rec_from;
static unsigned long vb_rec_every = 1, vb_rec_left = 50, vb_rec_seen;

static void vb_record_frame(void)
{
    const char *path, *v;
    uint32_t hdr[2];
    uint64_t clk;

    if (vb_rec_state == 0) {
        vb_rec_state = 2;
        path = getenv("VICEBOOT_FRAMES");
        if (path == NULL) {
            return;
        }
        if ((v = getenv("VICEBOOT_FRAMES_FROM")) != NULL) {
            vb_rec_from = strtoull(v, NULL, 10);
        }
        if ((v = getenv("VICEBOOT_FRAMES_EVERY")) != NULL && strtoul(v, NULL, 10) > 0) {
            vb_rec_every = strtoul(v, NULL, 10);
        }
        if ((v = getenv("VICEBOOT_FRAMES_COUNT")) != NULL) {
            vb_rec_left = strtoul(v, NULL, 10);
        }
        vb_rec = fopen(path, "wb");
        if (vb_rec == NULL) {
            return;
        }
        vb_rec_state = 1;
    }
    if (vb_rec_state != 1 || (unsigned long long)maincpu_clk < vb_rec_from) {
        return;
    }
    if (vb_rec_seen++ % vb_rec_every != 0) {
        return;
    }
    hdr[0] = vb_w;
    hdr[1] = vb_h;
    clk = (uint64_t)maincpu_clk;
    fwrite("VBFRAME2", 1, 8, vb_rec);
    fwrite(hdr, sizeof hdr, 1, vb_rec);
    fwrite(&clk, sizeof clk, 1, vb_rec);
    fwrite(vb_frame, sizeof(uint32_t), (size_t)vb_w * vb_h, vb_rec);
    if (--vb_rec_left == 0) {
        fclose(vb_rec);
        vb_rec = NULL;
        vb_rec_state = 2;
    }
}

/* ADR 0034: a PC without a network card. The kernel says whether there is
 * one (VB_IOC_NET_STATE); without one, a short notice shows in the bottom
 * border for the first seconds, outside the menu. It is drawn into the frame
 * only for the present ioctl and taken out again right after, so VICE's own
 * frame (and the frame dumps the tests compare with Linux) stay unchanged. */
#define NOTICE_SECONDS 10
extern uint8_t mem_chargen_rom[];
static int vb_netstate = -2;  /* -2 not asked yet, -1 not on VICEBOOT */
static long long vb_notice_until;
static uint32_t *vb_notice_saved;
static size_t vb_notice_saved_size;
static unsigned int vb_notice_x, vb_notice_y, vb_notice_w, vb_notice_h;

int vb_net_state(void)
{
    int fd;

    if (vb_netstate == -2) {
        fd = open(VB_DEV_VIDEO, O_RDWR);
        vb_netstate = fd < 0 ? -1 : ioctl(fd, VB_IOC_NET_STATE, 0UL);
        if (fd >= 0) {
            close(fd);
        }
        if (vb_netstate < 0 || vb_netstate > VB_NET_PRESENT) {
            vb_netstate = -1;
        }
    }
    return vb_netstate;
}

static long long vb_now_ms(void)
{
    struct timespec ts;

    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static uint32_t vb_palette_rgb(video_canvas_t *canvas, unsigned int n, uint32_t fallback)
{
    const palette_t *pal = canvas->palette;

    if (pal == NULL || pal->entries == NULL || n >= pal->num_entries) {
        return fallback;
    }
    return (uint32_t)pal->entries[n].red << 16 | (uint32_t)pal->entries[n].green << 8 | pal->entries[n].blue;
}

/* Draws the notice into vb_frame, saving what it covers; 1 if drawn. */
static int vb_notice_draw(video_canvas_t *canvas)
{
    static const char *const lines[2] = {
        "No network card detected:",
        "WiC64, RS232/TCP, monitors won't work.",
    };
    unsigned int sx, sy, cols, row, col, line, bit, i, j;
    uint32_t fg[2], bg;
    long long now;

    if (vb_net_state() != VB_NET_NONE && vb_net_state() != VB_NET_OFF) {
        return 0;
    }
    now = vb_now_ms();
    if (vb_notice_until == 0) {
        vb_notice_until = now + NOTICE_SECONDS * 1000;
        log_message(LOG_DEFAULT, "VICEBOOT: %s: WiC64, RS232 over TCP and the network monitors can't reach anything (notice shown for %d s)",
                    vb_net_state() == VB_NET_NONE ? "no network card detected" : "network switched off", NOTICE_SECONDS);
    }
    if (now >= vb_notice_until || vbui_is_open()) {
        return 0;
    }
    sx = canvas->videoconfig->scalex ? canvas->videoconfig->scalex : 1;
    sy = canvas->videoconfig->scaley ? canvas->videoconfig->scaley : 1;
    cols = 0;
    for (i = 0; i < 2; i++) {
        if (strlen(lines[i]) > cols) {
            cols = (unsigned int)strlen(lines[i]);
        }
    }
    /* one character of space around the text */
    vb_notice_w = (cols + 2) * 8 * sx;
    vb_notice_h = (2 * 8 + 8) * sy;
    if (vb_notice_w > vb_w || vb_notice_h + 4 * sy > vb_h) {
        return 0;
    }
    vb_notice_x = (vb_w - vb_notice_w) / 2;
    vb_notice_y = vb_h - vb_notice_h - 4 * sy;
    if ((size_t)vb_notice_w * vb_notice_h > vb_notice_saved_size) {
        vb_notice_saved_size = (size_t)vb_notice_w * vb_notice_h;
        vb_notice_saved = lib_realloc(vb_notice_saved, vb_notice_saved_size * sizeof(uint32_t));
    }
    bg = vb_palette_rgb(canvas, 0, 0x000000);         /* black */
    fg[0] = vb_palette_rgb(canvas, 7, 0xffff55);      /* yellow */
    fg[1] = vb_palette_rgb(canvas, 1, 0xffffff);      /* white */
    for (j = 0; j < vb_notice_h; j++) {
        uint32_t *p = vb_frame + (size_t)(vb_notice_y + j) * vb_w + vb_notice_x;
        memcpy(vb_notice_saved + (size_t)j * vb_notice_w, p, vb_notice_w * sizeof(uint32_t));
        for (i = 0; i < vb_notice_w; i++) {
            p[i] = bg;
        }
    }
    for (row = 0; row < 2; row++) {
        unsigned int len = (unsigned int)strlen(lines[row]);
        unsigned int x0 = vb_notice_x + ((cols - len) / 2 + 1) * 8 * sx;
        unsigned int y0 = vb_notice_y + (4 + row * 8) * sy;
        for (col = 0; col < len; col++) {
            const uint8_t *glyph = &mem_chargen_rom[0x800 + (vbui_ascii_to_sc((unsigned char)lines[row][col]) & 0x7f) * 8];
            for (line = 0; line < 8 * sy; line++) {
                uint32_t *p = vb_frame + (size_t)(y0 + line) * vb_w + x0 + col * 8 * sx;
                uint8_t bits = glyph[line / sy];
                for (bit = 0; bit < 8 * sx; bit++) {
                    if (bits & (0x80 >> (bit / sx))) {
                        p[bit] = fg[row];
                    }
                }
            }
        }
    }
    return 1;
}

static void vb_notice_restore(void)
{
    unsigned int j;

    for (j = 0; j < vb_notice_h; j++) {
        memcpy(vb_frame + (size_t)(vb_notice_y + j) * vb_w + vb_notice_x,
               vb_notice_saved + (size_t)j * vb_notice_w, vb_notice_w * sizeof(uint32_t));
    }
}

/* READY detection (boot time, boot tests): BASIC's prompt in the default
 * screen memory at $0400, as screen codes, at the start of a row. */
static int vb_ready_seen;
static unsigned long vb_ready_at;
static video_canvas_t *vb_canvas;

/* The canvas VICE draws the C64 screen into (the settings menu draws there too). */
video_canvas_t *vb_active_canvas(void)
{
    return vb_canvas;
}

/* Frames shown since READY appeared (0 before). */
unsigned long vb_frames_since_ready(void)
{
    return vb_ready_seen ? vb_frames - vb_ready_at : 0;
}

static int vb_screen_shows_ready(void)
{
    static const uint8_t ready[6] = { 0x12, 0x05, 0x01, 0x04, 0x19, 0x2e }; /* "READY." */
    int row, i;

    if (machine_class != VICE_MACHINE_C64SC && machine_class != VICE_MACHINE_C64) {
        return 0;
    }
    for (row = 0; row < 25; row++) {
        for (i = 0; i < 6; i++) {
            if (mem_bank_peek(0, (uint16_t)(0x0400 + row * 40 + i), NULL) != ready[i]) {
                break;
            }
        }
        if (i == 6) {
            return 1;
        }
    }
    return 0;
}

static int set_aspect(int v, void *param)
{
    vb_aspect = v ? 1 : 0;
    return 0;
}

static int set_scanlines(int v, void *param)
{
    vb_scanlines = v ? 1 : 0;
    return 0;
}

static int set_fastboot(int v, void *param)
{
    vb_fastboot = v ? 1 : 0;
    return 0;
}

/* Called by vsyncarch_presync() on its first call: the frame loop runs, and
 * vsync_init() has applied the start-up warp setting (-warp) by then. (At the
 * first frame it hasn't: it would switch warp off again.) */
void vb_fastboot_start(void)
{
    if (vb_fastboot && !vb_ready_seen && !vsync_get_warp_mode()) {
        vb_fastboot_active = 1;
        vsync_set_warp_mode(1);
        log_message(LOG_DEFAULT, "VICEBOOT: fast cold start: warp until READY");
    }
}

static void vb_fastboot_end(const char *why)
{
    if (vb_fastboot_active) {
        vb_fastboot_active = 0;
        vsync_set_warp_mode(0);
        log_message(LOG_DEFAULT, "VICEBOOT: fast cold start ended (%s) at frame %lu", why, vb_frames);
    }
}

static const cmdline_option_t cmdline_options[] =
{
    { "-vbaspect", SET_RESOURCE, CMDLINE_ATTRIB_NONE, NULL, NULL, "VicebootAspect", (void *)1, NULL, "Correct the C64 pixel aspect" },
    { "-vbscanlines", SET_RESOURCE, CMDLINE_ATTRIB_NONE, NULL, NULL, "VicebootScanlines", (void *)1, NULL, "Scanlines" },
    { "-vbfastboot", SET_RESOURCE, CMDLINE_ATTRIB_NONE, NULL, NULL, "VicebootFastBoot", (void *)1, NULL, "Warp from power-on until READY" },
    { "+vbfastboot", SET_RESOURCE, CMDLINE_ATTRIB_NONE, NULL, NULL, "VicebootFastBoot", (void *)0, NULL, "Real-time cold start" },
    CMDLINE_LIST_END
};

static const resource_int_t resources_int[] =
{
    { "VicebootAspect", 0, RES_EVENT_NO, NULL, &vb_aspect, set_aspect, NULL },
    { "VicebootScanlines", 0, RES_EVENT_NO, NULL, &vb_scanlines, set_scanlines, NULL },
    { "VicebootFastBoot", 1, RES_EVENT_NO, NULL, &vb_fastboot, set_fastboot, NULL },
    RESOURCE_INT_LIST_END
};

int video_arch_get_active_chip(void)
{
    return VIDEO_CHIP_VICII;
}

void video_arch_canvas_init(struct video_canvas_s *canvas)
{
}

int video_arch_cmdline_options_init(void)
{
    if (machine_class != VICE_MACHINE_VSID) {
        return cmdline_register_options(cmdline_options);
    }
    return 0;
}

int video_arch_resources_init(void)
{
    if (machine_class != VICE_MACHINE_VSID) {
        return resources_register_int(resources_int);
    }
    return 0;
}

void video_arch_resources_shutdown(void)
{
}

char video_canvas_can_resize(video_canvas_t *canvas)
{
    return 1;
}

/* (Re)allocate the frame for the draw buffer's current size. */
static void vb_frame_fit(video_canvas_t *canvas)
{
    unsigned int w, h;

    if (canvas->draw_buffer == NULL) {
        return;
    }
    w = canvas->draw_buffer->canvas_physical_width;
    h = canvas->draw_buffer->canvas_physical_height;
    if (w == vb_w && h == vb_h && vb_frame != NULL) {
        return;
    }
    lib_free(vb_frame);
    vb_frame = lib_calloc((size_t)w * h, sizeof(uint32_t));
    vb_w = w;
    vb_h = h;
    log_message(LOG_DEFAULT, "VICEBOOT: frame %ux%u", w, h);
}

video_canvas_t *video_canvas_create(video_canvas_t *canvas,
                                    unsigned int *width, unsigned int *height,
                                    int mapped)
{
    if (vb_video_fd < 0) {
        vb_video_fd = open(VB_DEV_VIDEO, O_RDWR);
        if (vb_video_fd < 0) {
            log_warning(LOG_DEFAULT, "VICEBOOT: %s not available: no picture", VB_DEV_VIDEO);
        }
    }
    canvas->created = 1;
    vb_canvas = canvas;
    vb_frame_fit(canvas);
    return canvas;
}

void video_canvas_destroy(struct video_canvas_s *canvas)
{
}

void video_canvas_refresh(struct video_canvas_s *canvas,
                          unsigned int xs, unsigned int ys,
                          unsigned int xi, unsigned int yi,
                          unsigned int w, unsigned int h)
{
    struct vb_present p;
    int notice;

    if (canvas == NULL || canvas->draw_buffer == NULL || canvas->videoconfig == NULL) {
        return;
    }
    vb_frame_fit(canvas);
    if (vb_frame == NULL) {
        return;
    }
    /* The core passes the area in emulated pixels; the frame may be scaled. */
    xi *= canvas->videoconfig->scalex;
    w *= canvas->videoconfig->scalex;
    yi *= canvas->videoconfig->scaley;
    h *= canvas->videoconfig->scaley;
    if (xi >= vb_w || yi >= vb_h) {
        return;
    }
    if (xi + w > vb_w) {
        w = vb_w - xi;
    }
    if (yi + h > vb_h) {
        h = vb_h - yi;
    }
    video_canvas_render(canvas, (uint8_t *)vb_frame, (int)w, (int)h, (int)xs, (int)ys, (int)xi, (int)yi, (int)(vb_w * 4));
    /* Everything below runs the same with and without /dev/vbvideo (Linux
     * reference runs must take the same path); only the ioctls are skipped. */
    if (vb_video_fd >= 0) {
        p.pixels = (uint64_t)(uintptr_t)vb_frame;
        p.width = vb_w;
        p.height = vb_h;
        p.pitch = vb_w * 4;
        p.flags = (vb_aspect ? VB_PRESENT_ASPECT : 0) | (vb_scanlines ? VB_PRESENT_SCANLINES : 0);
        if (canvas->geometry != NULL && canvas->geometry->pixel_aspect_ratio < 0.8f) {
            p.flags |= VB_PRESENT_NTSC;
        }
        notice = vb_notice_draw(canvas);
        ioctl(vb_video_fd, VB_IOC_PRESENT, &p);
        if (notice) {
            vb_notice_restore();
        }
    }
    if (vb_frames++ == 0) {
        log_message(LOG_DEFAULT, "VICEBOOT: first frame (%ux%u)", vb_w, vb_h);
    }
    vb_record_frame();
    if (!vb_ready_seen && vb_screen_shows_ready()) {
        vb_ready_seen = 1;
        vb_ready_at = vb_frames;
        vb_fastboot_end("READY");
        log_message(LOG_DEFAULT, "VICEBOOT: READY on screen at frame %lu", vb_frames);
        if (vb_video_fd >= 0) {
            ioctl(vb_video_fd, VB_IOC_READY, (unsigned long)vb_frames);
        }
    }
    if (vb_fastboot_active && maincpu_clk >= FASTBOOT_MAX_CYCLES) {
        vb_fastboot_end("no READY, e.g. a cartridge");
    }
}

void video_canvas_resize(struct video_canvas_s *canvas, char resize_canvas)
{
    vb_frame_fit(canvas);
}

int video_canvas_set_palette(struct video_canvas_s *canvas, struct palette_s *palette)
{
    unsigned int i;
    video_render_color_tables_t *color_tables;

    if (palette == NULL) {
        return 0;
    }
    canvas->palette = palette;
    if (canvas->videoconfig == NULL) {
        return 0;
    }
    color_tables = &canvas->videoconfig->color_tables;
    for (i = 0; i < palette->num_entries; i++) {
        uint32_t col = ((uint32_t)palette->entries[i].red << 16) | ((uint32_t)palette->entries[i].green << 8) | palette->entries[i].blue;
        video_render_setphysicalcolor(canvas->videoconfig, (int)i, col, 32);
    }
    for (i = 0; i < 256; i++) {
        video_render_setrawrgb(color_tables, i, (uint32_t)i << 16, (uint32_t)i << 8, (uint32_t)i);
    }
    video_render_initraw(canvas->videoconfig);
    return 0;
}

int video_init(void)
{
    return 0;
}

void video_shutdown(void)
{
    vb_dump_last_frame();
    if (vb_video_fd >= 0) {
        close(vb_video_fd);
        vb_video_fd = -1;
    }
    lib_free(vb_frame);
    vb_frame = NULL;
}
