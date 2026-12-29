// A real drive through /dev/iec0, used as VICE uses it: the OpenCBM functions
// of vice-port/vbui/opencbm_vb.c, one byte per call (ADR 0031). The kernel
// test tests/iec.rs puts a simulated adapter with a simulated drive behind the
// file and compares what this prints. The disk it expects: "TEST" (PRG, 1002
// bytes: $01 $08, then i * 7) and "NOTES" (SEQ, "HELLO").
//
// Without an adapter (and on Linux) it prints "no adapter" and exits with 2.

#include <stdio.h>
#include <string.h>

#include "opencbm_vb.h"

static void *f;

// What the KERNAL does for LOAD. Returns the length, -1 for "file not found".
static int load(unsigned char dev, const char *name, unsigned char *out, int max)
{
    int n = 0, found = 1;

    if (cbm_open(f, dev, 0, NULL, 0)) {
        return -2;
    }
    cbm_raw_write(f, name, strlen(name));
    cbm_unlisten(f);
    cbm_talk(f, dev, 0);
    while (n < max) {
        if (cbm_raw_read(f, out + n, 1) != 1) {
            found = 0;
            break;
        }
        n++;
        if (cbm_get_eoi(f)) {
            break;
        }
    }
    cbm_untalk(f);
    cbm_close(f, dev, 0);
    cbm_unlisten(f);
    return found ? n : -1;
}

static int save(unsigned char dev, const char *name, const unsigned char *data, int len)
{
    int i, taken = 0;

    if (cbm_open(f, dev, 1, NULL, 0)) {
        return -2;
    }
    cbm_raw_write(f, name, strlen(name));
    cbm_unlisten(f);
    cbm_listen(f, dev, 1);
    for (i = 0; i < len; i++) {
        taken += cbm_raw_write(f, data + i, 1) == 1;
    }
    cbm_unlisten(f);
    cbm_close(f, dev, 1);
    cbm_unlisten(f);
    return taken;
}

static void command(unsigned char dev, const char *text)
{
    cbm_listen(f, dev, 15);
    cbm_raw_write(f, text, strlen(text));
    cbm_unlisten(f);
}

// Prints the drive's status line.
static void status(unsigned char dev)
{
    unsigned char c;

    printf("status: ");
    if (cbm_talk(f, dev, 15)) {
        printf("no answer\n");
        return;
    }
    while (cbm_raw_read(f, &c, 1) == 1) {
        if (c != '\r') {
            putchar(c);
        }
        if (cbm_get_eoi(f)) {
            break;
        }
    }
    cbm_untalk(f);
    putchar('\n');
}

static unsigned sum(const unsigned char *p, int n)
{
    unsigned s = 0;

    while (n-- > 0) {
        s = s * 31 + *p++;
    }
    return s;
}

int main(void)
{
    static unsigned char buf[8192], data[300];
    int i, n;

    if (cbm_driver_open(&f, 0) != 0) {
        printf("no adapter: %s\n", cbm_get_driver_name(0));
        return 2;
    }
    printf("adapter: %s\n", cbm_get_driver_name(0));
    status(8);

    // The directory: a BASIC program. Print the text of its lines.
    n = load(8, "$", buf, sizeof buf);
    printf("directory: %d bytes\n", n);
    for (i = 6; i < n; i++) {
        if (buf[i] == 0) {
            putchar('\n');
            i += 4;
        } else if (buf[i] >= 0x20 && buf[i] < 0x60) {
            putchar(buf[i]);
        }
    }

    n = load(8, "TEST", buf, sizeof buf);
    printf("TEST: %d bytes, starts %02x %02x %02x %02x, sum %08x\n", n, buf[0], buf[1], buf[2], buf[3], sum(buf, n));

    // The same file in one read: the answer ends at the file's end.
    cbm_open(f, 8, 0, "T*", 2);
    cbm_talk(f, 8, 0);
    n = cbm_raw_read(f, buf, sizeof buf);
    printf("T* in one read: %d bytes, eoi %d, sum %08x\n", n, cbm_get_eoi(f), sum(buf, n));
    cbm_untalk(f);
    cbm_close(f, 8, 0);
    cbm_unlisten(f);

    printf("NOPE: %d\n", load(8, "NOPE", buf, sizeof buf));
    status(8);

    for (i = 0; i < (int)sizeof data; i++) {
        data[i] = (unsigned char)(i ^ 0x5a);
    }
    printf("save NEW: %d bytes taken\n", save(8, "NEW", data, sizeof data));
    status(8);
    n = load(8, "NEW", buf, sizeof buf);
    printf("NEW: %d bytes, %s\n", n, n == (int)sizeof data && memcmp(buf, data, sizeof data) == 0 ? "as saved" : "DIFFERENT");
    printf("save NEW again: %d bytes taken\n", save(8, "NEW", data, 3));
    status(8);

    command(8, "S0:NEW");
    status(8);
    command(8, "BOGUS");
    status(8);

    /* Drive 8 acknowledges the ATN bytes for drive 9 too: only data shows that nobody is
       there. A TALK would wait for drive 9 forever (an XU1541 then needs unplugging). */
    {
        int listen = cbm_listen(f, 9, 15);
        int takes = cbm_raw_write(f, "I", 1);
        cbm_unlisten(f);
        printf("drive 9: listen %d, takes %d\n", listen, takes);
    }

    printf("reset: %d\n", cbm_reset(f));
    status(8);

    cbm_driver_close(f);
    return 0;
}
