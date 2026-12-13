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
| `neg` | function | | | open |
| `incArgument` | function | | | open |
| `fbne` | macro | | | open |
| `fbmi` | macro | | | open |
| `toBytes` | function | | | open |
| `convertHires` | function | | | open |
| `convertMultic` | function | | | open |
| `ch` | macro | | | open |
| `cm` | macro | | | open |

### `lib/compress.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `compressRLE` | macro | | | open |

### `lib/invoke.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `invokeStackBegin` | macro | | | open |
| `invokeStackEnd` | macro | | | open |
| `pushParamB` | macro | | | open |
| `pushParamW` | macro | | | open |
| `pushParamBInd` | macro | | | open |
| `pushParamWInd` | macro | | | open |
| `pullParamB` | macro | | | open |
| `pullParamW` | macro | | | open |
| `pullParamWList` | macro | | | open |

### `lib/math.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `add16` | macro | | | open |
| `sub16` | macro | | | open |
| `addMem16` | macro | | | open |
| `add16` | pseudocommand | | | open |
| `subMem16` | macro | | | open |
| `sub16` | pseudocommand | | | open |
| `asl16` | macro | | | open |
| `asl16` | pseudocommand | | | open |
| `inc16` | macro | | | open |
| `inc16` | pseudocommand | | | open |
| `dec16` | macro | | | open |
| `dec16` | pseudocommand | | | open |
| `mulAndAdd` | macro | | | open |

### `lib/mem.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `NMI_LO` | constant | | | open |
| `NMI_HI` | constant | | | open |
| `RESET_LO` | constant | | | open |
| `RESET_HI` | constant | | | open |
| `IRQ_LO` | constant | | | open |
| `IRQ_HI` | constant | | | open |
| `copyFast` | macro | | | open |
| `copy16` | pseudocommand | | | open |
| `copy8` | pseudocommand | | | open |
| `fillScreen` | macro | | | open |
| `set8` | macro | | | open |
| `set8` | pseudocommand | | | open |
| `set16` | macro | | | open |
| `copyWordIndirect` | macro | | | open |
| `cmp16` | macro | | | open |
| `rotateMemRightFast` | macro | | | open |

### `lib/sub/copy-large-mem-backward.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `copyLargeMemBackward` | subroutine | | | open |

### `lib/sub/copy-large-mem-forward.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `copyLargeMemForward` | subroutine | | | open |

### `lib/sub/decompress-rle.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `decompressRLE` | subroutine | | | open |

### `lib/sub/fill-mem.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `fillMem` | subroutine | | | open |

### `lib/sub/fill-screen.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `fillScreen` | subroutine | | | open |

### `lib/sub/rotate-mem-right.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `rotateMemRight` | subroutine | | | open |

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
