/*
 * opencbm_vb.c - the part of OpenCBM that VICE uses, on VICEBOOT (ADR 0031).
 *
 * VICE reaches real disk drives through 13 functions of the OpenCBM library
 * (src/opencbmlib.c, src/serial/realdevice.c). On VICEBOOT the kernel owns
 * the USB adapter (a ZoomFloppy or another xum1541, or an XU1541) and offers
 * the serial bus as /dev/iec0; each function here is one ioctl on it.
 *
 * Everything is at the level of the C64's KERNAL. Fast loaders and anything
 * else that needs exact timing between the C64 and the drive cannot work.
 *
 * The file includes no VICE header, so the test program
 * userland/iectests/iec.c is built with it as it is.
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */
#include <fcntl.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/ioctl.h>
#include <unistd.h>

#include "opencbm_vb.h"
#include "viceboot.h"

static int iec_fd = -1;
/* VICE asserts that the handle is not NULL. */
#define IEC_HANDLE ((void *)&iec_fd)

/* The open device file. VICE calls cbm_driver_open first (realdevice_enable), also
 * for a real drive in the saved settings (ktest-viceiec); opening on first use as
 * well keeps every function safe should a call come first, since the asserts that
 * would catch it are compiled out. Without an adapter cbm_driver_open fails and
 * VICE falls back to its file-system device; a call that still comes fails. */
static int iec(void)
{
    if (iec_fd < 0) {
        iec_fd = open(VB_DEV_IEC, O_RDWR);
    }
    return iec_fd;
}

int cbm_driver_open(void **f, int port)
{
    (void)port;
    if (iec() < 0) {
        return -1;
    }
    *f = IEC_HANDLE;
    return 0;
}

void cbm_driver_close(void *f)
{
    (void)f;
    if (iec_fd >= 0) {
        close(iec_fd);
    }
    iec_fd = -1;
}

const char *cbm_get_driver_name(int port)
{
    uint8_t info[4] = { 0, 0, 0, 0 };
    int fd = iec_fd >= 0 ? iec_fd : open(VB_DEV_IEC, O_RDWR);

    (void)port;
    if (fd >= 0) {
        ioctl(fd, VB_IOC_IEC_INFO, info);
        if (fd != iec_fd) {
            close(fd);
        }
    }
    switch (info[0]) {
        case VB_IEC_XUM1541:
            return "ZoomFloppy / xum1541 (VICEBOOT)";
        case VB_IEC_XU1541:
            return "XU1541 (VICEBOOT)";
        default:
            return "no USB adapter for drives";
    }
}

/* 0 = the drive answered. */
static int address(unsigned int request, unsigned char dev, unsigned char secadr)
{
    return ioctl(iec(), request, (unsigned long)(dev | secadr << 8)) < 0;
}

int cbm_listen(void *f, unsigned char dev, unsigned char secadr)
{
    (void)f;
    return address(VB_IOC_IEC_LISTEN, dev, secadr);
}

int cbm_talk(void *f, unsigned char dev, unsigned char secadr)
{
    (void)f;
    return address(VB_IOC_IEC_TALK, dev, secadr);
}

int cbm_open(void *f, unsigned char dev, unsigned char secadr, const void *fname, size_t len)
{
    int failed = address(VB_IOC_IEC_OPEN, dev, secadr);

    /* As OpenCBM: with a name, send it and end the command. VICE passes none
     * and sends the name itself. */
    if (!failed && len > 0) {
        failed = cbm_raw_write(f, fname, len) != (int)len;
        cbm_unlisten(f);
    }
    return failed;
}

int cbm_close(void *f, unsigned char dev, unsigned char secadr)
{
    (void)f;
    return address(VB_IOC_IEC_CLOSE, dev, secadr);
}

int cbm_unlisten(void *f)
{
    (void)f;
    return ioctl(iec(), VB_IOC_IEC_UNLISTEN, 0UL) < 0;
}

int cbm_untalk(void *f)
{
    (void)f;
    return ioctl(iec(), VB_IOC_IEC_UNTALK, 0UL) < 0;
}

/* Bytes moved, or -1. Longer data goes in pieces of VB_IEC_MAX_IO. */
static int transfer(unsigned int request, void *buf, size_t size)
{
    size_t done = 0;

    while (done < size) {
        struct vb_buf b;
        size_t want = size - done;
        int n;

        if (want > VB_IEC_MAX_IO) {
            want = VB_IEC_MAX_IO;
        }
        b.buf = (uint64_t)(uintptr_t)((char *)buf + done);
        b.len = want;
        n = ioctl(iec(), request, &b);
        if (n < 0) {
            return done > 0 ? (int)done : -1;
        }
        done += (size_t)n;
        if ((size_t)n < want) {
            break;
        }
    }
    return (int)done;
}

int cbm_raw_read(void *f, void *buf, size_t size)
{
    (void)f;
    return transfer(VB_IOC_IEC_READ, buf, size);
}

int cbm_raw_write(void *f, const void *buf, size_t size)
{
    (void)f;
    return transfer(VB_IOC_IEC_WRITE, (void *)(uintptr_t)buf, size);
}

int cbm_get_eoi(void *f)
{
    (void)f;
    return ioctl(iec(), VB_IOC_IEC_EOI, 0UL) > 0;
}

int cbm_reset(void *f)
{
    (void)f;
    return ioctl(iec(), VB_IOC_IEC_RESET, 0UL) < 0;
}
