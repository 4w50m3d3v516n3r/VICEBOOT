/* The KERNAL drive of the RAM disk (ADR 0083, addendum 2): a work area at $8800-$9FFF, swapped in from the expansion
 * for each call that needs it, and the resident part at $CE00-$CFFF. build.rs links asm/ramdisk.s and asm/drive/
 * with this, and makes an image of each (llvm-objcopy --only-section). */
ENTRY(drv_entry)

MEMORY {
    work (rwx)     : ORIGIN = 0x8800, LENGTH = 0x1800
    resident (rwx) : ORIGIN = 0xCE00, LENGTH = 0x0200
}

/* The core's only zero-page pointer: $FB/$FC, which the resident part keeps for the program around each call. */
__rc14 = 0xFB;
__rc15 = 0xFC;

SECTIONS {
    /* First: an input section goes to the first rule it matches, and `.text.*` would take it too. */
    .resident : {
        KEEP(*(.data.resident))
        KEEP(*(.text.resident))
    } > resident
    .work : {
        KEEP(*(.text.drive_head))
        *(.text .text.*)
        *(.rodata .rodata.*)
        *(.data .data.*)
        *(.bss .bss.*)
    } > work
}
