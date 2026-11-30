/* VICEBOOT kernel: higher-half, loaded by Limine (limine boot protocol).
 * Based on the layout used by the Limine Rust template / limine-boot-demo
 * (0BSD / MIT), see docs/resources.md. */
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

    .text : {
        *(.text .text.*)
    } :text

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .rodata : {
        *(.rodata .rodata.*)
    } :rodata

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .data : {
        /* Limine requests: kept, and bracketed by the start/end markers. */
        KEEP(*(.requests_start))
        KEEP(*(.requests))
        KEEP(*(.requests_end))
        *(.data .data.*)
    } :data

    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    } :data

    /DISCARD/ : {
        *(.eh_frame*)
        *(.note .note.*)
        *(.interp)
    }
}
