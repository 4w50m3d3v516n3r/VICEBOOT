/*
 * vbui_main.c - VICEBOOT settings UI: the top-level menu, VICEBOOT's own
 * sections, settings persistence and the kernel interface (Phase 10,
 * ADR 0019).
 *
 * The top level follows SPEC §5 Phase 10. Each section opens VICE's own SDL
 * menu definitions where VICE has them (drives, cartridges, user port, SID,
 * sound output, machine model, reset, speed, snapshots); keyboard mapping,
 * gamepad ports, display, network, system info and the log viewers are
 * VICEBOOT's, written as the same ui_menu_entry_t tables.
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */

#include "vice.h"

#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <unistd.h>

#include "archdep.h"
#include "attach.h"
#include "c64iec.h"
#include "cmdline.h"
#include "lib.h"
#include "log.h"
#include "machine.h"
#include "resources.h"
#include "sound.h"
#include "tapeport.h"
#include "uiactions.h"
#include "util.h"

#include "menu_c64_expansions.h"
#include "menu_c64cart.h"
#include "menu_c64model.h"
#include "menu_common.h"
#include "menu_drive.h"
#include "menu_jam.h"
#include "menu_joyport.h"
#include "menu_printer.h"
#include "menu_ram.h"
#include "menu_rom.h"
#include "menu_reset.h"
#include "menu_rs232.h"
#include "menu_screenshot.h"
#include "menu_sid.h"
#include "menu_snapshot.h"
#include "menu_sound.h"
#include "menu_speed.h"
#include "menu_tape.h"
#include "menu_video.h"
#include "menu_userport.h"
#include "uifilereq.h"
#include "uimenu.h"
#include "uimsgbox.h"

#include "actions-cartridge.h"
#include "actions-drive.h"
#include "actions-machine.h"
#include "actions-snapshot.h"
#include "actions-speed.h"
#include "actions-tape.h"

#include "viceboot.h"
#include "vbui.h"

/* ------------------------------------------------------------------ */
/* VICEBOOT resources                                                  */

int vbui_menu_key_usage = 0x45;  /* F12 */
static int vb_keymap, vb_layout, vb_padswap;
int vbui_autosave = 1;

void vbui_apply_kernel_settings(void)
{
    int fd = vb_input_fd();

    if (fd < 0) {
        return;
    }
    ioctl(fd, VB_IOC_KEYMAP, (unsigned long)(vb_keymap | (vb_layout << 8)));
    ioctl(fd, VB_IOC_JOYMAP, (unsigned long)vb_padswap);
}

static int set_keymap(int v, void *param)
{
    vb_keymap = v ? VB_KEYMAP_SYMBOLIC : VB_KEYMAP_POSITIONAL;
    vbui_apply_kernel_settings();
    return 0;
}

static int set_layout(int v, void *param)
{
    vb_layout = v == VB_LAYOUT_GERMAN ? VB_LAYOUT_GERMAN : VB_LAYOUT_US;
    vbui_apply_kernel_settings();
    return 0;
}

static int set_padswap(int v, void *param)
{
    vb_padswap = v ? 1 : 0;
    vbui_apply_kernel_settings();
    return 0;
}

static int set_menukey(int v, void *param)
{
    /* F1..F12, PrintScreen, ScrollLock, Pause, the Menu key */
    if (!((v >= 0x3a && v <= 0x45) || (v >= 0x46 && v <= 0x48) || v == 0x65)) {
        return -1;
    }
    vbui_menu_key_usage = v;
    return 0;
}

static int set_autosave(int v, void *param)
{
    vbui_autosave = v ? 1 : 0;
    return 0;
}

/* Sound card settings (ADR 0023): codec output volume, mute and output jack,
 * applied by the kernel's HD Audio driver on the codec's amplifiers and pins.
 * Without a sound card the kernel ignores them. */
static int vb_audio_volume = 100, vb_audio_mute, vb_audio_output;

static int vb_audio_ctl(unsigned long req, unsigned long arg)
{
    int fd = open(VB_DEV_AUDIO, O_WRONLY), r;

    if (fd < 0) {
        return -1;
    }
    r = ioctl(fd, req, arg);
    close(fd);
    return r;
}

static int set_audio_volume(int v, void *param)
{
    if (v < 0 || v > 100) {
        return -1;
    }
    vb_audio_volume = v;
    vb_audio_ctl(VB_IOC_AUDIO_VOLUME, (unsigned long)v);
    return 0;
}

static int set_audio_mute(int v, void *param)
{
    vb_audio_mute = v ? 1 : 0;
    vb_audio_ctl(VB_IOC_AUDIO_MUTE, (unsigned long)vb_audio_mute);
    return 0;
}

/* 0 = every output, else codec address << 8 | pin (VB_IOC_AUDIO_OUTPUT_INFO).
 * A value saved on another PC is kept; the kernel then plays on every output. */
static int set_audio_output(int v, void *param)
{
    if (v < 0 || v > 0xFFFF) {
        return -1;
    }
    vb_audio_output = v;
    vb_audio_ctl(VB_IOC_AUDIO_OUTPUT, (unsigned long)v);
    return 0;
}

static const resource_int_t resources_int[] = {
    { "VicebootKeymap", 0, RES_EVENT_NO, NULL, &vb_keymap, set_keymap, NULL },
    { "VicebootKeyLayout", 0, RES_EVENT_NO, NULL, &vb_layout, set_layout, NULL },
    { "VicebootPadSwap", 0, RES_EVENT_NO, NULL, &vb_padswap, set_padswap, NULL },
    { "VicebootMenuKey", 0x45, RES_EVENT_NO, NULL, &vbui_menu_key_usage, set_menukey, NULL },
    { "VicebootAutoSave", 1, RES_EVENT_NO, NULL, &vbui_autosave, set_autosave, NULL },
    { "VicebootAudioVolume", 100, RES_EVENT_NO, NULL, &vb_audio_volume, set_audio_volume, NULL },
    { "VicebootAudioMute", 0, RES_EVENT_NO, NULL, &vb_audio_mute, set_audio_mute, NULL },
    { "VicebootAudioOutput", 0, RES_EVENT_NO, NULL, &vb_audio_output, set_audio_output, NULL },
    RESOURCE_INT_LIST_END
};

static int set_script(const char *value, void *extra_param)
{
    vbui_script_set(value);
    return 0;
}

static const cmdline_option_t cmdline_options[] = {
    { "-vbuiscript", CALL_FUNCTION, CMDLINE_ATTRIB_NEED_ARGS, set_script, NULL, NULL, NULL,
      "<keys>", "Tests: open the settings menu after READY and replay keys (ADR 0019)" },
    CMDLINE_LIST_END
};

int vbui_resources_init(void)
{
    return resources_register_int(resources_int);
}

int vbui_cmdline_options_init(void)
{
    return cmdline_register_options(cmdline_options);
}

/* ------------------------------------------------------------------ */
/* Persistence: VICE's resource file, written to a temporary file and  */
/* renamed over the old one (atomic on VICEBOOT's FAT32, ADR 0013).    */

/* Where the settings go and whether that survives a power-off: on VICEBOOT
 * /config is the boot volume's folder (fat32) or, without a writable boot
 * volume (ISO, read-only stick), RAM (memfs); the kernel logs which. */
static int config_in_ram(void)
{
    char *log, *p;
    int n = vbui_klog(&log), ram = 0;

    if (n < 0) {
        return 0;
    }
    log[n] = 0;
    p = strstr(log, "fs.mount: /config ");
    if (p != NULL && strncmp(p + strlen("fs.mount: /config "), "memfs", 5) == 0) {
        ram = 1;
    }
    lib_free(log);
    return ram;
}

/* Returns 0 when saved; then "settings saved" is in the log. */
int vbui_save_settings(void)
{
    char *name = archdep_default_resource_file_name();
    char *tmp, *slash;
    int r = -1;

    if (name == NULL) {
        return -1;
    }
    slash = strrchr(name, '/');
    if (slash != NULL) {
        *slash = 0;
        archdep_mkdir(name, 0755);  /* may exist already */
        *slash = '/';
    }
    tmp = util_concat(name, ".tmp", NULL);
    if (resources_save(tmp) < 0) {
        log_error(LOG_DEFAULT, "VICEBOOT: saving the settings to %s failed", tmp);
        unlink(tmp);
    } else if (rename(tmp, name) != 0) {
        log_error(LOG_DEFAULT, "VICEBOOT: rename %s -> %s failed: %s", tmp, name, strerror(errno));
        unlink(tmp);
    } else {
        log_message(LOG_DEFAULT, "VICEBOOT: settings saved to %s", name);
        r = 0;
    }
    lib_free(tmp);
    lib_free(name);
    return r;
}

static UI_MENU_CALLBACK(save_callback)
{
    if (activated) {
        char *name = archdep_default_resource_file_name();
        char *msg;

        if (vbui_save_settings() == 0) {
            msg = util_concat("Saved to ", name != NULL ? name : "?",
                              config_in_ram() ? ". No writable boot drive: kept only until power-off." : ".", NULL);
            message_box("Save settings", msg, MESSAGE_OK);
        } else {
            msg = util_concat("Could not save to ", name != NULL ? name : "?", ". See the VICE log (System info).", NULL);
            message_box("Save settings", msg, MESSAGE_OK);
        }
        lib_free(msg);
        lib_free(name);
    }
    return NULL;
}

static UI_MENU_CALLBACK(load_callback)
{
    if (activated) {
        if (message_box("Load saved settings", "Replace the current settings with the saved ones?", MESSAGE_YESNO) == 0) {
            int r = resources_load(NULL);
            if (r < 0) {
                message_box("Load saved settings",
                            r == RESERR_FILE_NOT_FOUND ? "No saved settings yet." : "The settings file has errors. See the VICE log.",
                            MESSAGE_OK);
            }
        }
    }
    return NULL;
}

/* ------------------------------------------------------------------ */
/* Text viewer (system info, logs)                                     */

typedef struct {
    char **lines;
    int n, cap;
} textbuf_t;

static void tb_add(textbuf_t *t, const char *s, size_t len)
{
    const size_t w = VBUI_COLS - 2;

    /* long lines are wrapped, continuation lines indented by one */
    do {
        size_t take = len > w ? w : len;
        char *line;
        if (t->n == t->cap) {
            t->cap = t->cap ? t->cap * 2 : 256;
            t->lines = lib_realloc(t->lines, sizeof(char *) * (size_t)t->cap);
        }
        line = lib_malloc(take + 1);
        memcpy(line, s, take);
        line[take] = 0;
        t->lines[t->n++] = line;
        s += take;
        len -= take;
    } while (len > 0);
}

static void tb_add_text(textbuf_t *t, const char *text, size_t size)
{
    size_t i = 0;

    while (i < size) {
        size_t j = i;
        while (j < size && text[j] != '\n') {
            j++;
        }
        tb_add(t, text + i, (j > i && text[j - 1] == '\r') ? j - i - 1 : j - i);
        i = j + 1;
    }
}

static void tb_free(textbuf_t *t)
{
    int i;

    for (i = 0; i < t->n; i++) {
        lib_free(t->lines[i]);
    }
    lib_free(t->lines);
    t->lines = NULL;
    t->n = t->cap = 0;
}

/* Shows the text; starts at the end if `at_end`. */
static void text_view(const char *title, textbuf_t *t, int at_end)
{
    int top = 0, i;
    const int rows = VBUI_ITEM_ROWS;

    if (at_end && t->n > rows) {
        top = t->n - rows;
    }
    for (;;) {
        vbui_key_t k;

        vbui_page(title, "CRSR/PAGE=Scroll  STOP=Back");
        for (i = 0; i < rows && top + i < t->n; i++) {
            vbui_print(1, VBUI_ITEM_Y + i, t->lines[top + i], VBUI_TEXT, VBUI_COLS - 2);
        }
        /* "there is more": in the frame's lines, as in the menus */
        if (top > 0) {
            vbui_put(VBUI_COLS - 3, VBUI_ITEM_Y - 1, SC_UP, VBUI_TITLE);
        }
        if (top + rows < t->n) {
            vbui_put(VBUI_COLS - 3, VBUI_ITEM_Y + VBUI_ITEM_ROWS, 0x16, VBUI_TITLE);
        }
        vbui_present();
        k = vbui_wait_key();
        switch (k.kind) {
            case VBK_UP: if (top > 0) { top--; } break;
            case VBK_DOWN: if (top + rows < t->n) { top++; } break;
            case VBK_PGUP: top = top > rows ? top - rows : 0; break;
            case VBK_PGDN: top = top + 2 * rows < t->n ? top + rows : (t->n > rows ? t->n - rows : 0); break;
            case VBK_HOME: top = 0; break;
            case VBK_END: top = t->n > rows ? t->n - rows : 0; break;
            case VBK_BACK: case VBK_LEFT: case VBK_DEL: case VBK_SELECT: case VBK_EXIT:
                return;
            default: break;
        }
    }
}

/* The kernel log (malloc'd), or -1 without the kernel device (Linux). */
int vbui_klog(char **text)
{
    int fd = open(VB_DEV_VIDEO, O_RDWR);
    struct vb_buf b;
    int n;

    *text = NULL;
    if (fd < 0) {
        return -1;
    }
    *text = lib_malloc(VBUI_KLOG_MAX);
    b.buf = (uint64_t)(uintptr_t)*text;
    b.len = VBUI_KLOG_MAX - 1;  /* room for the terminating 0 */
    n = ioctl(fd, VB_IOC_KLOG, &b);
    close(fd);
    if (n < 0) {
        lib_free(*text);
        *text = NULL;
    }
    return n;
}

static const char *const sysinfo_keys[] = {
    "boot.firmware:", "cpus:", "memory:", "clock:", "screen:", "video.native:", "ps2:", "usb:",
    "usb.dev:", "hid:", "iec:", "block.dev:", "block.gpt:", "block.part:", "fs.boot-volume:", "fs.drive:", "fs.mount: /config", "fs.mount: /disks", "audio.out:", "audio.codec:", "net.dev:",
    "net.ip:", "net:", NULL
};

static void add_sysinfo(textbuf_t *t)
{
    char *log, *line, *next;
    int n = vbui_klog(&log), i;

    tb_add_text(t, "VICE " VERSION " x64sc on VICEBOOT", strlen("VICE " VERSION " x64sc on VICEBOOT"));
    tb_add_text(t, "", 0);
    if (n < 0) {
        tb_add_text(t, "(not running on VICEBOOT)", strlen("(not running on VICEBOOT)"));
        return;
    }
    log[n] = 0;
    for (line = log; line != NULL && *line; line = next) {
        next = strchr(line, '\n');
        if (next != NULL) {
            *next++ = 0;
        }
        for (i = 0; sysinfo_keys[i] != NULL; i++) {
            if (strncmp(line, sysinfo_keys[i], strlen(sysinfo_keys[i])) == 0) {
                tb_add_text(t, line, strlen(line));
                break;
            }
        }
    }
    lib_free(log);
}

static UI_MENU_CALLBACK(sysinfo_callback)
{
    textbuf_t t = { NULL, 0, 0 };

    if (activated) {
        add_sysinfo(&t);
        text_view("System info", &t, 0);
        tb_free(&t);
    }
    return NULL;
}

static UI_MENU_CALLBACK(kernel_log_callback)
{
    textbuf_t t = { NULL, 0, 0 };
    char *log;
    int n;

    if (activated) {
        n = vbui_klog(&log);
        if (n < 0) {
            tb_add_text(&t, "(not running on VICEBOOT)", strlen("(not running on VICEBOOT)"));
        } else {
            tb_add_text(&t, log, (size_t)n);
            lib_free(log);
        }
        text_view("Kernel log", &t, 1);
        tb_free(&t);
    }
    return NULL;
}

static UI_MENU_CALLBACK(vice_log_callback)
{
    textbuf_t t = { NULL, 0, 0 };
    const char *path = NULL;
    FILE *f;

    if (activated) {
        if (resources_get_string("LogFileName", &path) < 0 || path == NULL || path[0] == 0) {
            path = "/logs/vice.log";
        }
        f = fopen(path, "rb");
        if (f == NULL) {
            tb_add_text(&t, "(no log file)", strlen("(no log file)"));
        } else {
            static char buf[64 * 1024];
            long size;
            size_t got;
            /* the newest 64 KiB */
            fseek(f, 0, SEEK_END);
            size = ftell(f);
            if (size > (long)sizeof buf) {
                fseek(f, size - (long)sizeof buf, SEEK_SET);
            } else {
                fseek(f, 0, SEEK_SET);
            }
            got = fread(buf, 1, sizeof buf, f);
            fclose(f);
            tb_add_text(&t, buf, got);
        }
        text_view("VICE log", &t, 1);
        tb_free(&t);
    }
    return NULL;
}

/* ------------------------------------------------------------------ */
/* VICEBOOT sections                                                   */

UI_MENU_DEFINE_RADIO(VicebootKeymap)
UI_MENU_DEFINE_RADIO(VicebootKeyLayout)
UI_MENU_DEFINE_RADIO(VicebootMenuKey)
UI_MENU_DEFINE_RADIO(VicebootPadSwap)
UI_MENU_DEFINE_TOGGLE(Mouse)
UI_MENU_DEFINE_TOGGLE(VicebootAspect)
UI_MENU_DEFINE_TOGGLE(VicebootScanlines)
UI_MENU_DEFINE_TOGGLE(VicebootFastBoot)
UI_MENU_DEFINE_TOGGLE(VicebootAutoSave)
UI_MENU_DEFINE_RADIO(VICIIBorderMode)
UI_MENU_DEFINE_RADIO(VICIIFilter)
UI_MENU_DEFINE_TOGGLE(VICIIExternalPalette)
UI_MENU_DEFINE_RADIO(VICIIPaletteFile)
UI_MENU_DEFINE_TOGGLE(BinaryMonitorServer)
UI_MENU_DEFINE_STRING(BinaryMonitorServerAddress)
UI_MENU_DEFINE_TOGGLE(MonitorServer)
UI_MENU_DEFINE_STRING(MonitorServerAddress)
UI_MENU_DEFINE_TOGGLE(Sound)
UI_MENU_DEFINE_SLIDER(SoundVolume, 0, 100)
UI_MENU_DEFINE_SLIDER(VicebootAudioVolume, 0, 100)
UI_MENU_DEFINE_TOGGLE(VicebootAudioMute)
UI_MENU_DEFINE_RADIO(VicebootAudioOutput)

#define RADIO(label, res, value) \
    { .string = label, .type = MENU_ENTRY_RESOURCE_RADIO, .callback = radio_##res##_callback, \
      .data = (ui_callback_data_t)(value) }
#define TOGGLE(label, res) \
    { .string = label, .type = MENU_ENTRY_RESOURCE_TOGGLE, .callback = toggle_##res##_callback }
#define SUBMENU(label, menu) \
    { .string = label, .type = MENU_ENTRY_SUBMENU, .callback = submenu_callback, \
      .data = (ui_callback_data_t)(menu) }
#define RADIOMENU(label, menu) \
    { .string = label, .type = MENU_ENTRY_SUBMENU, .callback = submenu_radio_callback, \
      .data = (ui_callback_data_t)(menu) }
#define DIALOG(label, cb) \
    { .string = label, .type = MENU_ENTRY_DIALOG, .callback = cb }

static const ui_menu_entry_t keymap_menu[] = {
    RADIO("Positional (keys where the C64 has them)", VicebootKeymap, VB_KEYMAP_POSITIONAL),
    RADIO("Symbolic (type what the PC key shows)", VicebootKeymap, VB_KEYMAP_SYMBOLIC),
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t layout_menu[] = {
    RADIO("US", VicebootKeyLayout, VB_LAYOUT_US),
    RADIO("German", VicebootKeyLayout, VB_LAYOUT_GERMAN),
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t menukey_menu[] = {
    RADIO("F9", VicebootMenuKey, 0x42),
    RADIO("F10", VicebootMenuKey, 0x43),
    RADIO("F11", VicebootMenuKey, 0x44),
    RADIO("F12", VicebootMenuKey, 0x45),
    RADIO("Scroll Lock", VicebootMenuKey, 0x47),
    RADIO("Pause", VicebootMenuKey, 0x48),
    RADIO("Menu key", VicebootMenuKey, 0x65),
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t keyboard_menu[] = {
    RADIOMENU("Mapping", keymap_menu),
    RADIOMENU("PC keyboard layout", layout_menu),
    RADIOMENU("Settings menu key", menukey_menu),
    SDL_MENU_ITEM_SEPARATOR,
    { .string = "Positional: docs/keymap.md", .type = MENU_ENTRY_TEXT },
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t padport_menu[] = {
    RADIO("Control port 2", VicebootPadSwap, 0),
    RADIO("Control port 1", VicebootPadSwap, 1),
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t joystick_menu[] = {
    RADIOMENU("First gamepad on", padport_menu),
    { .string = "Second gamepad: the other port", .type = MENU_ENTRY_TEXT },
    SDL_MENU_ITEM_SEPARATOR,
    SUBMENU("Control port devices", joyport_menu),
    TOGGLE("PC mouse as C64 mouse", Mouse),
    { .string = "(pick the mouse type above)", .type = MENU_ENTRY_TEXT },
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t border_menu[] = {
    RADIO("Normal", VICIIBorderMode, 0),
    RADIO("Full", VICIIBorderMode, 1),
    RADIO("Debug", VICIIBorderMode, 2),
    RADIO("None", VICIIBorderMode, 3),
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t filter_menu[] = {
    RADIO("None", VICIIFilter, 0),
    RADIO("CRT emulation", VICIIFilter, 1),
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t palette_menu[] = {
    TOGGLE("Use a palette file", VICIIExternalPalette),
    SDL_MENU_ITEM_SEPARATOR,
    RADIO("Pepto PAL", VICIIPaletteFile, "pepto-pal"),
    RADIO("Pepto PAL (old)", VICIIPaletteFile, "pepto-palold"),
    RADIO("Pepto NTSC", VICIIPaletteFile, "pepto-ntsc"),
    RADIO("Pepto NTSC (Sony)", VICIIPaletteFile, "pepto-ntsc-sony"),
    RADIO("Colodore", VICIIPaletteFile, "colodore"),
    RADIO("Community colors", VICIIPaletteFile, "community-colors"),
    RADIO("VICE", VICIIPaletteFile, "vice"),
    RADIO("CCS64", VICIIPaletteFile, "ccs64"),
    RADIO("Frodo", VICIIPaletteFile, "frodo"),
    RADIO("Godot", VICIIPaletteFile, "godot"),
    RADIO("PC64", VICIIPaletteFile, "pc64"),
    RADIO("6569R5 (measured)", VICIIPaletteFile, "palette_6569R5_v1r"),
    RADIO("Amber monitor", VICIIPaletteFile, "palette_C64_amber"),
    RADIO("Green monitor", VICIIPaletteFile, "palette_C64_green"),
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t video_menu_own[] = {
    TOGGLE("Correct pixel aspect", VicebootAspect),
    TOGGLE("Scanlines", VicebootScanlines),
    RADIOMENU("Borders", border_menu),
    RADIOMENU("Picture", filter_menu),
    SUBMENU("Palette", palette_menu),
    SDL_MENU_ITEM_SEPARATOR,
};

/* From VICE's own C64 video menu (menu_video.c, unchanged), by label: what
 * applies on VICEBOOT. Not taken: host window settings, VICE's render
 * filter and palette menus (ours above do the same for VICEBOOT's output). */
static const char *const video_from_vice[] = {
    "Color controls",
    "CRT emulation controls",
    "VICII Audio Leak emulation",
    "VICII VSP-bug emulation",
    "Enable Sprite-Sprite collisions",
    "Enable Sprite-Background collisions",
};

static ui_menu_entry_t *video_menu;

static void video_menu_create(void)
{
    static const ui_menu_entry_t tail[] = {
        SDL_MENU_ITEM_SEPARATOR,
        { .string = "Resolution: limine.conf", .type = MENU_ENTRY_TEXT },
    };
    size_t own = sizeof video_menu_own / sizeof video_menu_own[0];
    size_t want = sizeof video_from_vice / sizeof video_from_vice[0];
    size_t n = own, i, k;

    video_menu = lib_calloc(own + want + 2 + 1, sizeof *video_menu);
    memcpy(video_menu, video_menu_own, sizeof video_menu_own);
    for (k = 0; k < want; k++) {
        for (i = 0; c64sc_video_menu[i].string != NULL; i++) {
            if (strcmp(c64sc_video_menu[i].string, video_from_vice[k]) == 0) {
                video_menu[n++] = c64sc_video_menu[i];
                break;
            }
        }
        if (c64sc_video_menu[i].string == NULL) {
            log_warning(LOG_DEFAULT, "VICEBOOT: VICE's video menu has no \"%s\"", video_from_vice[k]);
        }
    }
    memcpy(video_menu + n, tail, sizeof tail);
}

/* Audio: VICE's sound settings plus the sound card's (ADR 0023). "Output
 * jack" is listed only when the kernel drives more than one output. */
static const ui_menu_entry_t audio_menu_head[] = {
    TOGGLE("Sound", Sound),
    { .string = "Emulator volume", .type = MENU_ENTRY_RESOURCE_INT, .callback = slider_SoundVolume_callback,
      .data = (ui_callback_data_t)"Emulator volume (0-100)" },
    { .string = "Sound card volume", .type = MENU_ENTRY_RESOURCE_INT, .callback = slider_VicebootAudioVolume_callback,
      .data = (ui_callback_data_t)"Sound card volume (0-100)" },
    TOGGLE("Mute sound card", VicebootAudioMute),
};

static const ui_menu_entry_t audio_menu_tail[] = {
    SUBMENU("SID", sid_c64_menu),
    SUBMENU("Sound output", sound_output_menu),
    SDL_MENU_LIST_END
};

#define VB_MAX_OUTPUTS 16

static ui_menu_entry_t *audio_menu;
static ui_menu_entry_t audio_output_menu[VB_MAX_OUTPUTS + 2];

static void audio_menu_create(void)
{
    static const char *const device[] = { "Line out", "Speaker", "Headphones" };
    size_t head = sizeof audio_menu_head / sizeof audio_menu_head[0];
    size_t tail = sizeof audio_menu_tail / sizeof audio_menu_tail[0];
    int n = 0, info;

    audio_output_menu[n++] = (ui_menu_entry_t)RADIO("All outputs", VicebootAudioOutput, 0);
    while (n <= VB_MAX_OUTPUTS && (info = vb_audio_ctl(VB_IOC_AUDIO_OUTPUT_INFO, (unsigned long)(n - 1))) > 0) {
        int key = info & 0xFFFF, dev = (info >> 16) & 3, cad = key >> 8, pin = key & 0xFF;
        char *label = cad ? lib_msprintf("%s (codec %d, pin %02x)", device[dev > 2 ? 2 : dev], cad, pin)
                          : lib_msprintf("%s (pin %02x)", device[dev > 2 ? 2 : dev], pin);
        audio_output_menu[n++] = (ui_menu_entry_t)RADIO(label, VicebootAudioOutput, key);
    }
    audio_output_menu[n] = (ui_menu_entry_t)SDL_MENU_LIST_END;

    audio_menu = lib_calloc(head + 1 + tail, sizeof *audio_menu);
    memcpy(audio_menu, audio_menu_head, sizeof audio_menu_head);
    if (n > 2) {    /* "All outputs" plus at least two outputs */
        audio_menu[head++] = (ui_menu_entry_t)RADIOMENU("Output jack", audio_output_menu);
    }
    memcpy(audio_menu + head, audio_menu_tail, sizeof audio_menu_tail);
}

static const ui_menu_entry_t machine_menu[] = {
    SUBMENU("Model", c64sc_model_menu),
    SUBMENU("Reset", reset_menu),
    SUBMENU("Speed and warp", speed_menu),
    SUBMENU("On CPU JAM", jam_menu),
    TOGGLE("Fast cold start", VicebootFastBoot),
    SDL_MENU_ITEM_SEPARATOR,
    SUBMENU("RAM pattern at power-on", ram_menu),
    SUBMENU("ROM files", c64_vic20_rom_menu),
    SUBMENU("Memory expansion hacks", c64_memory_hacks_menu),
    SDL_MENU_LIST_END
};

static UI_MENU_CALLBACK(ip_callback)
{
    static char ip[40];
    char *log, *p, *best = NULL;
    int n;

    /* ADR 0034: say so when there is no network card, and why that matters */
    if (vb_net_state() == VB_NET_NONE || vb_net_state() == VB_NET_OFF) {
        if (activated) {
            message_box("Network", vb_net_state() == VB_NET_NONE
                        ? "No network card was detected. WiC64, RS232 over TCP and the monitors over the network can't reach anything. Everything else works."
                        : "The network is switched off (see System info). WiC64, RS232 over TCP and the monitors over the network can't reach anything.",
                        MESSAGE_OK);
            return NULL;
        }
        return vb_net_state() == VB_NET_NONE ? "no network card" : "network off";
    }
    if (activated) {
        return NULL;
    }
    n = vbui_klog(&log);
    if (n < 0) {
        return "-";
    }
    log[n] = 0;
    /* the newest "net: dhcp lease <ip>/<len> ..." or "net.ip: <dev> <ip>..." line */
    for (p = log; (p = strstr(p, "\nnet")) != NULL; p++) {
        if (strncmp(p, "\nnet: dhcp lease ", 17) == 0 || strncmp(p, "\nnet.ip: ", 9) == 0) {
            best = p + 1;
        }
    }
    strcpy(ip, "none");
    if (best != NULL) {
        const char *s = strncmp(best, "net: dhcp lease ", 16) == 0 ? best + 16 : strchr(best + 8, ' ');
        size_t i = 0;
        if (s != NULL) {
            while (*s == ' ') {
                s++;
            }
            while (s[i] && s[i] != ' ' && s[i] != '\n' && i < sizeof ip - 1) {
                ip[i] = s[i];
                i++;
            }
            ip[i] = 0;
        }
    }
    lib_free(log);
    return ip;
}

/* ADR 0025 addendum 8: the receive test and r8169 variant matrix as they run
   (tools/rx_blaster.py --loop on another PC). Reopen to refresh. */
static const char *const rxtest_keys[] = {
    "r8169.matrix:", "r8169.zone:", "rxtest:", "net: dhcp lease", NULL
};

static UI_MENU_CALLBACK(rxtest_callback)
{
    textbuf_t t = { NULL, 0, 0 };
    char *log, *line, *next;
    int n, i, found = 0;

    if (activated) {
        n = vbui_klog(&log);
        if (n < 0) {
            tb_add_text(&t, "(not running on VICEBOOT)", strlen("(not running on VICEBOOT)"));
        } else {
            log[n] = 0;
            for (line = log; line != NULL && *line; line = next) {
                next = strchr(line, '\n');
                if (next != NULL) {
                    *next++ = 0;
                }
                for (i = 0; rxtest_keys[i] != NULL; i++) {
                    if (strncmp(line, rxtest_keys[i], strlen(rxtest_keys[i])) == 0) {
                        tb_add_text(&t, line, strlen(line));
                        found = 1;
                        break;
                    }
                }
            }
            lib_free(log);
            if (!found) {
                const char *none = "No receive test yet: run tools\rx_blaster.py --loop on another PC in this network.";
                tb_add_text(&t, none, strlen(none));
            }
        }
        text_view("Receive test", &t, 1);
        tb_free(&t);
    }
    return NULL;
}

/* Phase 10: the network settings, written to /config/network.conf and read
   by the kernel at the next start (kernel/src/net/netconf.rs, which checks
   them again). A net=static: word in limine.conf still wins. */
#define VB_NETCONF "/config/network.conf"
static int net_static;            /* 0 = DHCP */
static char net_addr[24], net_gw[16], net_dns[64];
static int net_loaded;

static char *strip(char *s)
{
    char *e;

    while (*s == ' ' || *s == '\t') {
        s++;
    }
    e = s + strlen(s);
    while (e > s && (e[-1] == ' ' || e[-1] == '\t' || e[-1] == '\r' || e[-1] == '\n')) {
        *--e = 0;
    }
    return s;
}

static int same_word(const char *a, const char *b)
{
    while (*a && *b && (*a | 0x20) == (*b | 0x20)) {
        a++;
        b++;
    }
    return *a == 0 && *b == 0;
}

static void copy_field(char *dst, size_t size, const char *src)
{
    strncpy(dst, src, size - 1);
    dst[size - 1] = 0;
}

static void netconf_load(void)
{
    FILE *f;
    char line[160];

    if (net_loaded) {
        return;
    }
    net_loaded = 1;
    f = fopen(VB_NETCONF, "r");
    if (f == NULL) {
        return;
    }
    while (fgets(line, sizeof line, f) != NULL) {
        char *c = strchr(line, '#'), *v, *k;
        if (c != NULL) {
            *c = 0;
        }
        v = strchr(line, '=');
        if (v == NULL) {
            continue;
        }
        *v++ = 0;
        k = strip(line);
        v = strip(v);
        if (same_word(k, "mode")) {
            net_static = same_word(v, "static");
        } else if (same_word(k, "address")) {
            copy_field(net_addr, sizeof net_addr, v);
        } else if (same_word(k, "gateway")) {
            copy_field(net_gw, sizeof net_gw, v);
        } else if (same_word(k, "dns")) {
            copy_field(net_dns, sizeof net_dns, v);
        }
    }
    fclose(f);
}

/* A.B.C.D with each part 0-255; with_prefix: then /1../32. */
static int valid_ip(const char *s, int with_prefix)
{
    unsigned int a, b, c, d, p;
    char rest;

    if (with_prefix) {
        return sscanf(s, "%u.%u.%u.%u/%u%c", &a, &b, &c, &d, &p, &rest) == 5
               && a < 256 && b < 256 && c < 256 && d < 256 && p >= 1 && p <= 32;
    }
    return sscanf(s, "%u.%u.%u.%u%c", &a, &b, &c, &d, &rest) == 4 && a < 256 && b < 256 && c < 256 && d < 256;
}

/* Up to four servers, separated by spaces or commas. */
static int valid_dns(const char *s)
{
    char buf[sizeof net_dns], *t;
    int n = 0;

    copy_field(buf, sizeof buf, s);
    for (t = strtok(buf, " ,"); t != NULL; t = strtok(NULL, " ,")) {
        if (!valid_ip(t, 0) || ++n > 4) {
            return 0;
        }
    }
    return 1;
}

static UI_MENU_CALLBACK(netmode_callback)
{
    netconf_load();
    if (activated) {
        net_static = !net_static;
        return NULL;
    }
    return net_static ? "static" : "DHCP";
}

/* One text field: edit it, keep it only if valid (empty is allowed for
   the gateway and DNS). */
static const char *net_field(int activated, char *field, size_t size, const char *title, const char *hint,
                             int (*valid)(const char *))
{
    netconf_load();
    if (activated) {
        char *v = sdl_ui_text_input_dialog(title, field);
        if (v != NULL) {
            char *t = strip(v);
            if (valid(t)) {
                copy_field(field, size, t);
            } else {
                char *msg = util_concat("\"", t, "\" is not valid. ", hint, NULL);
                message_box(title, msg, MESSAGE_OK);
                lib_free(msg);
            }
            lib_free(v);
        }
        return NULL;
    }
    return field[0] ? field : "-";
}

static int valid_addr(const char *s) { return valid_ip(s, 1); }
static int valid_gw(const char *s) { return s[0] == 0 || valid_ip(s, 0); }
static int valid_dns_or_empty(const char *s) { return s[0] == 0 || valid_dns(s); }

static UI_MENU_CALLBACK(netaddr_callback)
{
    return net_field(activated, net_addr, sizeof net_addr, "Static address", "Example: 192.168.1.50/24", valid_addr);
}

static UI_MENU_CALLBACK(netgw_callback)
{
    return net_field(activated, net_gw, sizeof net_gw, "Gateway", "Example: 192.168.1.1 (or empty)", valid_gw);
}

static UI_MENU_CALLBACK(netdns_callback)
{
    return net_field(activated, net_dns, sizeof net_dns, "DNS servers", "Example: 192.168.1.1 1.1.1.1 (or empty)", valid_dns_or_empty);
}

/* Returns 0 when written; then "network settings saved" is in the log. */
int vbui_save_network(void)
{
    const char *tmp = VB_NETCONF ".tmp";
    FILE *f = fopen(tmp, "w");
    int ok;

    if (f == NULL) {
        log_error(LOG_DEFAULT, "VICEBOOT: can't write %s: %s", tmp, strerror(errno));
        return -1;
    }
    fprintf(f, "# VICEBOOT network settings (settings menu: Network). Read at start.\n");
    fprintf(f, "mode=%s\naddress=%s\ngateway=%s\ndns=%s\n", net_static ? "static" : "dhcp", net_addr, net_gw, net_dns);
    ok = fclose(f) == 0;
    if (!ok || rename(tmp, VB_NETCONF) != 0) {
        log_error(LOG_DEFAULT, "VICEBOOT: saving %s failed: %s", VB_NETCONF, strerror(errno));
        unlink(tmp);
        return -1;
    }
    log_message(LOG_DEFAULT, "VICEBOOT: network settings saved to %s (mode=%s)", VB_NETCONF, net_static ? "static" : "dhcp");
    return 0;
}

static UI_MENU_CALLBACK(netsave_callback)
{
    netconf_load();
    if (activated) {
        if (net_static && !valid_ip(net_addr, 1)) {
            message_box("Network settings", "Enter a static address first (e.g. 192.168.1.50/24), or choose DHCP.", MESSAGE_OK);
        } else if (vbui_save_network() == 0) {
            message_box("Network settings",
                        config_in_ram() ? "Saved to " VB_NETCONF ". No writable boot drive: kept only until power-off."
                                        : "Saved to " VB_NETCONF ". Used from the next start.", MESSAGE_OK);
        } else {
            message_box("Network settings", "Could not save " VB_NETCONF ". See the VICE log (System info).", MESSAGE_OK);
        }
    }
    return NULL;
}

static const ui_menu_entry_t network_menu_vb[] = {
    { .string = "IP address", .type = MENU_ENTRY_OTHER, .callback = ip_callback },
    { .string = "Address from", .type = MENU_ENTRY_OTHER, .callback = netmode_callback },
    { .string = "Static address", .type = MENU_ENTRY_OTHER, .callback = netaddr_callback },
    { .string = "Gateway", .type = MENU_ENTRY_OTHER, .callback = netgw_callback },
    { .string = "DNS servers", .type = MENU_ENTRY_OTHER, .callback = netdns_callback },
    DIALOG("Save network settings", netsave_callback),
    SDL_MENU_ITEM_SEPARATOR,
    SDL_MENU_ITEM_TITLE("Development"),
    TOGGLE("Binary monitor", BinaryMonitorServer),
    { .string = "Monitor address", .type = MENU_ENTRY_RESOURCE_STRING,
      .callback = string_BinaryMonitorServerAddress_callback, .data = (ui_callback_data_t)"Binary monitor address" },
    TOGGLE("Telnet monitor", MonitorServer),
    { .string = "Telnet address", .type = MENU_ENTRY_RESOURCE_STRING,
      .callback = string_MonitorServerAddress_callback, .data = (ui_callback_data_t)"Telnet monitor address" },
    SDL_MENU_ITEM_SEPARATOR,
    DIALOG("Receive test", rxtest_callback),
    SDL_MENU_LIST_END
};

/* ------------------------------------------------------------------ */
/* The real floppy drive on a USB adapter (Phase 11.1f, ADR 0084/0086) */
/*
 * Two ways to use it:
 *
 * - The real drive IS the C64's drive 8 (ADR 0086, the usual way): VICE's
 *   "real device" passes what the KERNAL does on the serial bus to the
 *   drive (src/serial/realdevice.c, opencbm_vb.c, the kernel's /dev/iec0).
 *   Everything the drive's own DOS can do works, floppies are changed as
 *   at a C64, nothing is read that nobody asked for.
 * - VICE's emulated 1541 works on the floppy (ADR 0084): for programs
 *   that bring their own fast loader, which talks to the drive's processor
 *   in its own timing; no USB adapter can pass that on. The emulated drive
 *   gets the floppy's blocks track by track as it asks for them.
 */

/* The disk in real drive 8 as the kernel shows it: a D64 file whose blocks
 * come from the drive (kernel/src/fs/realfs.rs). */
#define VB_REAL_DIR "/real"
#define VB_REAL_DISK VB_REAL_DIR "/drive8.d64"
#define VB_REAL_STATUS VB_REAL_DIR "/status.txt"

static int real_status(char *text, size_t size);

/* Is VICE's unit 8 the real drive? */
static int direct_is_on(void)
{
    int backend = 0, bus = 0, tde = 1;

    resources_get_int("FileSystemDevice8", &backend);
    resources_get_int("BusDevice8", &bus);
    resources_get_int("Drive8TrueEmulation", &tde);
    return backend == ATTACH_DEVICE_REAL && bus && !tde;
}

/* Unit 8 is VICE's own drive again, as it starts. */
static void direct_off(void)
{
    static const char *const names[] = { "FileSystemDevice8", "BusDevice8", "TrapDevice8", "Drive8TrueEmulation" };
    size_t i;

    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        int value = 0;

        if (resources_get_default_value(names[i], &value) == 0) {
            resources_set_int(names[i], value);
        }
    }
}

/* The emulated 1541 lets go of the real floppy, if it holds it, and the
 * kernel lets go of the drive (it keeps it a few seconds after the file was
 * closed). 0: the drive is free. */
static int real_let_go(void)
{
    const char *name = file_system_get_disk_name(8, 0);
    char text[400];
    int i;

    if (name != NULL && strncmp(name, VB_REAL_DIR "/", sizeof VB_REAL_DIR) == 0) {
        file_system_detach_disk(8, 0);
        log_message(LOG_DEFAULT, "VICEBOOT: the real disk was taken out of drive 8");
    }
    for (i = 0; i < 100; i++) {
        if (real_status(text, sizeof text) != 0 || strstr(text, "No real floppy") != NULL) {
            return 0;
        }
        usleep(100000);
    }
    return -1;
}

/* The usual way: the real drive is the C64's drive 8. */
static UI_MENU_CALLBACK(direct_on_callback)
{
    if (activated) {
        const char *title = "Real floppy drive";
        struct stat st;
        int backend = 0;

        if (direct_is_on()) {
            message_box(title, "Drive 8 is your real drive already.", MESSAGE_OK);
        } else if (stat(VB_REAL_DIR, &st) != 0) {
            message_box(title, "No adapter found. Plug the XU1541 or ZoomFloppy in before you switch the PC on.", MESSAGE_OK);
        } else if (real_let_go() != 0) {
            message_box(title, "The drive is still busy with the floppy it was reading. Try again in a moment.", MESSAGE_OK);
        } else if (stat(VB_REAL_DISK, &st) != 0) {
            message_box(title, "Drive 8 does not answer. Is it switched on, its cable in, its number 8?", MESSAGE_OK);
        } else {
            /* KERNAL traps too: with the C64's own KERNAL its serial routines
             * are answered at once instead of bit by bit. */
            resources_set_int("BusDevice8", 1);
            resources_set_int("TrapDevice8", 1);
            resources_set_int("Drive8TrueEmulation", 0);
            resources_set_int("FileSystemDevice8", ATTACH_DEVICE_REAL);
            resources_get_int("FileSystemDevice8", &backend);
            if (backend != ATTACH_DEVICE_REAL) {
                direct_off();
                message_box(title, "The adapter could not be opened. Details: System info, Kernel log.", MESSAGE_OK);
            } else {
                log_message(LOG_DEFAULT, "VICEBOOT: drive 8 is the real drive");
                message_box(title, "Drive 8 is your real drive now. LOAD, SAVE, formatting and all its commands go straight to it. Change floppies as you like.", MESSAGE_OK);
            }
        }
    }
    return NULL;
}

static UI_MENU_CALLBACK(direct_off_callback)
{
    if (activated) {
        if (direct_is_on()) {
            direct_off();
            log_message(LOG_DEFAULT, "VICEBOOT: drive 8 is the emulated drive again");
            message_box("Real floppy drive", "Drive 8 is VICE's own drive again, for disk images.", MESSAGE_OK);
        } else {
            message_box("Real floppy drive", "Drive 8 is not the real drive.", MESSAGE_OK);
        }
    }
    return NULL;
}

/* For programs with their own fast loader: VICE's emulated 1541 gets the
 * real disk. Each failure says what to look at; the kernel log has the
 * details. */
static UI_MENU_CALLBACK(real_attach_callback)
{
    if (activated) {
        const char *title = "Real floppy drive";
        struct stat st;

        if (direct_is_on()) {
            direct_off();
            log_message(LOG_DEFAULT, "VICEBOOT: drive 8 is the emulated drive again");
        }
        if (stat(VB_REAL_DIR, &st) != 0) {
            message_box(title, "No adapter found. Plug the XU1541 or ZoomFloppy in before you switch the PC on.", MESSAGE_OK);
        } else if (stat(VB_REAL_DISK, &st) != 0) {
            message_box(title, "Drive 8 does not answer. Is it switched on, its cable in, its number 8?", MESSAGE_OK);
        } else if (file_system_attach_disk(8, 0, VB_REAL_DISK) < 0) {
            message_box(title, "The disk could not be opened. Is a floppy in the drive and its door closed? Details: System info, Kernel log.", MESSAGE_OK);
        } else {
            log_message(LOG_DEFAULT, "VICEBOOT: the real disk is in drive 8");
            message_box(title, "VICE's own 1541 now works on your real floppy: fast loaders run. It fetches each track when it is first needed, and the C64 stands still meanwhile.", MESSAGE_OK);
        }
    }
    return NULL;
}

/* What the kernel says about the real disks in a sentence or two
 * (kernel/src/fs/realfs.rs, `status`). `text` gets at most `size` - 1
 * characters, its line ends as spaces. */
static int real_status(char *text, size_t size)
{
    FILE *f = fopen(VB_REAL_STATUS, "r");
    size_t n, i;

    if (f == NULL) {
        return -1;
    }
    n = fread(text, 1, size - 1, f);
    fclose(f);
    while (n > 0 && (text[n - 1] == '\n' || text[n - 1] == ' ')) {
        n--;
    }
    text[n] = 0;
    for (i = 0; i < n; i++) {
        if (text[i] == '\n') {
            text[i] = ' ';
        }
    }
    return 0;
}

static UI_MENU_CALLBACK(real_status_callback)
{
    if (activated) {
        char text[400];

        if (real_status(text, sizeof text) != 0) {
            message_box("Real floppy drive", "No adapter found. Plug the XU1541 or ZoomFloppy in before you switch the PC on.", MESSAGE_OK);
        } else {
            message_box("Real floppy drive", text, MESSAGE_OK);
        }
    }
    return NULL;
}

static UI_MENU_CALLBACK(real_detach_callback)
{
    if (activated) {
        const char *name = file_system_get_disk_name(8, 0);

        if (name != NULL && strncmp(name, VB_REAL_DIR "/", sizeof VB_REAL_DIR) == 0) {
            char text[400];
            int lost;

            /* Waits until every changed block is on the floppy. */
            file_system_detach_disk(8, 0);
            log_message(LOG_DEFAULT, "VICEBOOT: the real disk was taken out of drive 8");
            /* The kernel keeps the drive a few seconds longer and still knows
             * whether a block was lost. */
            lost = real_status(text, sizeof text) == 0 && strstr(text, "DID NOT") != NULL;
            message_box("Real floppy drive",
                        lost ? "Drive 8 has let go of the real floppy, but NOT everything the C64 wrote is on it. Details: System info, Kernel log."
                             : "Drive 8 has let go of the real floppy. What the C64 wrote is on it. Its light goes out in a few seconds.",
                        MESSAGE_OK);
        } else {
            message_box("Real floppy drive", "Drive 8 does not hold the real floppy.", MESSAGE_OK);
        }
    }
    return NULL;
}

/* "A new floppy is in the drive": the key F11, or the menu. The emulated 1541
 * lets go of the floppy and takes the one that is in the drive now: the kernel
 * forgets the old one's blocks, and VICE's drive sees a disk change as it
 * does when an image is exchanged. What the C64 wrote to the old floppy and
 * what had not reached it yet is NOT written to the new one (the kernel
 * compares the floppy first, kernel/src/fs/realfs.rs). With the real drive as
 * drive 8 there is nothing to do: the drive notices by itself. */
static UI_MENU_CALLBACK(real_changed_callback)
{
    if (activated) {
        const char *title = "Real floppy drive";
        const char *name = file_system_get_disk_name(8, 0);

        log_message(LOG_DEFAULT, "VICEBOOT: a new floppy is in the real drive, the user says");
        if (name != NULL && strncmp(name, VB_REAL_DIR "/", sizeof VB_REAL_DIR) == 0) {
            char text[400];
            int lost;

            /* Waits until what can still be written is written. */
            file_system_detach_disk(8, 0);
            log_message(LOG_DEFAULT, "VICEBOOT: the real disk was taken out of drive 8");
            lost = real_status(text, sizeof text) == 0 && strstr(text, "DID NOT") != NULL;
            if (file_system_attach_disk(8, 0, VB_REAL_DISK) < 0) {
                message_box(title, "The new floppy could not be opened. Is it in the drive and its door closed? Then press the key again. Details: System info, Kernel log.", MESSAGE_OK);
            } else {
                log_message(LOG_DEFAULT, "VICEBOOT: the real disk is in drive 8");
                message_box(title,
                            lost ? "VICE's 1541 has the floppy that is in the drive now. But NOT everything the C64 wrote reached the one before. Details: System info, Kernel log."
                                 : "VICE's 1541 has the floppy that is in the drive now.",
                            MESSAGE_OK);
            }
        } else if (direct_is_on()) {
            message_box(title, "Drive 8 is your real drive: it notices a new floppy by itself. Nothing to do.", MESSAGE_OK);
        } else {
            message_box(title, "Drive 8 does not use the real drive. Choose one of the two ways in F12, Real floppy drive (USB).", MESSAGE_OK);
        }
    }
    return NULL;
}

static const ui_menu_entry_t real_changed_item = DIALOG("New floppy is in (F11)", real_changed_callback);

/* F11, or F12 for whoever made F11 the menu's key (HID usages). */
int vbui_floppy_key(void)
{
    return vbui_menu_key_usage == 0x44 ? 0x45 : 0x44;
}

void vbui_floppy_changed(void)
{
    vbui_open_item(&real_changed_item);
}

static const ui_menu_entry_t real_menu[] = {
    DIALOG("Use the real drive as drive 8", direct_on_callback),
    DIALOG("Back to VICE's own drive 8", direct_off_callback),
    { .string = "LOAD, SAVE, format, change the", .type = MENU_ENTRY_TEXT },
    { .string = "floppy: all as on a real C64,", .type = MENU_ENTRY_TEXT },
    { .string = "the drive does it itself.", .type = MENU_ENTRY_TEXT },
    SDL_MENU_ITEM_SEPARATOR,
    SDL_MENU_ITEM_TITLE("Programs with a fast loader"),
    DIALOG("Emulated 1541 on the floppy", real_attach_callback),
    DIALOG("How far is it?", real_status_callback),
    DIALOG("New floppy is in (F11)", real_changed_callback),
    DIALOG("Let go of the floppy", real_detach_callback),
    { .string = "A loader of its own cannot talk", .type = MENU_ENTRY_TEXT },
    { .string = "to the drive through USB. VICE's", .type = MENU_ENTRY_TEXT },
    { .string = "1541 can: it fetches the tracks", .type = MENU_ENTRY_TEXT },
    { .string = "it needs from your floppy.", .type = MENU_ENTRY_TEXT },
    { .string = "Changed the floppy? Press F11,", .type = MENU_ENTRY_TEXT },
    { .string = "also while a program runs.", .type = MENU_ENTRY_TEXT },
    SDL_MENU_LIST_END
};

static const ui_menu_entry_t sysinfo_menu[] = {
    DIALOG("Hardware and drivers", sysinfo_callback),
    DIALOG("Kernel log", kernel_log_callback),
    DIALOG("VICE log", vice_log_callback),
    SDL_MENU_LIST_END
};

static UI_MENU_CALLBACK(defaults_callback)
{
    if (activated) {
        if (message_box("Default settings", "Reset all settings to their defaults?", MESSAGE_YESNO) == 0) {
            resources_set_defaults();
            vbui_mark_changed();
        }
    }
    return NULL;
}

/* ------------------------------------------------------------------ */
/* Screenshots and sound recording                                     */

/* VICE's own sound recording menu is static in menu_media.c, next to the
 * video recording, which needs ffmpeg (not on VICEBOOT). This is the same
 * for sound only, with a save dialog (a new file name) and a Stop item. */
#define VB_RECORD_MAX 16
static ui_menu_entry_t record_menu[VB_RECORD_MAX + 3];

static UI_MENU_CALLBACK(record_start_callback)
{
    const char *dev = (const char *)param;
    const char *now = NULL;

    if (activated) {
        char title[48];
        char *name;

        snprintf(title, sizeof title, "Record %s to", dev);
        name = sdl_ui_file_selection_dialog(title, FILEREQ_MODE_SAVE_FILE);
        if (name != NULL) {
            resources_set_string("SoundRecordDeviceName", "");
            util_add_extension(&name, dev);
            resources_set_string("SoundRecordDeviceArg", name);
            resources_set_string("SoundRecordDeviceName", dev);
            log_message(LOG_DEFAULT, "VICEBOOT: recording %s to %s", dev, name);
            lib_free(name);
            return sdl_menu_text_exit_ui;
        }
        return NULL;
    }
    resources_get_string("SoundRecordDeviceName", &now);
    return (now != NULL && strcmp(now, dev) == 0) ? "Recording" : NULL;
}

static UI_MENU_CALLBACK(record_stop_callback)
{
    const char *now = NULL;

    resources_get_string("SoundRecordDeviceName", &now);
    if (activated) {
        if (now != NULL && *now) {
            resources_set_string("SoundRecordDeviceName", "");
            log_message(LOG_DEFAULT, "VICEBOOT: recording stopped");
        }
        return NULL;
    }
    return (now != NULL && *now) ? NULL : "Not recording";
}

static void record_menu_create(void)
{
    sound_desc_t *devices = sound_get_valid_devices(SOUND_RECORD_DEVICE, 1);
    int i, n = 0;

    for (i = 0; devices != NULL && devices[i].name != NULL && n < VB_RECORD_MAX; i++) {
        record_menu[n].action = ACTION_NONE;
        record_menu[n].string = util_concat(devices[i].description, NULL);
        record_menu[n].type = MENU_ENTRY_DIALOG;
        record_menu[n].callback = record_start_callback;
        record_menu[n].data = (ui_callback_data_t)lib_strdup(devices[i].name);
        n++;
    }
    lib_free(devices);
    record_menu[n].string = lib_strdup("Stop recording");
    record_menu[n].type = MENU_ENTRY_DIALOG;
    record_menu[n].callback = record_stop_callback;
    n++;
    record_menu[n].string = NULL;
}

/* VICE's RS232 menu with a note on top: on VICEBOOT a host device is a
 * TCP address (host:port); there are no serial ports and no pipes. */
static ui_menu_entry_t *rs232_menu_vb;

static void rs232_menu_create(void)
{
    static const ui_menu_entry_t note[] = {
        { .string = "Host devices here: host:port (TCP)", .type = MENU_ENTRY_TEXT },
        { .string = "e.g. bbs.example.org:23", .type = MENU_ENTRY_TEXT },
        { .string = "(no serial ports, no pipes)", .type = MENU_ENTRY_TEXT },
        SDL_MENU_ITEM_SEPARATOR,
    };
    size_t n = 0, k = sizeof note / sizeof note[0];

    while (rs232_c64_menu[n].string != NULL) {
        n++;
    }
    rs232_menu_vb = lib_calloc(k + n + 1, sizeof *rs232_menu_vb);
    memcpy(rs232_menu_vb, note, sizeof note);
    memcpy(rs232_menu_vb + k, rs232_c64_menu, n * sizeof *rs232_menu_vb);
}

static ui_menu_entry_t media_menu_vb[] = {
    SUBMENU("Save a screenshot", NULL),     /* set by vbui_init() */
    SUBMENU("Sound recording", record_menu),
    SDL_MENU_ITEM_SEPARATOR,
    { .string = "Files go where you pick them;", .type = MENU_ENTRY_TEXT },
    { .string = "printer output goes to /output", .type = MENU_ENTRY_TEXT },
    SDL_MENU_LIST_END
};

static ui_menu_entry_t vbui_main_menu[] = {
    SUBMENU("Disk drives", drive_menu),
    SUBMENU("Cartridges", c64cart_menu),
    SUBMENU("Datasette", tape_menu),
    SUBMENU("User port", userport_menu),
    SUBMENU("Joysticks and gamepads", joystick_menu),
    SUBMENU("Keyboard", keyboard_menu),
    SUBMENU("Video", NULL),     /* set by vbui_init() */
    SUBMENU("Audio", NULL),     /* set by vbui_init() */
    SUBMENU("Machine", machine_menu),
    SUBMENU("Network", network_menu_vb),
    SUBMENU("Snapshots", snapshot_menu),
    SUBMENU("Printers", printer_iec_menu),
    SUBMENU("RS232 (over TCP/IP)", NULL),    /* set by vbui_init() */
    SUBMENU("Screenshots and recording", media_menu_vb),
    { .string = "File browser (autostart)", .type = MENU_ENTRY_DIALOG, .callback = autostart_callback,
      .activated = MENU_EXIT_UI_STRING },
    SUBMENU("Real floppy drive (USB)", real_menu),
    SUBMENU("System info", sysinfo_menu),
    SDL_MENU_ITEM_SEPARATOR,
    DIALOG("Save settings", save_callback),
    TOGGLE("Save settings on exit", VicebootAutoSave),
    DIALOG("Load saved settings", load_callback),
    DIALOG("Default settings", defaults_callback),
    SDL_MENU_LIST_END
};

/* ------------------------------------------------------------------ */
/* Start-up                                                            */

/* Items that run UI actions need the menu item (VICE's SDL UI does the
 * same in hotkeys_iterate_menu()). */
static void link_actions(ui_menu_entry_t *menu, int depth)
{
    for (; menu != NULL && menu->string != NULL; menu++) {
        if (menu->type == MENU_ENTRY_SUBMENU && depth < 8) {
            link_actions((ui_menu_entry_t *)menu->data, depth + 1);
        } else if (menu->action > ACTION_NONE) {
            ui_action_map_t *map = ui_action_map_get(menu->action);
            if (map != NULL && map->menu_item[0] == NULL) {
                map->menu_item[0] = menu;
            }
        }
    }
}

void vbui_init(void)
{
    int i;

    uijoyport_menu_create(1, 1, 1, 1, 1, 0);
    uiuserport_menu_create(1);
    uicart_menu_create();
    uidrive_menu_create(c64iec_get_active_state());
    uitape_menu_create(tapeport_get_active_state());
    uisid_menu_create();
    uiscreenshot_menu_create();
    media_menu_vb[0].data = (ui_callback_data_t)screenshot_vic_vicii_vdc_menu;
    record_menu_create();
    rs232_menu_create();
    video_menu_create();
    audio_menu_create();
    for (i = 0; vbui_main_menu[i].string != NULL; i++) {
        if (strcmp(vbui_main_menu[i].string, "Audio") == 0) {
            vbui_main_menu[i].data = (ui_callback_data_t)audio_menu;
        }
        if (strcmp(vbui_main_menu[i].string, "RS232 (over TCP/IP)") == 0) {
            vbui_main_menu[i].data = (ui_callback_data_t)rs232_menu_vb;
        }
        if (strcmp(vbui_main_menu[i].string, "Video") == 0) {
            vbui_main_menu[i].data = (ui_callback_data_t)video_menu;
        }
    }
    sdl_ui_set_main_menu(vbui_main_menu);

    /* ui_actions_init() initialises only for the GTK3 and SDL UIs; the
     * table is static (zeroed), so only the IDs need setting. */
    {
        int action;
        for (action = ACTION_NONE + 1; action < ACTION_ID_COUNT; action++) {
            ui_action_map_t *map = ui_action_map_get(action);
            if (map != NULL) {
                map->action = action;
            }
        }
    }
    actions_machine_register();
    actions_cartridge_register();
    actions_drive_register();
    actions_speed_register();
    actions_snapshot_register();
    actions_tape_register();
    link_actions(vbui_main_menu, 0);
    vbui_apply_kernel_settings();
}

/* Every frame (from vsyncarch_presync): starts a test script once READY has
 * been on screen for a moment. */
void vbui_frame_hook(int frames_since_ready)
{
    if (vbui_script_active() && !vbui_is_open() && frames_since_ready >= 10) {
        vbui_open_menu();
    }
}

/* The "quit" action of VICE's menus. On VICEBOOT the kernel's supervisor
 * starts VICE again (ADR 0018), so this is a restart of the emulator. */
void ui_sdl_quit(void)
{
    archdep_vice_exit(0);
}

/* ------------------------------------------------------------------ */
/* Functions VICE's SDL UI provides elsewhere                          */

/* VICE's hotkeys are not used on VICEBOOT (the only host hotkey is the menu
 * key), so there are no host key symbols to translate. */
uint32_t ui_hotkeys_arch_keysym_from_arch(uint32_t arch_keysym)
{
    return 0;
}

uint32_t ui_hotkeys_arch_modmask_from_arch(uint32_t arch_modmask)
{
    return 0;
}

/* menu_c64model.c rebuilds the SDL UI's "Machine settings" menu after a
 * model change. VICEBOOT's menu doesn't use that table (vbui_main_menu
 * reaches the model, SID and drive menus directly), so there is nothing to
 * rebuild. */
void c64_create_machine_menu(void)
{
}

/* Hotkey labels for menu items: none (see above). */
/* C128 only (VIC-II/VDC window switch in menu_video.c). */
void sdl_video_canvas_switch(int index)
{
}

char *vhk_hotkey_label(uint32_t vice_keysym, uint32_t vice_modmask)
{
    return NULL;
}
