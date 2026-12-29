/*
 * vbui_menu.c - VICEBOOT settings UI: the menu engine behind VICE's SDL menu
 * definitions (Phase 10, ADR 0019).
 *
 * Implements the API of src/arch/sdl/uimenu.h with the same item semantics
 * as VICE's SDL engine (callbacks, UI actions, toggles, radio groups,
 * submenus, "exit UI" results), drawn as a C64 text screen (vbui_screen.c).
 *
 * Based on the item handling of VICE's src/arch/sdl/uimenu.c by Hannu Nuotio
 * and Marco van den Heuvel. This file is part of VICEBOOT's port of VICE
 * (GPL-2.0-or-later).
 */

#include "vice.h"

#include <ctype.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "interrupt.h"
#include "lib.h"
#include "log.h"
#include "machine.h"
#include "resources.h"
#include "sound.h"
#include "ui.h"
#include "uiactions.h"
#include "vsync.h"

#include "menu_common.h"
#include "uimenu.h"
#include "uimsgbox.h"

#include "vbui.h"

int sdl_menu_state = 0;
int sdl_pause_state = 0;
video_canvas_t *sdl_active_canvas = NULL;
void (*sdl_ui_set_menu_params)(int index, menu_draw_t *menu_draw) = NULL;

static menu_draw_t menu_draw = { .max_text_x = VBUI_COLS, .max_text_y = VBUI_ROWS };
static menufont_t menu_font = { NULL, NULL, 8, 8 };
static ui_menu_entry_t *main_menu = NULL;
static uint8_t *draw_buffer_backup = NULL;
static unsigned int backup_w, backup_h;
static int menu_open = 0;
static int changed = 0;
/* Current colours of the SDL drawing primitives (sdl_ui_print and friends). */
static uint8_t prim_fg = VBUI_TEXT;
static int prim_rev = 0;

void vbui_mark_changed(void)
{
    changed = 1;
}

int vbui_is_open(void)
{
    return menu_open;
}

/* ------------------------------------------------------------------ */
/* How an item looks                                                   */

typedef struct {
    const char *value;   /* text in the value column, or NULL */
    char value_buf[64];
    int tick;            /* radio / other toggle selected */
    int sub;             /* opens a submenu */
    int na;              /* shown dimmed, can't be activated */
    int header;          /* section header */
    int text;            /* plain text, not selectable */
} item_view_t;

static const char *itemdata_for_action(ui_menu_entry_t *item)
{
    static char buf[32];
    const char *sval = NULL;
    int ival = 0;

    if (item->action <= ACTION_NONE) {
        return NULL;
    }
    if (item->displayed != NULL) {
        return item->displayed(item);
    }
    switch (item->type) {
        case MENU_ENTRY_RESOURCE_TOGGLE:
            if (resources_get_int(item->resource, &ival) == 0) {
                return ival ? sdl_menu_text_tick : NULL;
            }
            return sdl_menu_text_unknown;
        case MENU_ENTRY_OTHER_TOGGLE:
            if (item->checked != NULL) {
                return item->checked(item) ? sdl_menu_text_tick : NULL;
            }
            return NULL;
        case MENU_ENTRY_RESOURCE_RADIO:
            if (resources_query_type(item->resource) == RES_INTEGER) {
                if (resources_get_int(item->resource, &ival) == 0 && vice_ptr_to_int(item->data) == ival) {
                    return sdl_menu_text_tick;
                }
            } else if (resources_get_string(item->resource, &sval) == 0) {
                if (sval != NULL && item->data != NULL && strcmp((const char *)item->data, sval) == 0) {
                    return sdl_menu_text_tick;
                }
            }
            return NULL;
        case MENU_ENTRY_RESOURCE_INT:
            if (resources_get_int(item->resource, &ival) == 0) {
                snprintf(buf, sizeof buf, "%d", ival);
                return buf;
            }
            return sdl_menu_text_unknown;
        case MENU_ENTRY_RESOURCE_STRING:
            if (resources_get_string(item->resource, &sval) == 0) {
                return sval;
            }
            return sdl_menu_text_unknown;
        default:
            return NULL;
    }
}

static void item_view(ui_menu_entry_t *item, item_view_t *v)
{
    const char *data;
    int istoggle;

    memset(v, 0, sizeof *v);
    if (item->type == MENU_ENTRY_TEXT) {
        if (vice_ptr_to_int(item->data) != 0) {
            v->header = 1;
        } else {
            v->text = 1;
        }
        return;
    }
    data = (item->callback != NULL) ? item->callback(0, item->data) : itemdata_for_action(item);
    if (item->status == MENU_STATUS_NA || item->status == MENU_STATUS_INACTIVE) {
        v->na = 1;
    }
    if (data != NULL && strcmp(data, MENU_NOT_AVAILABLE_STRING) == 0) {
        v->na = 1;
        v->value = "N/A";
        return;
    }
    istoggle = item->type == MENU_ENTRY_RESOURCE_TOGGLE || item->type == MENU_ENTRY_RESOURCE_RADIO
               || item->type == MENU_ENTRY_OTHER_TOGGLE;
    if (item->type == MENU_ENTRY_RESOURCE_TOGGLE) {
        v->value = (data != NULL && data[0] == MENU_CHECKMARK_CHECKED_STRING[0]) ? "On" : (data == NULL ? "Off" : data);
        return;
    }
    if (istoggle) {
        v->tick = (data != NULL && data[0] == MENU_CHECKMARK_CHECKED_STRING[0]);
        return;
    }
    if (item->type == MENU_ENTRY_SUBMENU || item->type == MENU_ENTRY_DYNAMIC_SUBMENU) {
        v->sub = 1;
        /* "\x03\x04" (MENU_SUBMENU_STRING), optionally followed by the current value */
        if (data != NULL && data[0] == UIFONT_SUBMENULEFT_CHAR) {
            data += 2;
        }
    }
    if (data != NULL) {
        while (*data == ' ') {
            data++;
        }
        if (*data == 0) {
            data = NULL;
        } else if (data[0] == MENU_EXIT_UI_STRING[0] && data[1] == 0) {
            data = NULL;
        }
    }
    if (data != NULL) {
        strncpy(v->value_buf, data, sizeof v->value_buf - 1);
        v->value = v->value_buf;
    }
}

static int is_selectable(ui_menu_entry_t *item)
{
    return item->type != MENU_ENTRY_TEXT;
}

/* ------------------------------------------------------------------ */
/* Drawing                                                             */

static void draw_item(ui_menu_entry_t *item, int y, int cursor)
{
    item_view_t v;
    int label_max, vlen = 0, right, n;
    uint8_t col;

    vbui_fill(1, y, VBUI_COLS - 2, SC_SPACE, VBUI_TEXT);
    if (item->string == NULL) {
        return;
    }
    item_view(item, &v);
    if (v.header) {
        vbui_fill(1, y, VBUI_COLS - 2, SC_HLINE, VBUI_FRAME);
        n = vbui_print(4, y, item->string, VBUI_HEADER, VBUI_COLS - 8);
        vbui_put(3, y, SC_SPACE, VBUI_HEADER);
        vbui_put(4 + n, y, SC_SPACE, VBUI_HEADER);
        return;
    }
    if (v.text) {
        vbui_print(3, y, item->string, VBUI_DIM, VBUI_COLS - 4);
        return;
    }
    col = v.na ? VBUI_DIM : VBUI_TEXT;
    if (v.tick) {
        vbui_put(1, y, SC_CHECK, VBUI_TICK);
    }
    right = VBUI_COLS - 2;           /* last item column */
    if (v.sub) {
        vbui_put(right, y, '>', col);
        right -= 2;
    }
    if (v.value != NULL) {
        vlen = (int)strlen(v.value);
        if (vlen > 20) {
            vlen = 20;
        }
    }
    label_max = right - 3 + 1 - (vlen ? vlen + 1 : 0);
    vbui_print(3, y, item->string, col, label_max);
    if (vlen) {
        vbui_print(right - vlen + 1, y, v.value, v.na ? VBUI_DIM : VBUI_VALUE, vlen);
    }
    if (cursor) {
        vbui_reverse(1, y, VBUI_COLS - 2, VBUI_CURSOR);
    }
}

static const char *menu_key_name(void)
{
    extern int vbui_menu_key_usage;
    static char buf[8];
    int u = vbui_menu_key_usage;

    if (u >= 0x3a && u <= 0x45) {
        snprintf(buf, sizeof buf, "F%d", u - 0x3a + 1);
        return buf;
    }
    switch (u) {
        case 0x46: return "PRTSC";
        case 0x47: return "SCRLK";
        case 0x48: return "PAUSE";
        case 0x65: return "MENU";
        default: return "?";
    }
}

static const char *help_line(void)
{
    static char buf[48];

    snprintf(buf, sizeof buf, "RETURN=Select  STOP=Back  %s=Exit", menu_key_name());
    return buf;
}

static void draw_menu(ui_menu_entry_t *menu, const char *title, int num, int offset, int cur)
{
    int i;

    vbui_page(title, help_line());
    for (i = 0; i < VBUI_ITEM_ROWS && offset + i < num; i++) {
        draw_item(&menu[offset + i], VBUI_ITEM_Y + i, offset + i == cur);
    }
    /* "There is more": in the frame's top and bottom line, not beside an
     * item, where the mark stood right behind the item's value ("Onv"). */
    if (offset > 0) {
        vbui_put(VBUI_COLS - 3, VBUI_ITEM_Y - 1, SC_UP, VBUI_TITLE);
    }
    if (offset + VBUI_ITEM_ROWS < num) {
        vbui_put(VBUI_COLS - 3, VBUI_ITEM_Y + VBUI_ITEM_ROWS, 0x16, VBUI_TITLE);
    }
    vbui_present();
}

/* ------------------------------------------------------------------ */
/* Running a menu                                                      */

static ui_menu_retval_t menu_display(ui_menu_entry_t *menu, const char *title);

static ui_menu_retval_t item_activate(ui_menu_entry_t *item)
{
    const char *p = NULL;

    if (item->status == MENU_STATUS_INACTIVE || item->status == MENU_STATUS_NA) {
        return MENU_RETVAL_DEFAULT;
    }
    switch (item->type) {
        case MENU_ENTRY_OTHER:
        case MENU_ENTRY_OTHER_TOGGLE:
        case MENU_ENTRY_DIALOG:
        case MENU_ENTRY_RESOURCE_TOGGLE:
        case MENU_ENTRY_RESOURCE_RADIO:
        case MENU_ENTRY_RESOURCE_INT:
        case MENU_ENTRY_RESOURCE_STRING:
            changed = 1;
            if (item->callback != NULL) {
                p = item->callback(1, item->data);
            } else if (item->action > ACTION_NONE) {
                ui_action_trigger(item->action);
                p = item->activated;
            }
            if (p != NULL && strcmp(sdl_menu_text_exit_ui, p) == 0) {
                return MENU_RETVAL_EXIT_UI;
            }
            break;
        case MENU_ENTRY_SUBMENU:
        case MENU_ENTRY_DYNAMIC_SUBMENU:
            /* Dynamic submenus are rebuilt by their callback first. */
            if (item->callback != NULL) {
                item->callback(1, item->data);
            }
            return menu_display((ui_menu_entry_t *)item->data, item->string);
        default:
            break;
    }
    return MENU_RETVAL_DEFAULT;
}

static ui_menu_retval_t menu_display(ui_menu_entry_t *menu, const char *title)
{
    static int main_cur = -1, main_offset = 0;
    int num = 0, cur = 0, offset = 0, i, step;
    ui_menu_retval_t ret = MENU_RETVAL_DEFAULT;

    if (menu == NULL) {
        return MENU_RETVAL_EXIT_UI;
    }
    while (menu[num].string != NULL) {
        num++;
    }
    if (num == 0) {
        return MENU_RETVAL_DEFAULT;
    }
    while (cur < num - 1 && !is_selectable(&menu[cur])) {
        cur++;
    }
    if (menu == main_menu && main_cur >= 0 && main_cur < num) {
        cur = main_cur;
        offset = main_offset;
    }
    for (;;) {
        vbui_key_t k;

        if (cur < offset) {
            offset = cur;
        }
        if (cur >= offset + VBUI_ITEM_ROWS) {
            offset = cur - VBUI_ITEM_ROWS + 1;
        }
        /* show the section header above the first item */
        if (offset > 0 && cur == offset && !is_selectable(&menu[offset - 1])) {
            offset--;
        }
        draw_menu(menu, title, num, offset, cur);
        k = vbui_wait_key();
        switch (k.kind) {
            case VBK_UP:
            case VBK_DOWN:
                step = (k.kind == VBK_UP) ? -1 : 1;
                i = cur;
                do {
                    i = (i + step + num) % num;
                } while (!is_selectable(&menu[i]) && i != cur);
                cur = i;
                break;
            case VBK_PGUP:
            case VBK_PGDN:
                step = (k.kind == VBK_PGUP) ? -1 : 1;
                for (i = 0; i < VBUI_ITEM_ROWS - 1; i++) {
                    int n = cur + step;
                    while (n >= 0 && n < num && !is_selectable(&menu[n])) {
                        n += step;
                    }
                    if (n < 0 || n >= num) {
                        break;
                    }
                    cur = n;
                }
                break;
            case VBK_HOME:
                cur = 0;
                while (cur < num - 1 && !is_selectable(&menu[cur])) {
                    cur++;
                }
                offset = 0;
                break;
            case VBK_END:
                cur = num - 1;
                while (cur > 0 && !is_selectable(&menu[cur])) {
                    cur--;
                }
                break;
            case VBK_RIGHT:
                if (menu[cur].type != MENU_ENTRY_SUBMENU && menu[cur].type != MENU_ENTRY_DYNAMIC_SUBMENU) {
                    break;
                }
                /* fall through */
            case VBK_SELECT:
                if (item_activate(&menu[cur]) == MENU_RETVAL_EXIT_UI) {
                    ret = MENU_RETVAL_EXIT_UI;
                    goto out;
                }
                break;
            case VBK_EXIT:
                ret = MENU_RETVAL_EXIT_UI;
                goto out;
            case VBK_BACK:
            case VBK_LEFT:
            case VBK_DEL:
                goto out;
            case VBK_CHAR:
                /* jump to the next item starting with that letter */
                for (i = 1; i <= num; i++) {
                    int n = (cur + i) % num;
                    if (is_selectable(&menu[n]) && menu[n].string != NULL
                        && tolower((unsigned char)menu[n].string[0]) == tolower((int)k.ch)) {
                        cur = n;
                        break;
                    }
                }
                break;
            default:
                break;
        }
    }
out:
    if (menu == main_menu) {
        main_cur = cur;
        main_offset = offset;
    }
    return ret;
}

/* ------------------------------------------------------------------ */
/* Opening and closing                                                 */


static void vbui_trap(uint16_t addr, void *data)
{
    video_canvas_t *c = vb_active_canvas();

    sdl_active_canvas = c;
    sdl_ui_create_draw_buffer_backup();
    vsync_suspend_speed_eval();
    sound_suspend();
    sdl_menu_state = 1;
    changed = 0;
    vbui_input_open();

    if (data == NULL) {
        menu_display(main_menu, "Main menu");
    } else {
        /* One entry, by a key of its own: what it does is no setting to save. */
        item_activate((ui_menu_entry_t *)data);
        changed = 0;
    }

    vbui_input_close();
    sdl_menu_state = 0;
    menu_open = 0;
    /* "Save settings on exit"; the explicit "Save settings" item saves
     * at any time. A failed save is shown before the C64 comes back. */
    if (changed && vbui_autosave && vbui_save_settings() < 0) {
        message_box("Save settings", "Could not save the settings. See the VICE log (System info).", MESSAGE_OK);
    }
    if (!vsync_get_warp_mode()) {
        sound_resume();
    }
    sdl_ui_restore_draw_buffer_backup();
    sdl_ui_destroy_draw_buffer_backup();
    if (c != NULL) {
        video_canvas_refresh_all(c);
    }
    if (sdl_pause_state) {
        sdl_pause_state = 0;
        ui_pause_enable();
    }
}

void vbui_open_menu(void)
{
    if (menu_open || main_menu == NULL) {
        return;
    }
    menu_open = 1;
    sdl_pause_state = ui_pause_active();
    if (sdl_pause_state) {
        ui_pause_disable();
    }
    interrupt_maincpu_trigger_trap(vbui_trap, NULL);
}

void vbui_open_item(const struct ui_menu_entry_s *item)
{
    if (menu_open || main_menu == NULL || item == NULL) {
        return;
    }
    menu_open = 1;
    sdl_pause_state = ui_pause_active();
    if (sdl_pause_state) {
        ui_pause_disable();
    }
    interrupt_maincpu_trigger_trap(vbui_trap, (void *)item);
}

void sdl_ui_activate(void)
{
    vbui_open_menu();
}

/* ------------------------------------------------------------------ */
/* The rest of the SDL engine API, for menu definitions that use it.  */

void sdl_ui_set_main_menu(const ui_menu_entry_t *menu)
{
    main_menu = (ui_menu_entry_t *)menu;
}

ui_menu_entry_t *sdl_ui_get_main_menu(void)
{
    return main_menu;
}

menu_draw_t *sdl_ui_get_menu_param(void)
{
    return &menu_draw;
}

menufont_t *sdl_ui_get_menu_font(void)
{
    return &menu_font;
}

ui_menu_retval_t sdl_ui_external_menu_activate(ui_menu_entry_t *item)
{
    if (item && (item->type == MENU_ENTRY_SUBMENU || item->type == MENU_ENTRY_DYNAMIC_SUBMENU)) {
        return menu_display((ui_menu_entry_t *)item->data, item->string);
    }
    return MENU_RETVAL_DEFAULT;
}

uint8_t *sdl_ui_get_draw_buffer(void)
{
    return draw_buffer_backup;
}

void sdl_ui_create_draw_buffer_backup(void)
{
    video_canvas_t *c = sdl_active_canvas;

    if (c == NULL || c->draw_buffer == NULL || draw_buffer_backup != NULL) {
        return;
    }
    backup_w = c->draw_buffer->draw_buffer_pitch;
    backup_h = c->draw_buffer->draw_buffer_height;
    draw_buffer_backup = lib_malloc((size_t)backup_w * backup_h);
    memcpy(draw_buffer_backup, c->draw_buffer->draw_buffer, (size_t)backup_w * backup_h);
}

void sdl_ui_restore_draw_buffer_backup(void)
{
    video_canvas_t *c = sdl_active_canvas;

    if (c != NULL && draw_buffer_backup != NULL && c->draw_buffer != NULL
        && backup_w == c->draw_buffer->draw_buffer_pitch && backup_h == c->draw_buffer->draw_buffer_height) {
        memcpy(c->draw_buffer->draw_buffer, draw_buffer_backup, (size_t)backup_w * backup_h);
    }
}

void sdl_ui_destroy_draw_buffer_backup(void)
{
    lib_free(draw_buffer_backup);
    draw_buffer_backup = NULL;
}

void sdl_ui_activate_pre_action(void)
{
    vsync_suspend_speed_eval();
    sound_suspend();
    sdl_menu_state = 1;
}

void sdl_ui_activate_post_action(void)
{
    sdl_menu_state = 0;
    if (!vsync_get_warp_mode()) {
        sound_resume();
    }
}

void sdl_ui_init_draw_params(video_canvas_t *canvas)
{
}

void sdl_ui_refresh(void)
{
    vbui_present();
}

void sdl_ui_reverse_colors(void)
{
    prim_rev = !prim_rev;
}

int sdl_ui_set_cursor_colors(void)
{
    prim_rev = 1;
    return 0;
}

int sdl_ui_reset_cursor_colors(uint8_t color)
{
    prim_rev = 0;
    return 0;
}

int sdl_ui_set_tickmark_colors(int state)
{
    return 0;
}

int sdl_ui_reset_tickmark_colors(uint8_t color)
{
    return 0;
}

int sdl_ui_set_toggle_colors(int state)
{
    return 0;
}

int sdl_ui_set_default_colors(void)
{
    prim_fg = VBUI_TEXT;
    prim_rev = 0;
    return 0;
}

void sdl_ui_putchar(uint8_t c, int pos_x, int pos_y)
{
    vbui_put(pos_x, pos_y, (uint8_t)(vbui_ascii_to_sc(c) | (prim_rev ? 0x80 : 0)), prim_fg);
}

int sdl_ui_print(const char *text, int pos_x, int pos_y)
{
    if (text == NULL) {
        return 0;
    }
    if (pos_x >= VBUI_COLS || pos_y >= VBUI_ROWS) {
        return -1;
    }
    return prim_rev ? vbui_print_rev(pos_x, pos_y, text, prim_fg, -1) : vbui_print(pos_x, pos_y, text, prim_fg, -1);
}

int sdl_ui_print_eol(int pos_x, int pos_y)
{
    if (pos_x >= VBUI_COLS || pos_y >= VBUI_ROWS) {
        return -1;
    }
    vbui_fill(pos_x, pos_y, VBUI_COLS - pos_x, (uint8_t)(SC_SPACE | (prim_rev ? 0x80 : 0)), prim_fg);
    return VBUI_COLS - pos_x;
}

int sdl_ui_print_center(const char *text, int pos_y)
{
    int len;

    if (text == NULL) {
        return 0;
    }
    len = (int)strlen(text);
    if (len == 0 || len > VBUI_COLS) {
        return len == 0 ? 0 : -1;
    }
    return sdl_ui_print(text, (VBUI_COLS - len) / 2, pos_y) + (VBUI_COLS - len) / 2;
}

int sdl_ui_display_title(const char *title)
{
    vbui_page(title, help_line());
    return VBUI_COLS;
}

void sdl_ui_clear(void)
{
    vbui_cls();
}

void sdl_ui_invert_char(int pos_x, int pos_y)
{
    vbui_reverse(pos_x, pos_y, 1, prim_fg);
}

void sdl_ui_scroll_screen_up(void)
{
    memmove(vbui_scr[0], vbui_scr[1], sizeof vbui_scr - sizeof vbui_scr[0]);
    memmove(vbui_colr[0], vbui_colr[1], sizeof vbui_colr - sizeof vbui_colr[0]);
    vbui_fill(0, VBUI_ROWS - 1, VBUI_COLS, SC_SPACE, VBUI_TEXT);
}

void sdl_ui_display_cursor(int pos, int old_pos)
{
}

ui_menu_action_t sdl_ui_menu_poll_input(void)
{
    vbui_key_t k = vbui_wait_key();

    switch (k.kind) {
        case VBK_UP: return MENU_ACTION_UP;
        case VBK_DOWN: return MENU_ACTION_DOWN;
        case VBK_LEFT: return MENU_ACTION_LEFT;
        case VBK_RIGHT: return MENU_ACTION_RIGHT;
        case VBK_SELECT: return MENU_ACTION_SELECT;
        case VBK_BACK: return MENU_ACTION_CANCEL;
        case VBK_EXIT: return MENU_ACTION_EXIT;
        case VBK_PGUP: return MENU_ACTION_PAGEUP;
        case VBK_PGDN: return MENU_ACTION_PAGEDOWN;
        case VBK_HOME: return MENU_ACTION_HOME;
        case VBK_END: return MENU_ACTION_END;
        default: return MENU_ACTION_NONE;
    }
}

void sdl_ui_menu_shutdown(void)
{
    sdl_ui_destroy_draw_buffer_backup();
}

void sdl_ui_menu_item_activate_by_action(int action)
{
}

void sdl_ui_menu_item_set_status_by_action(int action, ui_menu_status_type_t status)
{
}

void sdl_ui_activate_item_action(ui_action_map_t *map)
{
}

void sdl_ui_toggle_resource_action(ui_action_map_t *map)
{
    int value;

    /* as VICE's SDL engine: the resource name is the map's data */
    if (map != NULL && map->data != NULL) {
        resources_toggle((const char *)map->data, &value);
    }
    ui_action_finish(map != NULL ? map->action : ACTION_NONE);
}

const char *sdl_ui_menu_video_slider_helper(int activated, ui_callback_data_t param, const char *resource_name, const int min, const int max)
{
    return sdl_ui_menu_slider_helper(activated, param, resource_name, min, max);
}
