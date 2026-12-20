; c64-expansion: the RAM disk's KERNAL drive: what drive.s, command.s and listing.s share (ADR 0083, addendum 2).

        .set    status, $90             ; the KERNAL's variables
        .set    verck, $93
        .set    msgflg, $9d
        .set    eal, $ae
        .set    eah, $af
        .set    ldtnd, $98
        .set    fnlen, $b7
        .set    la, $b8
        .set    sa, $b9
        .set    fa, $ba
        .set    fnadr, $bb
        .set    stal, $c1
        .set    stah, $c2
        .set    memuss, $c3
        .set    lat, $0259
        .set    fat, $0263
        .set    sat, $026d
        .set    chrout, $ffd2

        .set    rd_base,    c64_rd+0    ; the core's control block (ramdisk.s)
        .set    rd_dir,     c64_rd+4
        .set    rd_kind,    c64_rd+6
        .set    rd_ch,      c64_rd+8
        .set    rd_addr,    c64_rd+10
        .set    rd_count,   c64_rd+12
        .set    rd_name,    c64_rd+14
        .set    rd_nlen,    c64_rd+30
        .set    rd_type,    c64_rd+31
        .set    x_page,     c64_rd+32
        .set    x_off,      c64_rd+34
        .set    x_len,      c64_rd+35
        .set    x_addr,     c64_rd+36
        .set    x_op,       c64_rd+38

        .set    C_KIND,     3           ; a channel's fields (ramdisk.s, c_*)
        .set    C_BLOCK,    6
        .set    C_INDEX,    8
        .set    C_LEN,      10
        .set    C_AT,       13
        .set    ch_kind,    drv_chan+C_KIND
        .set    ch_len,     drv_chan+C_LEN

        .set    E_NOT_FOUND, 4          ; the KERNAL's errors
        .set    E_NO_NAME, 8
        .set    E_MEMORY, 16            ; BASIC's ?OUT OF MEMORY

        .set    PAGE_STATUS, $1a        ; the drive's pages in the expansion, after the work image's first: the command
        .set    PAGE_LIST, $1b          ; channel's (status text, command) and the directory's (OPEN "$"), and from
        .set    PAGE_OVL, $1c           ; PAGE_OVL the overlays' copies, OVL_PAGES each, in the order of their names:
        .set    OVL_PAGES, 8            ; ovl_command.s, ovl_load.s, ovl_open.s (build.rs checks it)
        .set    OVL_COMMAND, 0
        .set    OVL_LOAD, 1
        .set    OVL_OPEN, 2
