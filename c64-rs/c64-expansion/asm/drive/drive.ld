/* The KERNAL drive of the RAM disk (ADR 0083, addendum 2): a work area from $8800, swapped in from the expansion for
 * each call that needs it, and the resident part at $CE00-$CFFF. build.rs links asm/ramdisk.s and asm/drive/ with
 * this, once for each overlay (ovl_*.s) with kind_reu.s and once with kind_geo.s, and makes an image of each part
 * (llvm-objcopy --only-section): the common part and the resident part are the same in all links (checked). */
ENTRY(drv_entry)

MEMORY {
    work (rwx)     : ORIGIN = 0x8800, LENGTH = 0x1800
    resident (rwx) : ORIGIN = 0xCE00, LENGTH = 0x0200
}

/* The core's only zero-page pointer: $FB/$FC, which the work area keeps for the program around each call. */
__rc14 = 0xFB;
__rc15 = 0xFC;

SECTIONS {
    /* First: an input section goes to the first rule it matches, and `.text.*` would take it too. The kind's code
     * comes last, so that everything else has the same address in both links. */
    .resident : {
        KEEP(*(.data.resident))
        KEEP(*(.text.resident))
        KEEP(*(.text.resident_kind))
        KEEP(*(.data.resident_kind))
    } > resident
    .work : {
        KEEP(*(.text.drive_head))
        *(.text .text.*)
        *(.rodata .rodata.*)
        *(.data .data.*)
        *(.bss .bss.*)
    } > work
    /* An overlay (ovl_*.s, one in each link): its jump table first. */
    .ovl ALIGN(256) : {
        KEEP(*(.ovl.head))
        *(.ovl.text)
        *(.ovl.rodata)
        *(.ovl.bss)
    } > work
}

/* The common part's end, which the resident part swaps, and the overlay's place after it (OVL_PAGES in drive.inc). */
drv_common_top = ALIGN(ADDR(.work) + SIZEOF(.work), 256);
drv_work_top = drv_common_top + 0x800;
ASSERT(ADDR(.ovl) == drv_common_top, "the overlay goes right after the common part")
ASSERT(SIZEOF(.ovl) <= 0x800, "an overlay is at most OVL_PAGES (8) pages")
ASSERT(drv_work_top <= 0xA000, "the work area ends by $A000")
