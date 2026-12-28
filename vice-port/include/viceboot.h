/*
 * viceboot.h - the devices the VICEBOOT kernel offers VICE (Phase 9, ADR 0018).
 *
 * Kept in sync with kernel/src/user/dev.rs. GPL-2.0-or-later (part of the
 * VICE port).
 *
 *   /dev/vbvideo  ioctl VB_IOC_PRESENT: show a frame of 0x00RRGGBB pixels;
 *                 the kernel scales it to the screen (Phase 5 pipeline).
 *                 ioctl VB_IOC_READY: the READY prompt appeared (boot time).
 *   /dev/vbaudio  write(): interleaved 16-bit stereo PCM, blocks until queued;
 *                 ioctl VB_IOC_AUDIO_SPACE: free space in frames;
 *                 ioctl VB_IOC_AUDIO_RATE: sample rate in Hz;
 *                 ioctl VB_IOC_AUDIO_LATENCY(arg = frames): the queue limit.
 *                 ioctl VB_IOC_AUDIO_VOLUME / _MUTE / _OUTPUT: sound card
 *                 volume, mute and output jack (codec amps and pins, ADR 0023);
 *                 ioctl VB_IOC_AUDIO_OUTPUT_INFO(index): key = codec << 8 | pin,
 *                 device (0 line out, 1 speaker, 2 headphones) in bits 17:16.
 *                 ioctl VB_IOC_KLOG(struct vb_buf *): the newest kernel log
 *                 text (system info, log viewer); returns its length.
 *                 ioctl VB_IOC_NET_STATE: VB_NET_NONE / _OFF / _PRESENT
 *                 (ADR 0034: notice on a PC without a network card).
 *   /dev/vbinput  read(): struct vb_event records, non-blocking (0 = none).
 *                 ioctl VB_IOC_INPUT_MODE(0 = C64, 1 = settings UI): in UI
 *                 mode every key arrives as VB_EV_HOSTKEY with its character,
 *                 and the mouse is reported (the menu itself uses only the
 *                 keyboard, ADR 0019 addendum 1).
 *                 ioctl VB_IOC_KEYMAP(VB_KEYMAP_* | layout << 8).
 *                 ioctl VB_IOC_JOYMAP(1 = first pad on control port 1).
 *                 ioctl VB_IOC_MOUSE(1 = mouse events in C64 mode too, for
 *                 VICE's mouse emulation: 1351, NEOS, paddles, ...).
 */
#ifndef VICEBOOT_DEVICES_H
#define VICEBOOT_DEVICES_H

#include <stdint.h>

#define VB_DEV_VIDEO "/dev/vbvideo"
#define VB_DEV_AUDIO "/dev/vbaudio"
#define VB_DEV_INPUT "/dev/vbinput"

#define VB_IOC_PRESENT        0x56420001u
#define VB_IOC_SCREEN_INFO    0x56420002u
#define VB_IOC_READY          0x56420003u  /* arg = frame: BASIC's READY. is on screen */
#define VB_IOC_AUDIO_SPACE    0x56420010u
#define VB_IOC_AUDIO_RATE     0x56420011u
#define VB_IOC_AUDIO_LATENCY  0x56420012u
#define VB_IOC_AUDIO_VOLUME   0x56420013u  /* arg = 0..100: sound card volume */
#define VB_IOC_AUDIO_MUTE     0x56420014u  /* arg = 0/1 */
#define VB_IOC_AUDIO_OUTPUT   0x56420015u  /* arg = 0 (all) or a key from OUTPUT_INFO */
#define VB_IOC_AUDIO_OUTPUT_INFO 0x56420016u /* arg = index: key | device << 16, -1 past the end */
#define VB_IOC_INPUT_MODE     0x56420020u
#define VB_IOC_KEYMAP         0x56420021u
#define VB_IOC_JOYMAP         0x56420022u
#define VB_IOC_MOUSE          0x56420023u  /* 1 = mouse events in C64 mode too (VICE "Mouse") */
#define VB_IOC_KLOG           0x56420030u
#define VB_IOC_NET_STATE      0x56420031u

/* Real disk drives on a USB adapter (ADR 0031): a ZoomFloppy or another board
 * with the xum1541 firmware, or an XU1541. The file exists only while an
 * adapter is there. Errors: ENXIO no drive answered, ENODEV the adapter is
 * gone, ETIMEDOUT the drive did not finish and the bus was reset.
 * opencbm_vb.c wraps these as the OpenCBM functions VICE calls. */
#define VB_DEV_IEC            "/dev/iec0"
#define VB_IOC_IEC_INFO       0x56420040u  /* arg = uint8_t[4]: kind, firmware major, minor, drive seen */
#define VB_IOC_IEC_LISTEN     0x56420041u  /* arg = device | secondary << 8, also for the next three */
#define VB_IOC_IEC_TALK       0x56420042u
#define VB_IOC_IEC_OPEN       0x56420043u
#define VB_IOC_IEC_CLOSE      0x56420044u
#define VB_IOC_IEC_UNLISTEN   0x56420045u
#define VB_IOC_IEC_UNTALK     0x56420046u
#define VB_IOC_IEC_WRITE      0x56420047u  /* arg = struct vb_buf *; returns the bytes the drive took */
#define VB_IOC_IEC_READ       0x56420048u  /* arg = struct vb_buf *; returns the bytes read */
#define VB_IOC_IEC_EOI        0x56420049u  /* returns 1 if the last byte read came with EOI */
#define VB_IOC_IEC_RESET      0x5642004Au  /* resets every drive on the bus */
#define VB_IEC_XUM1541        1            /* VB_IOC_IEC_INFO kind: xum1541 firmware (ZoomFloppy) */
#define VB_IEC_XU1541         2
#define VB_IEC_MAX_IO         4096         /* most bytes in one read or write */

/* VB_IOC_NET_STATE */
#define VB_NET_NONE           0   /* no network card found */
#define VB_NET_OFF            1   /* switched off: nonet, or a driver stopped its chip */
#define VB_NET_PRESENT        2

/* video.c: VB_IOC_NET_STATE, asked once; -1 when not on VICEBOOT. */
int vb_net_state(void);

#define VB_KEYMAP_POSITIONAL  0u
#define VB_KEYMAP_SYMBOLIC    1u
#define VB_LAYOUT_US          0u
#define VB_LAYOUT_GERMAN      1u

struct vb_buf {
    uint64_t buf;  /* user address */
    uint64_t len;  /* bytes */
};

/* VB_IOC_PRESENT flags */
#define VB_PRESENT_ASPECT     0x1u  /* correct the pixel aspect */
#define VB_PRESENT_SCANLINES  0x2u
#define VB_PRESENT_NTSC       0x4u  /* NTSC pixel aspect instead of PAL */

struct vb_present {
    uint64_t pixels;       /* user address of the first pixel */
    uint32_t width;        /* pixels per row shown */
    uint32_t height;       /* rows */
    uint32_t pitch;        /* bytes per row in memory */
    uint32_t flags;        /* VB_PRESENT_* */
};

struct vb_screen_info {
    uint32_t width;
    uint32_t height;
};

/* struct vb_event.type */
#define VB_EV_KEY      1  /* C64 matrix key: a = row, b = column, c = VB_KEY_* */
#define VB_EV_RESTORE  2  /* c = 1 down, 0 up */
#define VB_EV_JOY      3  /* a = control port (1 or 2), value = VB_JOY_* bits */
#define VB_EV_HOSTKEY  4  /* a host key without a C64 meaning (UI mode: every key):
                            a = HID usage, b = VB_MOD_*, c = 1 down,
                            value = the character it types (Latin-1), 0 = none */
#define VB_EV_MOUSE    5  /* UI mode, or C64 mode with VB_IOC_MOUSE: value = dx (low 16 bits) | dy << 16, signed */
#define VB_EV_MOUSEBUTTON 6 /* (same) a = button (0 left, 1 right, 2 middle), c = 1 down */
#define VB_EV_WHEEL    7  /* UI mode: value = detents, + = up (signed) */

#define VB_MOD_SHIFT   0x01
#define VB_MOD_CTRL    0x02
#define VB_MOD_ALT     0x04
#define VB_MOD_ALTGR   0x08

#define VB_KEY_DOWN       0x01
#define VB_KEY_SHIFT_ON   0x10  /* press SHIFT with it (e.g. CRSR UP = SHIFT + CRSR DOWN) */
#define VB_KEY_SHIFT_OFF  0x20  /* release SHIFT while it is down */

#define VB_JOY_UP    0x01
#define VB_JOY_DOWN  0x02
#define VB_JOY_LEFT  0x04
#define VB_JOY_RIGHT 0x08
#define VB_JOY_FIRE  0x10

struct vb_event {
    uint8_t type;
    uint8_t a;
    uint8_t b;
    uint8_t c;
    uint32_t value;
};

#endif
