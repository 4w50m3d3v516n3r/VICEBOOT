/* VICEBOOT kernel: higher-half, loaded by Limine (limine boot protocol).
 * Based on the layout used by the Limine Rust template / limine-boot-demo
 * (0BSD / MIT), see docs/resources.md. Section boundary symbols are used by
 * kernel/src/memory/paging.rs to map text RX, rodata R, data/bss RW+NX. */
OUTPUT_FORMAT(elf64-x86-64)
OUTPUT_ARCH(i386:x86-64)

ENTRY(_start)

PHDRS
{
    text    PT_LOAD FLAGS(0x05); /* R X */
    rodata  PT_LOAD FLAGS(0x04); /* R   */
    data    PT_LOAD FLAGS(0x06); /* R W */
}

SECTIONS
{
    /* Top 2 GiB: required for the kernel code model. */
    . = 0xffffffff80000000;
    __kernel_start = .;

    __text_start = .;
    .text : {
        *(.text .text.*)
    } :text
    . = ALIGN(CONSTANT(MAXPAGESIZE));
    __text_end = .;

    __rodata_start = .;
    .rodata : {
        *(.rodata .rodata.*)
    } :rodata
    . = ALIGN(CONSTANT(MAXPAGESIZE));
    __rodata_end = .;

    __data_start = .;
    .data : {
        /* Limine requests: kept, and bracketed by the start/end markers. */
        KEEP(*(.requests_start))
        KEEP(*(.requests))
        KEEP(*(.requests_end))
        *(.data .data.*)
    } :data

    /* Would otherwise be placed as an orphan after .bss (observed in Phase 2b). */
    .got : {
        *(.got)
        *(.got.plt)
    } :data

    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    } :data
    . = ALIGN(CONSTANT(MAXPAGESIZE));
    __data_end = .;
    __kernel_end = .;

    /DISCARD/ : {
        *(.eh_frame*)
        *(.note .note.*)
        *(.interp)
    }
}
