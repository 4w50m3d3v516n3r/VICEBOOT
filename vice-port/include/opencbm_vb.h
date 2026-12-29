/*
 * opencbm_vb.h - the 13 OpenCBM functions VICE uses, as VICEBOOT provides
 * them (vbui/opencbm_vb.c, ADR 0031). The types are those of OpenCBM's
 * opencbm.h on Linux, where CBM_FILE is `void *`.
 *
 * This file is part of VICEBOOT's port of VICE (GPL-2.0-or-later).
 */
#ifndef OPENCBM_VB_H
#define OPENCBM_VB_H

#include <stddef.h>

/* 0 = opened; *f is then a handle that is not NULL. */
int cbm_driver_open(void **f, int port);
void cbm_driver_close(void *f);
const char *cbm_get_driver_name(int port);
/* These six return 0 when the drive answered. */
int cbm_listen(void *f, unsigned char dev, unsigned char secadr);
int cbm_talk(void *f, unsigned char dev, unsigned char secadr);
int cbm_open(void *f, unsigned char dev, unsigned char secadr, const void *fname, size_t len);
int cbm_close(void *f, unsigned char dev, unsigned char secadr);
int cbm_unlisten(void *f);
int cbm_untalk(void *f);
/* The number of bytes moved, or -1. */
int cbm_raw_read(void *f, void *buf, size_t size);
int cbm_raw_write(void *f, const void *buf, size_t size);
/* 1 if the last byte read came with EOI. */
int cbm_get_eoi(void *f);
/* 0 = done. */
int cbm_reset(void *f);

#endif
