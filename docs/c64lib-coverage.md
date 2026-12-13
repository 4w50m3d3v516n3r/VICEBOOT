# c64lib in Rust: what is done

[c64lib](https://c64lib.github.io/) is a library of macros and subroutines for KickAssembler (MIT
licence). SPEC §6 wants all of it in the SDK. This is the complete list, taken from the sources of
the versions named below. Names that begin with `_` are c64lib's own helpers: what they do must be
there, not necessarily as a function of its own.

A line is **done** when the Rust column says what to use instead and the Test column names a program
in `c64-rs/tests/src/bin` (without `.rs`) that passes. A host test of `xtask` checks the form, the
programs' existence and the number of entries.

Entries: 309

## common 0.5.0 (0385f54)


### `lib/common.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `neg` | function | `!x` | `common_c64lib` | done |
| `incArgument` | function | not needed: the compiler finds the high byte of a `u16` | `common_c64lib` | done |
| `fbne` | macro | `if`; assembler and compiler choose the jump | `common_c64lib` | done |
| `fbmi` | macro | as `fbne` | `common_c64lib` | done |
| `toBytes` | function | `mem::kb` | `mem_copy` | done |
| `convertHires` | function | `shape::hires`; a space is an error | `common_shape_rle` | done |
| `convertMultic` | function | `shape::multicolor`; unknown characters are an error | `common_shape_rle` | done |
| `ch` | macro | `shape::character` (all 8 rows) | `common_shape_rle` | done |
| `cm` | macro | `shape::multicolor_character` (all 8 rows) | `common_shape_rle` | done |

### `lib/compress.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `compressRLE` | macro | `rle::pack!`, same format | `common_shape_rle` | done |

### `lib/invoke.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `invokeStackBegin` | macro | the parameters of a function | `common_c64lib` | done |
| `invokeStackEnd` | macro | as above | `common_c64lib` | done |
| `pushParamB` | macro | a `u8` parameter | `common_c64lib` | done |
| `pushParamW` | macro | a `u16` parameter | `common_c64lib` | done |
| `pushParamBInd` | macro | a `u8` variable or `&u8` as parameter | `common_c64lib` | done |
| `pushParamWInd` | macro | a `u16` variable or `&u16` as parameter | `common_c64lib` | done |
| `pullParamB` | macro | a `u8` parameter | `common_c64lib` | done |
| `pullParamW` | macro | a `u16` parameter | `common_c64lib` | done |
| `pullParamWList` | macro | a parameter can be used many times | `common_c64lib` | done |

### `lib/math.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `add16` | macro | `+`, `wrapping_add`; with the carry `overflowing_add` | `common_c64lib` | done |
| `sub16` | macro | `-`, `wrapping_sub`, `overflowing_sub` | `common_c64lib` | done |
| `addMem16` | macro | as `add16` | `common_c64lib` | done |
| `add16` | pseudocommand | `+`, `wrapping_add`; with the carry `overflowing_add` | `common_c64lib` | done |
| `subMem16` | macro | as `sub16` | `common_c64lib` | done |
| `sub16` | pseudocommand | `-`, `wrapping_sub`, `overflowing_sub` | `common_c64lib` | done |
| `asl16` | macro | `<< 1`. c64lib 0.5.0 forgets the high byte if bit 7 of the low one is 0 | `common_c64lib` | done |
| `asl16` | pseudocommand | `<< 1`. c64lib 0.5.0 forgets the high byte if bit 7 of the low one is 0 | `common_c64lib` | done |
| `inc16` | macro | `+= 1` | `common_c64lib` | done |
| `inc16` | pseudocommand | `+= 1` | `common_c64lib` | done |
| `dec16` | macro | `-= 1` | `common_c64lib` | done |
| `dec16` | pseudocommand | `-= 1` | `common_c64lib` | done |
| `mulAndAdd` | macro | `t += a as u16 * b as u16` (shift and add, not b additions) | `common_c64lib`, `sys_mul` | done |

### `lib/mem.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `NMI_LO` | constant | `map::NMI_VECTOR` | `common_c64lib` | done |
| `NMI_HI` | constant | `map::NMI_VECTOR + 1` | `common_c64lib` | done |
| `RESET_LO` | constant | `map::RESET_VECTOR` | `common_c64lib` | done |
| `RESET_HI` | constant | `map::RESET_VECTOR + 1` | `common_c64lib` | done |
| `IRQ_LO` | constant | `map::IRQ_VECTOR` | `common_c64lib` | done |
| `IRQ_HI` | constant | `map::IRQ_VECTOR + 1` | `common_c64lib` | done |
| `copyFast` | macro | `mem::copy_fast`, up to 256 bytes | `mem_copy` | done |
| `copy16` | pseudocommand | `=` | `common_c64lib` | done |
| `copy8` | pseudocommand | `=` | `common_c64lib` | done |
| `fillScreen` | macro | `mem::fill(address, 1024, value)` | `mem_copy` | done |
| `set8` | macro | `=` | `common_c64lib` | done |
| `set8` | pseudocommand | `=` | `common_c64lib` | done |
| `set16` | macro | `=` | `common_c64lib` | done |
| `copyWordIndirect` | macro | `*pointer = x` | `common_c64lib` | done |
| `cmp16` | macro | `==` | `common_c64lib` | done |
| `rotateMemRightFast` | macro | `mem::rotate_left_fast`: in spite of its name it goes to the left | `mem_copy` | done |

### `lib/sub/copy-large-mem-backward.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `copyLargeMemBackward` | subroutine | `mem::copy`, `copy_within`; chooses the direction itself | `mem_copy`, `sys_mem` | done |

### `lib/sub/copy-large-mem-forward.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `copyLargeMemForward` | subroutine | as above | `mem_copy`, `sys_mem` | done |

### `lib/sub/decompress-rle.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `decompressRLE` | subroutine | `rle::unpack`, `rle::unpack_to` | `common_shape_rle` | done |

### `lib/sub/fill-mem.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `fillMem` | subroutine | `mem::fill`, `fill` of a slice | `mem_copy`, `sys_mem` | done |

### `lib/sub/fill-screen.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `fillScreen` | subroutine | `mem::fill(address, 1024, value)` | `mem_copy` | done |

### `lib/sub/rotate-mem-right.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `rotateMemRight` | subroutine | `mem::rotate_right`. c64lib 0.5.0 takes one byte too many | `mem_copy` | done |

## chipset 0.5.0 (533b26c)


### `lib/cia.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `CIA1` | constant | | | open |
| `CIA1_DATA_PORT_A` | constant | | | open |
| `CIA1_DATA_PORT_B` | constant | | | open |
| `CIA1_DATA_DIR_A` | constant | | | open |
| `CIA1_DATA_DIR_B` | constant | | | open |
| `CIA1_TIMER_A_LO` | constant | | | open |
| `CIA1_TIMER_A_HI` | constant | | | open |
| `CIA1_TIMER_B_LO` | constant | | | open |
| `CIA1_TIMER_B_HI` | constant | | | open |
| `CIA1_TOD_SEC10` | constant | | | open |
| `CIA1_TOD_SEC` | constant | | | open |
| `CIA1_TOD_MIN` | constant | | | open |
| `CIA1_TOD_HOUR` | constant | | | open |
| `CIA1_IO_BUFFER` | constant | | | open |
| `CIA1_IRQ_CONTROL` | constant | | | open |
| `CIA1_CONTROL_A` | constant | | | open |
| `CIA1_CONTROL_B` | constant | | | open |
| `CIA2` | constant | | | open |
| `CIA2_DATA_PORT_A` | constant | | | open |
| `CIA2_DATA_PORT_B` | constant | | | open |
| `CIA2_DATA_DIR_A` | constant | | | open |
| `CIA2_DATA_DIR_B` | constant | | | open |
| `CIA2_TIMER_A_LO` | constant | | | open |
| `CIA2_TIMER_A_HI` | constant | | | open |
| `CIA2_TIMER_B_LO` | constant | | | open |
| `CIA2_TIMER_B_HI` | constant | | | open |
| `CIA2_TOD_SEC10` | constant | | | open |
| `CIA2_TOD_SEC` | constant | | | open |
| `CIA2_TOD_MIN` | constant | | | open |
| `CIA2_TOD_HOUR` | constant | | | open |
| `CIA2_IO_BUFFER` | constant | | | open |
| `CIA2_IRQ_CONTROL` | constant | | | open |
| `CIA2_CONTROL_A` | constant | | | open |
| `CIA2_CONTROL_B` | constant | | | open |
| `JOY_UP` | constant | | | open |
| `JOY_DOWN` | constant | | | open |
| `JOY_LEFT` | constant | | | open |
| `JOY_RIGHT` | constant | | | open |
| `JOY_FIRE` | constant | | | open |
| `BANK_0` | constant | | | open |
| `BANK_1` | constant | | | open |
| `BANK_2` | constant | | | open |
| `BANK_3` | constant | | | open |
| `setVICBank` | macro | | | open |
| `disableCIAInterrupts` | macro | | | open |

### `lib/mos6510.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `MOS_6510_DIRECTION` | constant | | | open |
| `MOS_6510_IO` | constant | | | open |
| `CASETTE_MOTOR_OFF` | constant | | | open |
| `CASETTE_SWITCH_CLOSED` | constant | | | open |
| `CASETTE_DATA` | constant | | | open |
| `PLA_CHAREN` | constant | | | open |
| `PLA_HIRAM` | constant | | | open |
| `PLA_LORAM` | constant | | | open |
| `RAM_RAM_RAM` | constant | | | open |
| `RAM_CHAR_RAM` | constant | | | open |
| `RAM_CHAR_KERNAL` | constant | | | open |
| `BASIC_CHAR_KERNAL` | constant | | | open |
| `RAM_IO_RAM` | constant | | | open |
| `RAM_IO_KERNAL` | constant | | | open |
| `BASIC_IO_KERNAL` | constant | | | open |
| `configureMemory` | macro | | | open |
| `disableNMI` | macro | | | open |

### `lib/sprites.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `spriteXReg` | function | | | open |
| `spriteYReg` | function | | | open |
| `spriteMask` | function | | | open |
| `spriteColorReg` | function | | | open |
| `locateSpriteX` | macro | | | open |
| `locateSpriteY` | macro | | | open |
| `locateSprite` | macro | | | open |
| `sh` | macro | | | open |
| `sm` | macro | | | open |

### `lib/vic2.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `VIC2` | constant | | | open |
| `SPRITE_0_X` | constant | | | open |
| `SPRITE_0_Y` | constant | | | open |
| `SPRITE_1_X` | constant | | | open |
| `SPRITE_1_Y` | constant | | | open |
| `SPRITE_2_X` | constant | | | open |
| `SPRITE_2_Y` | constant | | | open |
| `SPRITE_3_X` | constant | | | open |
| `SPRITE_3_Y` | constant | | | open |
| `SPRITE_4_X` | constant | | | open |
| `SPRITE_4_Y` | constant | | | open |
| `SPRITE_5_X` | constant | | | open |
| `SPRITE_5_Y` | constant | | | open |
| `SPRITE_6_X` | constant | | | open |
| `SPRITE_6_Y` | constant | | | open |
| `SPRITE_7_X` | constant | | | open |
| `SPRITE_7_Y` | constant | | | open |
| `SPRITE_MSB_X` | constant | | | open |
| `CONTROL_1` | constant | | | open |
| `RASTER` | constant | | | open |
| `LIGHTPEN_X` | constant | | | open |
| `LIGHTPEN_Y` | constant | | | open |
| `SPRITE_ENABLE` | constant | | | open |
| `CONTROL_2` | constant | | | open |
| `SPRITE_EXPAND_Y` | constant | | | open |
| `MEMORY_CONTROL` | constant | | | open |
| `IRR` | constant | | | open |
| `IMR` | constant | | | open |
| `SPRITE_PRIORITY` | constant | | | open |
| `SPRITE_COL_MODE` | constant | | | open |
| `SPRITE_EXPAND_X` | constant | | | open |
| `SPRITE_2S_COLLISION` | constant | | | open |
| `SPRITE_2B_COLLISION` | constant | | | open |
| `BORDER_COL` | constant | | | open |
| `BG_COL_0` | constant | | | open |
| `BG_COL_1` | constant | | | open |
| `BG_COL_2` | constant | | | open |
| `BG_COL_3` | constant | | | open |
| `SPRITE_COL_0` | constant | | | open |
| `SPRITE_COL_1` | constant | | | open |
| `SPRITE_0_COLOR` | constant | | | open |
| `SPRITE_1_COLOR` | constant | | | open |
| `SPRITE_2_COLOR` | constant | | | open |
| `SPRITE_3_COLOR` | constant | | | open |
| `SPRITE_4_COLOR` | constant | | | open |
| `SPRITE_5_COLOR` | constant | | | open |
| `SPRITE_6_COLOR` | constant | | | open |
| `SPRITE_7_COLOR` | constant | | | open |
| `COLOR_RAM` | constant | | | open |
| `TOP_SCREEN_RASTER_POS` | constant | | | open |
| `RASTER_MAX_PAL` | constant | | | open |
| `RASTER_MAX_NTSC` | constant | | | open |
| `CONTROL_1_RASTER8` | constant | | | open |
| `CONTROL_1_ECM` | constant | | | open |
| `CONTROL_1_BMM` | constant | | | open |
| `CONTROL_1_DEN` | constant | | | open |
| `CONTROL_1_RSEL` | constant | | | open |
| `CONTROL_2_RES` | constant | | | open |
| `CONTROL_2_MCM` | constant | | | open |
| `CONTROL_2_CSEL` | constant | | | open |
| `IRR_IRQ` | constant | | | open |
| `IRR_LIGHTPEN` | constant | | | open |
| `IRR_SPR_SPR` | constant | | | open |
| `IRR_SPR_BG` | constant | | | open |
| `IRR_RASTER` | constant | | | open |
| `IMR_LIGHTPEN` | constant | | | open |
| `IMR_SPR_SPR` | constant | | | open |
| `IMR_SPR_BG` | constant | | | open |
| `IMR_RASTER` | constant | | | open |
| `STANDARD_TEXT_MODE` | constant | | | open |
| `MULTICOLOR_TEXT_MODE` | constant | | | open |
| `STANDARD_BITMAP_MODE` | constant | | | open |
| `MULTICOLOR_BITMAP_MODE` | constant | | | open |
| `EXTENDED_TEXT_MODE` | constant | | | open |
| `MODE_ECM` | constant | | | open |
| `MODE_BMM` | constant | | | open |
| `MODE_MCM` | constant | | | open |
| `TEXT_SCREEN_WIDTH` | constant | | | open |
| `getTextOffset` | function | | | open |
| `getTextMemory` | function | | | open |
| `configureTextMemory` | macro | | | open |
| `getBitmapMemory` | function | | | open |
| `configureBitmapMemory` | macro | | | open |
| `calculateControl1ForMode` | function | | | open |
| `calculateControl2ForMode` | function | | | open |
| `setVideoMode` | macro | | | open |
| `setRaster` | macro | | | open |
| `irqEnter` | macro | | | open |
| `irqExit` | macro | | | open |
| `debugBorder` | macro | | | open |
| `debugBorderStart` | macro | | | open |
| `debugBorderEnd` | macro | | | open |
| `detectNtsc` | macro | | | open |
| `rotateCharRight` | macro | | | open |
| `rotateCharBottom` | macro | | | open |

## text 0.5.0 (8b01a4e)


### `lib/scroll1x1.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `scroll1x1` | macro | | | open |

### `lib/sub/out-hex-nibble.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `outHexNibble` | subroutine | | | open |

### `lib/sub/out-hex.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `outHex` | subroutine | | | open |

### `lib/sub/out-text.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `outText` | subroutine | | | open |

### `lib/text.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `incText` | macro | | | open |
| `outHexNibbleOfs` | macro | | | open |
| `copyScreenBlock` | macro | | | open |
| `outTextXYC` | macro | | | open |
| `outNumberXYC` | macro | | | open |

### `lib/tiles-2x2.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `Tile2Config` | struct | | | open |
| `toTileCommonConfig` | function | | | open |
| `tile2Init` | macro | | | open |
| `_t2_initMapOffsets` | macro | | | open |
| `_t2_decodeTile` | macro | | | open |
| `decodeTile` | macro | | | open |
| `drawTile` | macro | | | open |
| `shiftScreenLeft` | macro | | | open |
| `shiftColorRamLeft` | macro | | | open |
| `decodeScreenRight` | macro | | | open |
| `decodeColorRight` | macro | | | open |
| `_t2_decodeScreenRight` | macro | | | open |
| `_t2_decodeColorRight` | macro | | | open |
| `_t2_validate` | macro | | | open |

### `lib/tiles-color-ram-shift.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `_t2_calculateXOffset` | macro | | | open |
| `_t2_calculateYOffset` | macro | | | open |
| `_t2_shiftColorRamLeft` | macro | | | open |
| `_t2_shiftColorRamRight` | macro | | | open |
| `_t2_shiftColorRamTop` | macro | | | open |
| `_t2_shiftColorRamBottom` | macro | | | open |
| `_t2_shiftColorRamTopLeft` | macro | | | open |
| `_t2_shiftColorRamTopRight` | macro | | | open |
| `_t2_shiftColorRamBottomLeft` | macro | | | open |
| `_t2_shiftColorRamBottomRight` | macro | | | open |
| `_t2_shiftInterleavedLeft` | macro | | | open |
| `_t2_shiftInterleavedRight` | macro | | | open |
| `_t2_shiftInterleavedTop` | macro | | | open |
| `_t2_shiftInterleavedBottom` | macro | | | open |
| `_t2_shiftInterleavedTopLeft` | macro | | | open |
| `_t2_shiftInterleavedTopRight` | macro | | | open |
| `_t2_shiftInterleavedBottomLeft` | macro | | | open |
| `_t2_shiftInterleavedBottomRight` | macro | | | open |

### `lib/tiles-common.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `TileCommonConfig` | struct | | | open |
| `_t2_screenAddress` | function | | | open |
| `_t2_pageToPageNumber` | function | | | open |

### `lib/tiles-screen-shift.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `_t2_shiftScreenLeft` | macro | | | open |
| `_t2_shiftScreenLeftTop` | macro | | | open |
| `_t2_shiftScreenTop` | macro | | | open |
| `_t2_shiftScreenRightTop` | macro | | | open |
| `_t2_shiftScreenRight` | macro | | | open |
| `_t2_shiftScreenRightBottom` | macro | | | open |
| `_t2_shiftScreenBottom` | macro | | | open |
| `_t2_shiftScreenLeftBottom` | macro | | | open |

## copper64 0.6.0 (6d4b092)


### `lib/copper64.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `IRQH_BORDER_COL` | constant | | | open |
| `IRQH_BG_COL_0` | constant | | | open |
| `IRQH_BG_COL_1` | constant | | | open |
| `IRQH_BG_COL_2` | constant | | | open |
| `IRQH_BG_COL_3` | constant | | | open |
| `IRQH_BORDER_BG_0_COL` | constant | | | open |
| `IRQH_BORDER_BG_0_DIFF` | constant | | | open |
| `IRQH_MEM_BANK` | constant | | | open |
| `IRQH_MODE_MEM` | constant | | | open |
| `IRQH_JSR` | constant | | | open |
| `IRQH_MODE_HIRES_BITMAP` | constant | | | open |
| `IRQH_MODE_MULTIC_BITMAP` | constant | | | open |
| `IRQH_MODE_HIRES_TEXT` | constant | | | open |
| `IRQH_MODE_MULTIC_TEXT` | constant | | | open |
| `IRQH_MODE_EXTENDED_TEXT` | constant | | | open |
| `IRQH_FULL_RASTER_BAR` | constant | | | open |
| `IRQH_BG_RASTER_BAR` | constant | | | open |
| `IRQH_HSCROLL` | constant | | | open |
| `IRQH_HSCROLL_MAP` | constant | | | open |
| `IRQH_MEMORY_CONTROL` | constant | | | open |
| `IRQH_VSCROLL` | constant | | | open |
| `IRQH_VSCROLL_NTSC` | constant | | | open |
| `IRQH_CTRL_RASTER8` | constant | | | open |
| `IRQH_SKIP` | constant | | | open |
| `IRQH_LOOP` | constant | | | open |
| `_stabilize` | macro | | | open |
| `_stabilizeCommonEnd` | macro | | | open |
| `_cycleDelay` | macro | | | open |
| `_cycleRaster` | macro | | | open |
| `_setMasterIrqHandler` | macro | | | open |
| `_setBankMemoryAndMode` | macro | | | open |
| `_handlersToHashmap` | function | | | open |
| `_has` | function | | | open |
| `copperEntry` | macro | | | open |
| `copperLoop` | macro | | | open |
| `startCopper` | macro | | | open |
| `stopCopper` | macro | | | open |
