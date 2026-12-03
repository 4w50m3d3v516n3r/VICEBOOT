/*
 * vbui_shim.h - included before every file of libvbui.a (ADR 0019).
 *
 * VICE's SDL menu definitions get these declarations through SDL's headers
 * and the SDL UI's ui.h; with the headless UI they come from here.
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */
#ifndef VBUI_SHIM_H
#define VBUI_SHIM_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "uiapi.h"
#include "uimenu.h"

struct video_canvas_s;
extern struct video_canvas_s *sdl_active_canvas;
extern int sdl_menu_state;
extern int sdl_pause_state;
/* SDL ui.c; vbui_main.c: VICE ends (on VICEBOOT the supervisor starts it again) */
void ui_sdl_quit(void);
/* SDL videoarch.h: window size limits, used by menu_video.c's host window
 * settings (not shown on VICEBOOT, but the file must compile unchanged). */
#ifndef SDL_LIMIT_MODE_OFF
#define SDL_LIMIT_MODE_OFF   0
#define SDL_LIMIT_MODE_MAX   1
#define SDL_LIMIT_MODE_FIXED 2
#endif
/* SDL videoarch.h; vbui_main.c: C128 VIC-II/VDC window switch (no-op). */
void sdl_video_canvas_switch(int index);

#endif
