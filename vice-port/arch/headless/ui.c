/** \file   ui.c
 * \brief   Headless UI stuff
 *
 * \author  Marco van den Heuvel <blackystardust68@yahoo.com>
 * \author  Bas Wassink <b.wassink@ziggo.nl>
 * \author  Marcus Sutton <loggedoubt@gmail.com>
 */

/*
 * This file is part of VICE, the Versatile Commodore Emulator.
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
 *
 *  You should have received a copy of the GNU General Public License
 *  along with this program; if not, write to the Free Software
 *  Foundation, Inc., 59 Temple Place, Suite 330, Boston, MA
 *  02111-1307  USA.
 *
 */

#include "vice.h"

#include <stdio.h>
#include <string.h>

#ifdef UNIX_COMPILE
#include <unistd.h>
#endif

#ifdef MACOS_COMPILE
#include <objc/runtime.h>
#include <objc/message.h>
#include <CoreFoundation/CFString.h>
#endif

#include "debug_headless.h"
#include "archdep.h"

#include "autostart.h"
#include "cmdline.h"
#include "drive.h"
#include "interrupt.h"
#include "kbd.h"
#include "lib.h"
#include "log.h"
#include "machine.h"
#include "lightpen.h"
#include "resources.h"
#include "util.h"
#include "videoarch.h"
#include "vsync.h"
#include "vsyncapi.h"

#include "uiapi.h"
#include "uistatusbar.h"
#include "archdep.h"

/* for the fullscreen_capability() stub */
#include "fullscreen.h"

#include "ui.h"
#include "sound.h"
#include "viceboot.h"
#include "vbui/uimsgbox.h"
#include "vbui/vbui.h"


#include <fcntl.h>
#include <stdint.h>
#include <sys/ioctl.h>


/** \brief  Command line options shared between emu's, include VSID
 */
static const cmdline_option_t cmdline_options_common[] =
{
    CMDLINE_LIST_END
};


/** \brief  Flag indicating pause mode
 */
static int is_paused = 0;


/** \brief  Stub to satisfy the various $videochip-resources.c files
 *
 * \param[in]   cap_fullscreen  unused
 */
void fullscreen_capability(struct cap_fullscreen_s *cap_fullscreen)
{
    /* printf("%s\n", __func__); */

    return;
}


/** \brief  Initialize command line options (generic)
 *
 * \return  0 on success, -1 on failure
 */
int ui_cmdline_options_init(void)
{
    /* printf("%s\n", __func__); */

    if (cmdline_register_options(cmdline_options_common) < 0) {
        return -1;
    }
    return vbui_cmdline_options_init();
}


/** \brief  Display a generic file chooser dialog
 *
 * \param[in]   format  format string for the dialog's title
 *
 * \return  a copy of the chosen file's name; free it with lib_free()
 *
 * \note    This is currently only called by event_playback_attach_image()
 *
 * \warning This function is unimplemented and will intentionally crash
 *          VICE if it is called.
 */
char *ui_get_file(const char *format, ...)
{
    /* printf("%s\n", __func__); */

    /*
     * Also not called when trying to play back events, at least, I've never
     * seen this called.
     */
    NOT_IMPLEMENTED();
    return NULL;
}


/** \brief  Initialize Gtk3/GLib
 *
 * \param[in]   argc    pointer to main()'s argc
 * \param[in]   argv    main()'s argv
 *
 */
void ui_init_with_args(int *argc, char **argv)
{
    log_verbose(LOG_DEFAULT, "Initialising headless ui with args");
    /* On VICEBOOT the binary monitor listens on all interfaces by default
     * (SPEC §5: development tools reach it on TCP 6502). As a default, not a
     * command-line option, so that turning it off in the settings menu is
     * saved and kept (ADR 0019). Called after the defaults are set and
     * before the settings file is read. */
    if (access(VB_DEV_VIDEO, F_OK) == 0) {
        resources_set_default_string("BinaryMonitorServerAddress", (char *)"ip4://0.0.0.0:6502");
        resources_set_default_int("BinaryMonitorServer", 1);
        resources_set_string("BinaryMonitorServerAddress", "ip4://0.0.0.0:6502");
        resources_set_int("BinaryMonitorServer", 1);
        /* VICE's text monitor over telnet: off by default (no password, like
         * the binary monitor); when switched on, reachable from the LAN. */
        resources_set_default_string("MonitorServerAddress", (char *)"ip4://0.0.0.0:6510");
        resources_set_string("MonitorServerAddress", "ip4://0.0.0.0:6510");
        /* VICE writes printer output (print.dump, prngfx000.bmp) and other
         * relative paths to its working directory; "/" is the read-only
         * ramdisk. /output is on the boot partition (RAM after an ISO boot). */
        if (chdir("/output") != 0) {
            log_warning(LOG_DEFAULT, "VICEBOOT: no /output folder: printer output can't be saved");
        }
    }
}


/** \brief  Initialize Gtk3/GLib
 *
 * \return  0 on success, -1 on failure
 */
/* ---------------------------------------------------------------------
 * VICEBOOT sound device (Phase 9, ADR 0018): 16-bit PCM to /dev/vbaudio,
 * which queues it for the HD Audio driver (ADR 0015). Writes block while the
 * queue is full, and the free space is reported, so VICE can use the sound
 * device as its timing source.
 */

static int vb_audio_fd = -1;
static int vb_audio_channels = 1;
static int16_t vb_stereo[2 * 4096];

static int vb_sound_init(const char *param, int *speed, int *fragsize, int *fragnr, int *channels)
{
    int rate;

    vb_audio_fd = open(VB_DEV_AUDIO, O_WRONLY);
    if (vb_audio_fd < 0) {
        log_warning(LOG_DEFAULT, "VICEBOOT: %s not available", VB_DEV_AUDIO);
        return -1;
    }
    rate = ioctl(vb_audio_fd, VB_IOC_AUDIO_RATE, 0);
    if (rate > 0) {
        *speed = rate;
    }
    if (*channels < 1 || *channels > 2) {
        *channels = 1;
    }
    vb_audio_channels = *channels;
    /* The kernel queues at most this much (40 ms at 48 kHz by default). */
    if (*fragsize <= 0 || *fragsize > 2048) {
        *fragsize = 480;
    }
    if (*fragnr < 2) {
        *fragnr = 4;
    }
    ioctl(vb_audio_fd, VB_IOC_AUDIO_LATENCY, (unsigned long)(*fragsize * *fragnr));
    log_message(LOG_DEFAULT, "VICEBOOT: sound %d Hz, %d channel(s), %d x %d frames", *speed, *channels, *fragnr, *fragsize);
    return 0;
}

static int vb_sound_write(int16_t *pbuf, size_t nr)
{
    size_t frames, done = 0;

    if (vb_audio_fd < 0) {
        return 0;
    }
    if (vb_audio_channels == 2) {
        return write(vb_audio_fd, pbuf, nr * sizeof(int16_t)) < 0 ? -1 : 0;
    }
    /* Mono: the same sample on both channels. */
    frames = nr;
    while (done < frames) {
        size_t n = frames - done, i;
        if (n > 4096) {
            n = 4096;
        }
        for (i = 0; i < n; i++) {
            vb_stereo[2 * i] = vb_stereo[2 * i + 1] = pbuf[done + i];
        }
        if (write(vb_audio_fd, vb_stereo, n * 2 * sizeof(int16_t)) < 0) {
            return -1;
        }
        done += n;
    }
    return 0;
}

static int vb_sound_bufferspace(void)
{
    int n = vb_audio_fd < 0 ? 0 : ioctl(vb_audio_fd, VB_IOC_AUDIO_SPACE, 0);
    return n < 0 ? 0 : n;
}

static void vb_sound_close(void)
{
    if (vb_audio_fd >= 0) {
        close(vb_audio_fd);
        vb_audio_fd = -1;
    }
}

static const sound_device_t vb_sound_device = {
    "viceboot",
    vb_sound_init,
    vb_sound_write,
    NULL,
    NULL,
    vb_sound_bufferspace,
    vb_sound_close,
    NULL,
    NULL,
    1,
    2,
    true
};

int ui_init(void)
{
    log_verbose(LOG_DEFAULT, "Initialising VICEBOOT ui");
    /* Selected with -sounddev viceboot. */
    sound_register_device(&vb_sound_device);

    return 0;
}


/** \brief  Finalize initialization after creating the main window(s)
 *
 * \note    This function exists for compatibility with other UIs,
 *          but could perhaps be used to activate fullscreen from the
 *          command-line or saved settings file (as it is in WinVICE.)
 *
 * \return  0 on success, -1 on failure
 */
int ui_init_finalize(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */
    vbui_init();
    return 0;
}


/** \brief  Display a dialog box in response to a CPU jam
 *
 * \param[in]   format  format string for the message to display
 *
 * \return  the action the user selected in response to the jam
 */
ui_jam_action_t ui_jam_dialog(const char *format, ...)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */

    va_list args;
    char *buffer;
#if 0
    int result;
#endif
    va_start(args, format);
    buffer = lib_mvsprintf(format, args);
    va_end(args);

    log_warning(LOG_DEFAULT, "%s", buffer);

    lib_free(buffer);

    /* the headless UI ignores this */
    return MACHINE_JAM_ACTION_QUIT; /* quit emulator */
}

static int save_resources_on_exit;

static int set_save_resources_on_exit(int val, void *param)
{
    save_resources_on_exit = val ? 1 : 0;

    return 0;
}

static resource_int_t resources_int[] = {
    { "SaveResourcesOnExit", 0, RES_EVENT_NO, NULL,
      &save_resources_on_exit, set_save_resources_on_exit, NULL },
    RESOURCE_INT_LIST_END
};

/** \brief  Initialize resources related to the UI in general
 *
 * \return  0 on success, -1 on failure
 */
int ui_resources_init(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */
    if (resources_register_int(resources_int) < 0) {
        return -1;
    }

    return vbui_resources_init();
}


/** \brief  Clean up memory used by VICE resources
 */
void ui_resources_shutdown(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */
}

/** \brief Clean up memory used by the UI system itself
 */
void ui_shutdown(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */
}


/** \brief  Dispatch events pending in the GLib main context loop
 */
void ui_dispatch_events(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */
}

/** \brief  Display the "Do you want to extend the disk image to
 *          40-track format?" dialog
 *
 * \return  nonzero to extend the image, 0 otherwise
 *
 * \warning This function is not implemented and it will intentionally
 *          crash VICE if called.
 */
int ui_extend_image_dialog(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */

    /* FIXME: this dialog needs to be implemented. */
    NOT_IMPLEMENTED();
    return 0;
}


/** \brief  Display error message through the UI
 *
 * \param[in]   format  format string for the error
 */
void ui_error(const char *format, ...)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */

    char *buffer;
    va_list ap;

    va_start(ap, format);
    buffer = lib_mvsprintf(format, ap);
    va_end(ap);

    log_error(LOG_DEFAULT, "VICE Error: %s", buffer);
    if (vbui_is_open()) {
        message_box("Error", buffer, MESSAGE_OK);
    }
    lib_free(buffer);
}


/** \brief  Display a message through the UI
 *
 * \param[in]   format  format string for message
 */
void ui_message(const char *format, ...)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */

    char *buffer;
    va_list ap;

    va_start(ap, format);
    buffer = lib_mvsprintf(format, ap);
    va_end(ap);

    log_message(LOG_DEFAULT, "VICE Message: %s", buffer);
    if (vbui_is_open()) {
        message_box("VICE", buffer, MESSAGE_OK);
    }
    lib_free(buffer);
}


bool ui_pause_loop_iteration(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */
    /*
    ui_dispatch_next_event();
    archdep_usleep(10000);
    */
    return is_paused;
}


/** \brief  Keeps the ui events going while the emulation is paused
 *
 * \param[in]   addr    unused
 * \param[in]   data    unused
 */
static void pause_trap(uint16_t addr, void *data)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */
/*
    vsync_suspend_speed_eval();
    sound_suspend();

    while (ui_pause_loop_iteration());
*/
}


/** \brief  Get pause active state
 *
 * \return  boolean
 */
int ui_pause_active(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */

    return is_paused;
}


/** \brief  Pause emulation
 */
void ui_pause_enable(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */

    if (!ui_pause_active()) {
        is_paused = 1;
        interrupt_maincpu_trigger_trap(pause_trap, 0);
    }
}


/** \brief  Unpause emulation
 */
void ui_pause_disable(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */

    if (ui_pause_active()) {
        is_paused = 0;
    }
}

/* VICEBOOT: the pause action of VICE's menus (Phase 10). */
void ui_pause_toggle(void)
{
    if (ui_pause_active()) {
        ui_pause_disable();
    } else {
        ui_pause_enable();
    }
}


/** \brief  Send current light pen state to the emulator core for all windows
 */
void ui_update_lightpen(void)
{
    /* log_verbose(LOG_DEFAULT, "%s", __func__); */
}

void arch_ui_activate(void)
{
}

/* The UI action system (ui_action_trigger and friends) comes from
 * src/arch/shared/uiactions.c, built into libvbui.a (ADR 0019). */

/* FIXME: should there be a standard function with this name? */
video_canvas_t *ui_get_active_canvas(void)
{
    return vb_active_canvas();
}
