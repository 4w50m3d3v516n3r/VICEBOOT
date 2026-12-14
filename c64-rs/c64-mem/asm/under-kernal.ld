/* What mem::under_kernal! puts into the RAM under the KERNAL: it runs at $E000 and is
 * loaded behind the variables, into memory that is free again after the start (high.s).
 *
 * The region has no attributes, or the linker puts other sections into it that have no
 * place of their own: the BASIC line with the SYS, first of all. */
/* In every program: small letters at the start (start.s). */
EXTERN(c64_small_letters)
MEMORY { c64_high : ORIGIN = 0xE000, LENGTH = 0x1FFA }
SECTIONS {
    .c64_high : {
        __c64_high_start = .;
        *(.c64_high.*)
        __c64_high_end = .;
    } >c64_high AT>ram
}
INSERT AFTER .noinit;
__c64_high_load = LOADADDR(.c64_high);
__c64_high_size = SIZEOF(.c64_high);
