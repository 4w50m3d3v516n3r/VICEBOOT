/*
 * vbui_filereq.c - VICEBOOT settings UI: file browser, disk image directory
 * and snapshot slots for VICE's SDL menu definitions (Phase 10, ADR 0019).
 *
 * Implements uifilereq.h. The browser starts in /disks (the FAT32 folder on
 * the boot stick), shows files like a C64 directory listing (blocks, quoted
 * name, type), and for disk and tape images can show the image's own
 * directory to pick a program from it.
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */

#include "vice.h"

#include <ctype.h>
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <unistd.h>

#include "archdep.h"
#include "diskcontents.h"
#include "imagecontents.h"
#include "lib.h"
#include "tapecontents.h"
#include "uifilereq.h"
#include "uimenu.h"
#include "uimsgbox.h"
#include "util.h"

#include "vbui.h"

#define VBUI_DISKS_DIR "/disks"

int last_selected_image_pos = 0;
static char *last_dir;

typedef struct {
    char *name;
    int isdir;
    long long size;
} fent_t;

static int is_dir(const char *path)
{
    struct stat st;

    return stat(path, &st) == 0 && S_ISDIR(st.st_mode);
}

static int fent_cmp(const void *a, const void *b)
{
    const fent_t *x = a, *y = b;

    if (x->isdir != y->isdir) {
        return y->isdir - x->isdir;
    }
    return strcasecmp(x->name, y->name);
}

static char *join(const char *dir, const char *name)
{
    if (strcmp(dir, "/") == 0) {
        return lib_msprintf("/%s", name);
    }
    return lib_msprintf("%s/%s", dir, name);
}

static fent_t *read_dir(const char *dir, int *count)
{
    DIR *d = opendir(dir);
    struct dirent *de;
    fent_t *v = NULL;
    int n = 0, cap = 0;

    if (d == NULL) {
        *count = 0;
        return NULL;
    }
    while ((de = readdir(d)) != NULL) {
        char *path;
        struct stat st;

        if (de->d_name[0] == '.') {
            continue;  /* ".", ".." (added separately) and hidden files */
        }
        if (n == cap) {
            cap = cap ? cap * 2 : 64;
            v = lib_realloc(v, sizeof *v * (size_t)cap);
        }
        path = join(dir, de->d_name);
        v[n].name = lib_strdup(de->d_name);
        v[n].isdir = 0;
        v[n].size = 0;
        if (stat(path, &st) == 0) {
            v[n].isdir = S_ISDIR(st.st_mode) ? 1 : 0;
            v[n].size = (long long)st.st_size;
        }
        lib_free(path);
        n++;
    }
    closedir(d);
    if (n > 1) {
        qsort(v, (size_t)n, sizeof *v, fent_cmp);
    }
    *count = n;
    return v;
}

static void free_dir(fent_t *v, int n)
{
    int i;

    for (i = 0; i < n; i++) {
        lib_free(v[i].name);
    }
    lib_free(v);
}

/* The type column: DIR, or the extension in capitals (D64, CRT, PRG, ...). */
static void type_of(const fent_t *f, char *out, size_t size)
{
    const char *dot;
    size_t i;

    if (f->isdir) {
        snprintf(out, size, "DIR");
        return;
    }
    dot = strrchr(f->name, '.');
    out[0] = 0;
    if (dot != NULL && dot != f->name) {
        for (i = 0; i + 1 < size && dot[1 + i] && i < 3; i++) {
            out[i] = (char)toupper((unsigned char)dot[1 + i]);
        }
        out[i] = 0;
    }
}

static void draw_entry(int y, const char *size, const char *name, const char *type, int cursor)
{
    int n;

    vbui_fill(1, y, VBUI_COLS - 2, SC_SPACE, VBUI_TEXT);
    if (size != NULL) {
        vbui_print(1, y, size, VBUI_TEXT, 5);
    }
    vbui_put(7, y, '"', VBUI_TEXT);
    n = vbui_print(8, y, name, VBUI_VALUE, 25);
    vbui_put(8 + n, y, '"', VBUI_TEXT);
    if (type != NULL) {
        vbui_print(35, y, type, VBUI_TEXT, 3);
    }
    if (cursor) {
        vbui_reverse(1, y, VBUI_COLS - 2, VBUI_CURSOR);
    }
}

/* The last screen row: the path (its end, if it is too long). */
static void draw_path_line(const char *path)
{
    int len = (int)strlen(path);

    vbui_fill(0, VBUI_ROWS - 1, VBUI_COLS, SC_SPACE, VBUI_DIM);
    vbui_print(0, VBUI_ROWS - 1, len > VBUI_COLS ? path + len - VBUI_COLS : path, VBUI_DIM, VBUI_COLS);
}

/* ------------------------------------------------------------------ */
/* Inside a disk or tape image                                         */

static void petscii_name(const uint8_t *p, char *out, size_t size)
{
    size_t i;

    for (i = 0; i + 1 < size && p[i]; i++) {
        uint8_t c = p[i];
        if (c >= 0x41 && c <= 0x5a) {
            out[i] = (char)c;              /* upper case, as the C64 lists it */
        } else if (c >= 0xc1 && c <= 0xda) {
            out[i] = (char)(c - 0x80);
        } else if (c >= 0x20 && c <= 0x3f) {
            out[i] = (char)c;
        } else if (c == 0xa0) {
            out[i] = ' ';
        } else {
            out[i] = '?';
        }
    }
    out[i] = 0;
}

int sdl_ui_image_file_selection_dialog(const char *filename, ui_menu_filereq_mode_t mode)
{
    image_contents_t *contents;
    image_contents_file_list_t *e;
    char header[48], name[24], type[8], blocks[8], foot[24];
    int total = 1, cur = 0, offset = 0, i, ret = -1;

    contents = tapecontents_read(filename);
    if (contents == NULL) {
        contents = diskcontents_filesystem_read(filename);
    }
    if (contents == NULL) {
        return 0;  /* not an image VICE can list: start it as a whole */
    }
    for (e = contents->file_list; e != NULL; e = e->next) {
        total++;
    }
    petscii_name(contents->name, name, sizeof name);
    petscii_name(contents->id, type, sizeof type);
    snprintf(header, sizeof header, "%s,%s", name, type);
    for (;;) {
        vbui_key_t k;

        if (cur < offset) {
            offset = cur;
        }
        if (cur >= offset + VBUI_ITEM_ROWS - 1) {
            offset = cur - VBUI_ITEM_ROWS + 2;
        }
        vbui_page("Choose a program", NULL);
        for (i = 0; i < VBUI_ITEM_ROWS - 1 && offset + i < total; i++) {
            int y = VBUI_ITEM_Y + i, idx = offset + i;
            if (idx == 0) {
                /* the disk header, like LOAD"$",8: selecting it autostarts */
                draw_entry(y, "0", header, NULL, cur == 0);
                vbui_reverse(7, y, (int)strlen(header) + 2, cur == 0 ? VBUI_CURSOR : VBUI_TEXT);
                continue;
            }
            e = contents->file_list;
            while (--idx > 0 && e != NULL) {
                e = e->next;
            }
            if (e == NULL) {
                break;
            }
            petscii_name(e->name, name, sizeof name);
            petscii_name(e->type, type, sizeof type);
            snprintf(blocks, sizeof blocks, "%u", e->size);
            draw_entry(y, blocks, name, type, cur == offset + i);
        }
        if (contents->blocks_free >= 0) {
            snprintf(foot, sizeof foot, "%d BLOCKS FREE.", contents->blocks_free);
            vbui_print(1, VBUI_ITEM_Y + VBUI_ITEM_ROWS - 1, foot, VBUI_TEXT, -1);
        }
        draw_path_line(filename);
        vbui_present();

        k = vbui_wait_key();
        switch (k.kind) {
            case VBK_UP: cur = (cur + total - 1) % total; break;
            case VBK_DOWN: cur = (cur + 1) % total; break;
            case VBK_PGUP: cur = cur > VBUI_ITEM_ROWS ? cur - VBUI_ITEM_ROWS : 0; break;
            case VBK_PGDN: cur = cur + VBUI_ITEM_ROWS < total ? cur + VBUI_ITEM_ROWS : total - 1; break;
            case VBK_HOME: cur = 0; break;
            case VBK_END: cur = total - 1; break;
            case VBK_SELECT:
                ret = cur;   /* 0: autostart, n: the n-th file */
                goto out;
            case VBK_BACK:
            case VBK_LEFT:
            case VBK_DEL:
            case VBK_EXIT:
                goto out;
            default:
                break;
        }
    }
out:
    image_contents_destroy(contents);
    return ret;
}

/* ------------------------------------------------------------------ */
/* Files                                                               */

static char *start_dir(void)
{
    char cwd[4096];

    if (last_dir != NULL && is_dir(last_dir)) {
        return lib_strdup(last_dir);
    }
    if (is_dir(VBUI_DISKS_DIR)) {
        return lib_strdup(VBUI_DISKS_DIR);
    }
    if (getcwd(cwd, sizeof cwd) != NULL) {
        return lib_strdup(cwd);
    }
    return lib_strdup("/");
}

static char *parent_of(const char *dir)
{
    char *p = lib_strdup(dir);
    char *slash = strrchr(p, '/');

    if (slash == NULL || slash == p) {
        lib_free(p);
        return lib_strdup("/");
    }
    *slash = 0;
    return p;
}

char *sdl_ui_file_selection_dialog(const char *title, ui_menu_filereq_mode_t mode)
{
    char *dir = start_dir();
    char *result = NULL;
    fent_t *ents = NULL;
    int n = 0, meta, total, cur = 0, offset = 0, reload = 1, i;

    for (;;) {
        vbui_key_t k;
        int has_parent = strcmp(dir, "/") != 0;
        int extra = (mode == FILEREQ_MODE_SAVE_FILE || mode == FILEREQ_MODE_CHOOSE_DIR) ? 1 : 0;

        if (reload) {
            free_dir(ents, n);
            ents = read_dir(dir, &n);
            reload = 0;
            cur = 0;
            offset = 0;
        }
        meta = extra + has_parent;
        total = meta + n;
        if (cur >= total) {
            cur = total - 1;
        }
        if (cur < offset) {
            offset = cur;
        }
        if (cur >= offset + VBUI_ITEM_ROWS) {
            offset = cur - VBUI_ITEM_ROWS + 1;
        }
        vbui_page(title, NULL);
        for (i = 0; i < VBUI_ITEM_ROWS && offset + i < total; i++) {
            int idx = offset + i, y = VBUI_ITEM_Y + i;
            if (idx < extra) {
                draw_entry(y, NULL, mode == FILEREQ_MODE_SAVE_FILE ? "<new file>" : "<this folder>", NULL, idx == cur);
            } else if (idx < meta) {
                draw_entry(y, NULL, "..", "DIR", idx == cur);
            } else {
                const fent_t *f = &ents[idx - meta];
                char blocks[8], type[8];
                long long b = (f->size + 253) / 254;  /* C64 blocks of 254 bytes */
                if (b > 99999) {
                    b = 99999;
                }
                snprintf(blocks, sizeof blocks, "%lld", b);
                type_of(f, type, sizeof type);
                draw_entry(y, f->isdir ? NULL : blocks, f->name, type, idx == cur);
            }
        }
        /* "there is more": in the frame's lines, as in the menus */
        if (offset > 0) {
            vbui_put(VBUI_COLS - 3, VBUI_ITEM_Y - 1, SC_UP, VBUI_TITLE);
        }
        if (offset + VBUI_ITEM_ROWS < total) {
            vbui_put(VBUI_COLS - 3, VBUI_ITEM_Y + VBUI_ITEM_ROWS, 0x16, VBUI_TITLE);
        }
        if (total == 0) {
            vbui_print(3, VBUI_ITEM_Y, "(empty)", VBUI_DIM, -1);
        }
        draw_path_line(dir);
        vbui_present();

        k = vbui_wait_key();
        switch (k.kind) {
            case VBK_UP: if (total) { cur = (cur + total - 1) % total; } break;
            case VBK_DOWN: if (total) { cur = (cur + 1) % total; } break;
            case VBK_PGUP: cur = cur > VBUI_ITEM_ROWS ? cur - VBUI_ITEM_ROWS : 0; break;
            case VBK_PGDN: cur = cur + VBUI_ITEM_ROWS < total ? cur + VBUI_ITEM_ROWS : total - 1; break;
            case VBK_HOME: cur = 0; break;
            case VBK_END: cur = total - 1; break;
            case VBK_CHAR:
                for (i = 1; i <= n; i++) {
                    int idx = (cur - meta + i + n) % n;
                    if (idx >= 0 && tolower((unsigned char)ents[idx].name[0]) == tolower((int)k.ch)) {
                        cur = meta + idx;
                        break;
                    }
                }
                break;
            case VBK_DEL:
            case VBK_LEFT:
                if (has_parent) {
                    char *p = parent_of(dir);
                    lib_free(dir);
                    dir = p;
                    reload = 1;
                }
                break;
            case VBK_RIGHT:
            case VBK_SELECT:
                if (total == 0) {
                    break;
                }
                if (cur < extra) {
                    if (k.kind == VBK_RIGHT) {
                        break;
                    }
                    if (mode == FILEREQ_MODE_CHOOSE_DIR) {
                        result = lib_strdup(dir);
                        goto out;
                    } else {
                        char *name = sdl_ui_text_input_dialog("File name", "");
                        if (name != NULL && name[0] != 0) {
                            result = join(dir, name);
                            lib_free(name);
                            goto out;
                        }
                        lib_free(name);
                    }
                } else if (cur < meta) {
                    char *p = parent_of(dir);
                    lib_free(dir);
                    dir = p;
                    reload = 1;
                } else if (ents[cur - meta].isdir) {
                    char *p = join(dir, ents[cur - meta].name);
                    lib_free(dir);
                    dir = p;
                    reload = 1;
                } else if (k.kind == VBK_SELECT && mode != FILEREQ_MODE_CHOOSE_DIR) {
                    char *path = join(dir, ents[cur - meta].name);
                    if (mode == FILEREQ_MODE_CHOOSE_FILE_IN_IMAGE) {
                        int pos = sdl_ui_image_file_selection_dialog(path, mode);
                        if (pos < 0) {
                            lib_free(path);
                            break;  /* back to the file list */
                        }
                        last_selected_image_pos = pos;
                    } else {
                        last_selected_image_pos = 0;
                    }
                    if (mode == FILEREQ_MODE_SAVE_FILE) {
                        if (message_box("Overwrite?", path, MESSAGE_YESNO) != 0) {
                            lib_free(path);
                            break;
                        }
                    }
                    result = path;
                    goto out;
                }
                break;
            case VBK_BACK:
            case VBK_EXIT:
                goto out;
            default:
                break;
        }
    }
out:
    if (result != NULL) {
        lib_free(last_dir);
        last_dir = lib_strdup(dir);
    }
    free_dir(ents, n);
    lib_free(dir);
    return result;
}

void sdl_ui_file_selection_dialog_shutdown(void)
{
    lib_free(last_dir);
    last_dir = NULL;
}

/* ------------------------------------------------------------------ */
/* Snapshot slots: snapshot_<emu>_NN.vsf next to the settings file, as */
/* in VICE's SDL UI.                                                   */

char *sdl_ui_slot_selection_dialog(const char *title, ui_menu_slot_mode_t mode)
{
    char *dir = archdep_default_resource_file_name();
    char *progname, *dot, *result = NULL;
    int used[VBUI_ITEM_ROWS];
    int cur = 0, i;

    if (dir != NULL && (dot = strrchr(dir, '/')) != NULL) {
        *dot = 0;
    } else {
        lib_free(dir);
        dir = lib_strdup(".");
    }
    progname = lib_strdup(archdep_program_name());
    if ((dot = strchr(progname, '.')) != NULL) {
        *dot = 0;
    }
    for (i = 0; i < VBUI_ITEM_ROWS; i++) {
        char *path = lib_msprintf("%s/snapshot_%s_%02d.vsf", dir, progname, i + 1);
        used[i] = access(path, R_OK) == 0;
        lib_free(path);
    }
    for (;;) {
        vbui_key_t k;

        vbui_page(title, NULL);
        for (i = 0; i < VBUI_ITEM_ROWS; i++) {
            char label[16];
            snprintf(label, sizeof label, "Slot %2d", i + 1);
            vbui_fill(1, VBUI_ITEM_Y + i, VBUI_COLS - 2, SC_SPACE, VBUI_TEXT);
            vbui_print(3, VBUI_ITEM_Y + i, label, VBUI_TEXT, -1);
            vbui_print(14, VBUI_ITEM_Y + i, used[i] ? "saved" : "empty", used[i] ? VBUI_VALUE : VBUI_DIM, -1);
            if (i == cur) {
                vbui_reverse(1, VBUI_ITEM_Y + i, VBUI_COLS - 2, VBUI_CURSOR);
            }
        }
        draw_path_line(dir);
        vbui_present();

        k = vbui_wait_key();
        switch (k.kind) {
            case VBK_UP: cur = (cur + VBUI_ITEM_ROWS - 1) % VBUI_ITEM_ROWS; break;
            case VBK_DOWN: cur = (cur + 1) % VBUI_ITEM_ROWS; break;
            case VBK_HOME: cur = 0; break;
            case VBK_END: cur = VBUI_ITEM_ROWS - 1; break;
            case VBK_SELECT:
                if (used[cur] || mode == SLOTREQ_MODE_SAVE_SLOT) {
                    result = lib_msprintf("%s/snapshot_%s_%02d.vsf", dir, progname, cur + 1);
                    goto out;
                }
                break;
            case VBK_BACK:
            case VBK_LEFT:
            case VBK_EXIT:
                goto out;
            default:
                break;
        }
    }
out:
    lib_free(progname);
    lib_free(dir);
    return result;
}
