/*
 * vbui.h - VICEBOOT settings UI: a C64 text screen engine for VICE's SDL
 * menu definitions (Phase 10, ADR 0019).
 *
 * The UI keeps a 40x25 screen like the C64's screen and colour RAM (screen
 * codes of the lower-case character set, colours 0-15). vbui_present() draws
 * it with the glyphs of the CHARGEN ROM VICE has loaded into VICE's draw
 * buffer and shows it through the normal render path.
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */
#ifndef VBUI_H
#define VBUI_H

#include <stdint.h>

#define VBUI_COLS 40
#define VBUI_ROWS 25

/* C64 colours */
enum {
    C_BLACK, C_WHITE, C_RED, C_CYAN, C_PURPLE, C_GREEN, C_BLUE, C_YELLOW,
    C_ORANGE, C_BROWN, C_LRED, C_DGREY, C_GREY, C_LGREEN, C_LBLUE, C_LGREY
};

/* The look (one place to change it). */
#define VBUI_BORDER   C_LBLUE   /* border and the area outside the text screen */
#define VBUI_BG       C_BLUE    /* text screen background */
#define VBUI_TEXT     C_LBLUE   /* menu items */
#define VBUI_FRAME    C_LBLUE   /* PETSCII frame */
#define VBUI_TITLE    C_WHITE   /* screen title, frame caption */
#define VBUI_VALUE    C_YELLOW  /* current values */
#define VBUI_CURSOR   C_WHITE   /* reverse selection bar */
#define VBUI_HEADER   C_CYAN    /* section headers inside a menu */
#define VBUI_DIM      C_GREY    /* not available / help line */
#define VBUI_TICK     C_WHITE   /* check mark */

/* Screen codes (lower-case set) used for drawing. */
#define SC_HLINE   0x40
#define SC_VLINE   0x5d
#define SC_TL      0x70
#define SC_TR      0x6e
#define SC_BL      0x6d
#define SC_BR      0x7d
#define SC_TEE_L   0x6b  /* |- */
#define SC_TEE_R   0x73  /* -| */
#define SC_CHECK   0x7a  /* check mark (lower-case set only) */
#define SC_BLOCK   0xa0  /* reverse space */
#define SC_HALF    0x61  /* left half block */
#define SC_CHECKER 0x66
#define SC_UP      0x1e  /* up arrow */
#define SC_SPACE   0x20

/* Screen */
extern uint8_t vbui_scr[VBUI_ROWS][VBUI_COLS];
extern uint8_t vbui_colr[VBUI_ROWS][VBUI_COLS];
uint8_t vbui_ascii_to_sc(unsigned char c);
void vbui_cls(void);
void vbui_put(int x, int y, uint8_t sc, uint8_t color);
/* Prints ASCII (and VICE's UIFONT control characters) at x,y, at most `max`
 * characters (-1: to the right edge); returns the number printed. */
int vbui_print(int x, int y, const char *s, uint8_t color, int max);
int vbui_print_rev(int x, int y, const char *s, uint8_t color, int max);
void vbui_fill(int x, int y, int w, uint8_t sc, uint8_t color);
void vbui_reverse(int x, int y, int w, uint8_t color);
void vbui_box(int x, int y, int w, int h, uint8_t color, const char *caption);
/* The standard page: title line, frame with caption, help line. Items go
 * into rows VBUI_ITEM_Y .. VBUI_ITEM_Y + VBUI_ITEM_ROWS - 1, columns 1..38;
 * the help line is the last screen row. */
#define VBUI_ITEM_Y    3
#define VBUI_ITEM_ROWS 20
void vbui_page(const char *caption, const char *help);
void vbui_present(void);

/* Input */
typedef enum {
    VBK_NONE = 0, VBK_UP, VBK_DOWN, VBK_LEFT, VBK_RIGHT, VBK_SELECT, VBK_BACK,
    VBK_EXIT, VBK_PGUP, VBK_PGDN, VBK_HOME, VBK_END, VBK_CHAR, VBK_DEL, VBK_HELP
} vbui_key_kind_t;

typedef struct {
    vbui_key_kind_t kind;
    unsigned int ch;     /* VBK_CHAR: the character (Latin-1) */
    int raw_usage;       /* the HID usage of a key, -1 otherwise */
} vbui_key_t;

void vbui_input_open(void);   /* menu opens: UI input mode */
void vbui_input_close(void);  /* back to C64 mode */
/* Waits for the next key (keyboard, joystick, mouse), with auto-repeat. */
vbui_key_t vbui_wait_key(void);
/* Like vbui_wait_key but returns VBK_NONE after `ms` milliseconds. */
vbui_key_t vbui_wait_key_ms(int ms);
/* Test script (-vbuiscript): keys replayed instead of real input. */
int vbui_script_active(void);
void vbui_script_set(const char *s);

/* Engine */
void vbui_init(void);
void vbui_open_menu(void);           /* from the frame loop: opens at the next instruction */
struct ui_menu_entry_s;
void vbui_open_item(const struct ui_menu_entry_s *item); /* the same for one entry: what it shows, then back */
int vbui_floppy_key(void);           /* the key (HID usage) that says "a new floppy is in the real drive" */
void vbui_floppy_changed(void);      /* what that key does */
int vbui_is_open(void);
void vbui_frame_hook(int ready_frame); /* every frame: script start */
void vbui_mark_changed(void);
void vbui_apply_kernel_settings(void);
int vbui_save_settings(void);
extern int vbui_autosave;  /* resource VicebootAutoSave */
int vbui_resources_init(void);
int vbui_cmdline_options_init(void);
char *vhk_hotkey_label(uint32_t vice_keysym, uint32_t vice_modmask);

/* Kernel interface helpers (vbui_main.c) */
/* malloc'd, 0-terminated copy of the kernel log (its start and the newest
 * part, kernel serial.rs HISTORY_MAX = 96 KiB + marker); length or -1. */
#define VBUI_KLOG_MAX (128 * 1024)
int vbui_klog(char **text);

/* vsyncarch.c / video.c of the overlay */
void vb_input_flush(void);
int vb_input_fd(void);
struct video_canvas_s *vb_active_canvas(void);
unsigned long vb_frames_since_ready(void);

#endif
