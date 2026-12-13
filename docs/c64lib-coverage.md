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
| `CIA1` | constant | `cia::CIA1`, `map::CIA1` | `chipset_c64lib` | done |
| `CIA1_DATA_PORT_A` | constant | `CIA1.pra()` | `chipset_c64lib` | done |
| `CIA1_DATA_PORT_B` | constant | `CIA1.prb()` | `chipset_c64lib` | done |
| `CIA1_DATA_DIR_A` | constant | `CIA1.ddra()` | `chipset_c64lib` | done |
| `CIA1_DATA_DIR_B` | constant | `CIA1.ddrb()` | `chipset_c64lib` | done |
| `CIA1_TIMER_A_LO` | constant | `CIA1.timer_a()`, `set_timer_a()` | `sys_cia` | done |
| `CIA1_TIMER_A_HI` | constant | `CIA1.timer_a()`, `set_timer_a()` | `sys_cia` | done |
| `CIA1_TIMER_B_LO` | constant | `CIA1.timer_b()`, `set_timer_b()` | `sys_cia` | done |
| `CIA1_TIMER_B_HI` | constant | `CIA1.timer_b()`, `set_timer_b()` | `sys_cia` | done |
| `CIA1_TOD_SEC10` | constant | `CIA1.tod()`, `set_tod()`, `set_alarm()` | `sys_cia` | done |
| `CIA1_TOD_SEC` | constant | `CIA1.tod()`, `set_tod()`, `set_alarm()` | `sys_cia` | done |
| `CIA1_TOD_MIN` | constant | `CIA1.tod()`, `set_tod()`, `set_alarm()` | `sys_cia` | done |
| `CIA1_TOD_HOUR` | constant | `CIA1.tod()`, `set_tod()`, `set_alarm()` | `sys_cia` | done |
| `CIA1_IO_BUFFER` | constant | `CIA1.sdr()` | `chipset_c64lib` | done |
| `CIA1_IRQ_CONTROL` | constant | `CIA1.interrupts()`, `enable_interrupts()`, `disable_interrupts()` | `chipset_c64lib`, `sys_cia` | done |
| `CIA1_CONTROL_A` | constant | `CIA1.control_a()` | `chipset_c64lib` | done |
| `CIA1_CONTROL_B` | constant | `CIA1.control_b()` | `chipset_c64lib` | done |
| `CIA2` | constant | `cia::CIA2`, `map::CIA2` | `chipset_c64lib` | done |
| `CIA2_DATA_PORT_A` | constant | `CIA2.pra()` | `chipset_c64lib` | done |
| `CIA2_DATA_PORT_B` | constant | `CIA2.prb()` | `chipset_c64lib` | done |
| `CIA2_DATA_DIR_A` | constant | `CIA2.ddra()` | `chipset_c64lib` | done |
| `CIA2_DATA_DIR_B` | constant | `CIA2.ddrb()` | `chipset_c64lib` | done |
| `CIA2_TIMER_A_LO` | constant | `CIA2.timer_a()`, `set_timer_a()` | `sys_cia` | done |
| `CIA2_TIMER_A_HI` | constant | `CIA2.timer_a()`, `set_timer_a()` | `sys_cia` | done |
| `CIA2_TIMER_B_LO` | constant | `CIA2.timer_b()`, `set_timer_b()` | `sys_cia` | done |
| `CIA2_TIMER_B_HI` | constant | `CIA2.timer_b()`, `set_timer_b()` | `sys_cia` | done |
| `CIA2_TOD_SEC10` | constant | `CIA2.tod()`, `set_tod()`, `set_alarm()` | `sys_cia` | done |
| `CIA2_TOD_SEC` | constant | `CIA2.tod()`, `set_tod()`, `set_alarm()` | `sys_cia` | done |
| `CIA2_TOD_MIN` | constant | `CIA2.tod()`, `set_tod()`, `set_alarm()` | `sys_cia` | done |
| `CIA2_TOD_HOUR` | constant | `CIA2.tod()`, `set_tod()`, `set_alarm()` | `sys_cia` | done |
| `CIA2_IO_BUFFER` | constant | `CIA2.sdr()` | `chipset_c64lib` | done |
| `CIA2_IRQ_CONTROL` | constant | `CIA2.interrupts()`, `enable_interrupts()`, `disable_interrupts()` | `chipset_c64lib`, `sys_cia` | done |
| `CIA2_CONTROL_A` | constant | `CIA2.control_a()` | `chipset_c64lib` | done |
| `CIA2_CONTROL_B` | constant | `CIA2.control_b()` | `chipset_c64lib` | done |
| `JOY_UP` | constant | `joystick::port2().up()` | `c64_joystick` | done |
| `JOY_DOWN` | constant | `joystick::port2().down()` | `c64_joystick` | done |
| `JOY_LEFT` | constant | `joystick::port2().left()` | `c64_joystick` | done |
| `JOY_RIGHT` | constant | `joystick::port2().right()` | `c64_joystick` | done |
| `JOY_FIRE` | constant | `joystick::port2().fire()` | `c64_joystick` | done |
| `BANK_0` | constant | `vic::Bank::B0` | `chipset_c64lib` | done |
| `BANK_1` | constant | `vic::Bank::B1` | `chipset_c64lib` | done |
| `BANK_2` | constant | `vic::Bank::B2` | `chipset_c64lib` | done |
| `BANK_3` | constant | `vic::Bank::B3` | `chipset_c64lib` | done |
| `setVICBank` | macro | `vic::set_bank` | `chipset_c64lib` | done |
| `disableCIAInterrupts` | macro | `disable_interrupts(CiaInterrupts::all())` for both CIAs | `chipset_c64lib` | done |

### `lib/mos6510.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `MOS_6510_DIRECTION` | constant | `cpu::ddr`, `cpu::set_ddr` | `sys_cpu` | done |
| `MOS_6510_IO` | constant | `cpu::port`, `cpu::set_port` | `sys_cpu` | done |
| `CASETTE_MOTOR_OFF` | constant | `CpuPort::CASSETTE_MOTOR_OFF` | `chipset_c64lib` | done |
| `CASETTE_SWITCH_CLOSED` | constant | `CpuPort::CASSETTE_SENSE` | `chipset_c64lib` | done |
| `CASETTE_DATA` | constant | `CpuPort::CASSETTE_OUT` | `chipset_c64lib` | done |
| `PLA_CHAREN` | constant | `CpuPort::CHAREN` | `chipset_c64lib` | done |
| `PLA_HIRAM` | constant | `CpuPort::HIRAM` | `chipset_c64lib` | done |
| `PLA_LORAM` | constant | `CpuPort::LORAM` | `chipset_c64lib` | done |
| `RAM_RAM_RAM` | constant | `mem::Config::AllRam` | `chipset_c64lib`, `mem_config` | done |
| `RAM_CHAR_RAM` | constant | `mem::Config::Char` | `chipset_c64lib`, `mem_config` | done |
| `RAM_CHAR_KERNAL` | constant | `mem::Config::CharKernal` | `chipset_c64lib`, `mem_config` | done |
| `BASIC_CHAR_KERNAL` | constant | `mem::Config::BasicCharKernal` | `chipset_c64lib`, `mem_config` | done |
| `RAM_IO_RAM` | constant | `mem::Config::Io` | `chipset_c64lib`, `mem_config` | done |
| `RAM_IO_KERNAL` | constant | `mem::Config::IoKernal` | `chipset_c64lib`, `mem_config` | done |
| `BASIC_IO_KERNAL` | constant | `mem::Config::BasicIoKernal` | `chipset_c64lib`, `mem_config` | done |
| `configureMemory` | macro | `mem::with`, `mem::prepare!`, `mem::switch` | `mem_config`, `mem_prepared` | done |
| `disableNMI` | macro | `irq::set_nmi_handler` with a function that does nothing | `chipset_c64lib` | done |

### `lib/sprites.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `spriteXReg` | function | `vic::SPRITE_X.get(sprite)` | `chipset_c64lib` | done |
| `spriteYReg` | function | `vic::SPRITE_Y.get(sprite)` | `chipset_c64lib` | done |
| `spriteMask` | function | `Sprite::bit` | `chipset_c64lib` | done |
| `spriteColorReg` | function | `vic::SPRITE_COLOR.get(sprite)` | `chipset_c64lib` | done |
| `locateSpriteX` | macro | `vic::set_sprite_x`. c64lib 0.5.0 never clears the ninth bit: from 257 to 5 gives 261 | `chipset_c64lib` | done |
| `locateSpriteY` | macro | `vic::SPRITE_Y.get(sprite).write(y)` | `chipset_c64lib` | done |
| `locateSprite` | macro | `vic::set_sprite_pos` | `chipset_c64lib` | done |
| `sh` | macro | `shape::sprite` (all 21 rows) | `chipset_shapes` | done |
| `sm` | macro | `shape::multicolor_sprite` (all 21 rows) | `chipset_shapes` | done |

### `lib/vic2.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `VIC2` | constant | `map::VIC` | `chipset_c64lib` | done |
| `SPRITE_0_X` | constant | `vic::SPRITE_X.get(Sprite::S0)` | `chipset_c64lib` | done |
| `SPRITE_0_Y` | constant | `vic::SPRITE_Y.get(Sprite::S0)` | `chipset_c64lib` | done |
| `SPRITE_1_X` | constant | `vic::SPRITE_X.get(Sprite::S1)` | `chipset_c64lib` | done |
| `SPRITE_1_Y` | constant | `vic::SPRITE_Y.get(Sprite::S1)` | `chipset_c64lib` | done |
| `SPRITE_2_X` | constant | `vic::SPRITE_X.get(Sprite::S2)` | `chipset_c64lib` | done |
| `SPRITE_2_Y` | constant | `vic::SPRITE_Y.get(Sprite::S2)` | `chipset_c64lib` | done |
| `SPRITE_3_X` | constant | `vic::SPRITE_X.get(Sprite::S3)` | `chipset_c64lib` | done |
| `SPRITE_3_Y` | constant | `vic::SPRITE_Y.get(Sprite::S3)` | `chipset_c64lib` | done |
| `SPRITE_4_X` | constant | `vic::SPRITE_X.get(Sprite::S4)` | `chipset_c64lib` | done |
| `SPRITE_4_Y` | constant | `vic::SPRITE_Y.get(Sprite::S4)` | `chipset_c64lib` | done |
| `SPRITE_5_X` | constant | `vic::SPRITE_X.get(Sprite::S5)` | `chipset_c64lib` | done |
| `SPRITE_5_Y` | constant | `vic::SPRITE_Y.get(Sprite::S5)` | `chipset_c64lib` | done |
| `SPRITE_6_X` | constant | `vic::SPRITE_X.get(Sprite::S6)` | `chipset_c64lib` | done |
| `SPRITE_6_Y` | constant | `vic::SPRITE_Y.get(Sprite::S6)` | `chipset_c64lib` | done |
| `SPRITE_7_X` | constant | `vic::SPRITE_X.get(Sprite::S7)` | `chipset_c64lib` | done |
| `SPRITE_7_Y` | constant | `vic::SPRITE_Y.get(Sprite::S7)` | `chipset_c64lib` | done |
| `SPRITE_MSB_X` | constant | `vic::SPRITE_X_MSB` | `chipset_c64lib` | done |
| `CONTROL_1` | constant | `vic::CONTROL1` | `chipset_c64lib` | done |
| `RASTER` | constant | `vic::RASTER`, `vic::raster_line` | `chipset_c64lib` | done |
| `LIGHTPEN_X` | constant | `vic::LIGHTPEN_X` | `chipset_c64lib` | done |
| `LIGHTPEN_Y` | constant | `vic::LIGHTPEN_Y` | `chipset_c64lib` | done |
| `SPRITE_ENABLE` | constant | `vic::SPRITE_ENABLE` | `chipset_c64lib` | done |
| `CONTROL_2` | constant | `vic::CONTROL2` | `chipset_c64lib` | done |
| `SPRITE_EXPAND_Y` | constant | `vic::SPRITE_EXPAND_Y` | `chipset_c64lib` | done |
| `MEMORY_CONTROL` | constant | `vic::MEMORY` | `chipset_c64lib` | done |
| `IRR` | constant | `vic::IRQ_STATUS` | `chipset_c64lib` | done |
| `IMR` | constant | `vic::IRQ_ENABLE` | `chipset_c64lib` | done |
| `SPRITE_PRIORITY` | constant | `vic::SPRITE_PRIORITY` | `chipset_c64lib` | done |
| `SPRITE_COL_MODE` | constant | `vic::SPRITE_MULTICOLOR` | `chipset_c64lib` | done |
| `SPRITE_EXPAND_X` | constant | `vic::SPRITE_EXPAND_X` | `chipset_c64lib` | done |
| `SPRITE_2S_COLLISION` | constant | `vic::SPRITE_SPRITE_COLLISION` | `chipset_c64lib` | done |
| `SPRITE_2B_COLLISION` | constant | `vic::SPRITE_BACKGROUND_COLLISION` | `chipset_c64lib` | done |
| `BORDER_COL` | constant | `vic::BORDER` | `chipset_c64lib` | done |
| `BG_COL_0` | constant | `vic::BACKGROUND0` | `chipset_c64lib` | done |
| `BG_COL_1` | constant | `vic::BACKGROUND1` | `chipset_c64lib` | done |
| `BG_COL_2` | constant | `vic::BACKGROUND2` | `chipset_c64lib` | done |
| `BG_COL_3` | constant | `vic::BACKGROUND3` | `chipset_c64lib` | done |
| `SPRITE_COL_0` | constant | `vic::SPRITE_MULTICOLOR0` | `chipset_c64lib` | done |
| `SPRITE_COL_1` | constant | `vic::SPRITE_MULTICOLOR1` | `chipset_c64lib` | done |
| `SPRITE_0_COLOR` | constant | `vic::SPRITE_COLOR.get(Sprite::S0)` | `chipset_c64lib` | done |
| `SPRITE_1_COLOR` | constant | `vic::SPRITE_COLOR.get(Sprite::S1)` | `chipset_c64lib` | done |
| `SPRITE_2_COLOR` | constant | `vic::SPRITE_COLOR.get(Sprite::S2)` | `chipset_c64lib` | done |
| `SPRITE_3_COLOR` | constant | `vic::SPRITE_COLOR.get(Sprite::S3)` | `chipset_c64lib` | done |
| `SPRITE_4_COLOR` | constant | `vic::SPRITE_COLOR.get(Sprite::S4)` | `chipset_c64lib` | done |
| `SPRITE_5_COLOR` | constant | `vic::SPRITE_COLOR.get(Sprite::S5)` | `chipset_c64lib` | done |
| `SPRITE_6_COLOR` | constant | `vic::SPRITE_COLOR.get(Sprite::S6)` | `chipset_c64lib` | done |
| `SPRITE_7_COLOR` | constant | `vic::SPRITE_COLOR.get(Sprite::S7)` | `chipset_c64lib` | done |
| `COLOR_RAM` | constant | `color_ram::BASE`, `map::COLOR_RAM` | `chipset_c64lib` | done |
| `TOP_SCREEN_RASTER_POS` | constant | `vic::FIRST_LINE` is the first line of the screen, 51; c64lib has the one above, 50 | `chipset_modes` | done |
| `RASTER_MAX_PAL` | constant | `vic::PAL_LINES` | `machine_c64lib` | done |
| `RASTER_MAX_NTSC` | constant | `vic::NTSC_LINES` | `machine_c64lib` | done |
| `CONTROL_1_RASTER8` | constant | `vic::Control1::RASTER8` | `chipset_c64lib` | done |
| `CONTROL_1_ECM` | constant | `vic::Control1::EXTENDED_COLOR` | `chipset_c64lib` | done |
| `CONTROL_1_BMM` | constant | `vic::Control1::BITMAP` | `chipset_c64lib` | done |
| `CONTROL_1_DEN` | constant | `vic::Control1::DISPLAY_ON` | `chipset_c64lib` | done |
| `CONTROL_1_RSEL` | constant | `vic::Control1::ROWS25` | `chipset_c64lib` | done |
| `CONTROL_2_RES` | constant | `vic::Control2::RES` | `chipset_c64lib` | done |
| `CONTROL_2_MCM` | constant | `vic::Control2::MULTICOLOR` | `chipset_c64lib` | done |
| `CONTROL_2_CSEL` | constant | `vic::Control2::COLS40` | `chipset_c64lib` | done |
| `IRR_IRQ` | constant | `vic::Interrupts::IRQ` | `chipset_c64lib` | done |
| `IRR_LIGHTPEN` | constant | `vic::Interrupts::LIGHTPEN` | `chipset_c64lib` | done |
| `IRR_SPR_SPR` | constant | `vic::Interrupts::SPRITE_SPRITE` | `chipset_c64lib` | done |
| `IRR_SPR_BG` | constant | `vic::Interrupts::SPRITE_BACKGROUND` | `chipset_c64lib` | done |
| `IRR_RASTER` | constant | `vic::Interrupts::RASTER` | `chipset_c64lib` | done |
| `IMR_LIGHTPEN` | constant | `vic::Interrupts::LIGHTPEN` | `chipset_c64lib` | done |
| `IMR_SPR_SPR` | constant | `vic::Interrupts::SPRITE_SPRITE` | `chipset_c64lib` | done |
| `IMR_SPR_BG` | constant | `vic::Interrupts::SPRITE_BACKGROUND` | `chipset_c64lib` | done |
| `IMR_RASTER` | constant | `vic::Interrupts::RASTER` | `chipset_c64lib` | done |
| `STANDARD_TEXT_MODE` | constant | `vic::Mode::Text` | `chipset_modes` | done |
| `MULTICOLOR_TEXT_MODE` | constant | `vic::Mode::MulticolorText` | `chipset_modes` | done |
| `STANDARD_BITMAP_MODE` | constant | `vic::Mode::Bitmap` | `chipset_modes` | done |
| `MULTICOLOR_BITMAP_MODE` | constant | `vic::Mode::MulticolorBitmap` | `chipset_modes` | done |
| `EXTENDED_TEXT_MODE` | constant | `vic::Mode::ExtendedColorText` | `chipset_modes` | done |
| `MODE_ECM` | constant | `vic::Control1::EXTENDED_COLOR` | `chipset_c64lib` | done |
| `MODE_BMM` | constant | `vic::Control1::BITMAP` | `chipset_c64lib` | done |
| `MODE_MCM` | constant | `vic::Control2::MULTICOLOR` | `chipset_c64lib` | done |
| `TEXT_SCREEN_WIDTH` | constant | `screen::COLUMNS` | `c64_screen` | done |
| `getTextOffset` | function | `screen::cell` | `chipset_c64lib`, `chipset_cell_fail` | done |
| `getTextMemory` | function | `MemoryPointers::new`, `VideoLayout::pointers` | `chipset_c64lib`, `mem_video` | done |
| `configureTextMemory` | macro | `VideoLayout::text(...).apply()`, `vic::MEMORY` | `chipset_c64lib`, `mem_video` | done |
| `getBitmapMemory` | function | `MemoryPointers::new`, `VideoLayout::pointers` | `chipset_c64lib`, `mem_video` | done |
| `configureBitmapMemory` | macro | `VideoLayout::bitmap(...).apply()`, `vic::MEMORY` | `chipset_c64lib`, `mem_video` | done |
| `calculateControl1ForMode` | function | `vic::Mode::control1` | `chipset_c64lib` | done |
| `calculateControl2ForMode` | function | `vic::Mode::control2` | `chipset_c64lib` | done |
| `setVideoMode` | macro | `vic::set_mode`; with raster interrupts `irq::set_mode` | `chipset_modes`, `irq_raster` | done |
| `setRaster` | macro | `vic::set_raster_compare` | `chipset_c64lib` | done |
| `irqEnter` | macro | `irq::set_rasters` (the crate saves the registers) | `irq_raster` | done |
| `irqExit` | macro | `irq::set_rasters` with a table. c64lib 0.5.0, with the line from memory, changes that memory: the second interrupt comes 256 lines too early | `irq_raster` | done |
| `debugBorder` | macro | `vic::BORDER.write(color)`, with `if DEBUG` around it | `sys_vic` | done |
| `debugBorderStart` | macro | as `debugBorder` | `sys_vic` | done |
| `debugBorderEnd` | macro | as `debugBorder` | `sys_vic` | done |
| `detectNtsc` | macro | `kernal::is_pal`, `kernal::clock_hz` | `machine_c64lib` | done |
| `rotateCharRight` | macro | `shape::rotate_right`; also `rotate_left` | `chipset_shapes` | done |
| `rotateCharBottom` | macro | `shape::rotate_down`; also `rotate_up` | `chipset_shapes` | done |

## text 0.5.0 (8b01a4e)


### `lib/scroll1x1.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `scroll1x1` | macro | `screen::Scroller`: `step`, and in dots `advance` | `text_c64lib` | done |

### `lib/sub/out-hex-nibble.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `outHexNibble` | subroutine | `screen::print_hex` (both digits), `print!("{:x}", n)` | `text_c64lib` | done |

### `lib/sub/out-hex.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `outHex` | subroutine | `screen::print_hex` | `text_c64lib` | done |

### `lib/sub/out-text.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `outText` | subroutine | `screen::move_to`, `screen::print` | `text_c64lib` | done |

### `lib/text.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `incText` | macro | `screen::codes(text, add)` | `text_c64lib` | done |
| `outHexNibbleOfs` | macro | `screen::codes("0123456789ABCDEF", add)` and an index | `text_c64lib` | done |
| `copyScreenBlock` | macro | `screen::draw_block` | `text_c64lib` | done |
| `outTextXYC` | macro | `screen::set_text_color`, `screen::move_to`, `screen::print`. c64lib 0.5.0 is right only for the first call, and not in row 0 | `text_c64lib` | done |
| `outNumberXYC` | macro | the same with `screen::print_hex`; the same mistakes in c64lib | `text_c64lib` | done |

### `lib/tiles-2x2.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `Tile2Config` | struct | `tiles::View::new`, `tiles::Map`, `tiles::Tiles` | `text_tiles` | done |
| `toTileCommonConfig` | function | not needed: one `View` for everything | `text_tiles` | done |
| `tile2Init` | macro | `tiles::View::new` | `text_tiles` | done |
| `_t2_initMapOffsets` | macro | not needed: `View` multiplies once for each new row or column | `text_tiles` | done |
| `_t2_decodeTile` | macro | `tiles::Map::tile` | `text_tiles` | done |
| `decodeTile` | macro | `tiles::Map::tile`, `tiles::Map::tile_at` (in dots) | `text_tiles` | done |
| `drawTile` | macro | `tiles::View::draw` draws all of them | `text_tiles` | done |
| `shiftScreenLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |
| `shiftColorRamLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `decodeScreenRight` | macro | `tiles::View::scroll_to` | `text_tiles`, `text_tiles_scroll` | done |
| `decodeColorRight` | macro | `tiles::View::scroll_to` | `text_tiles`, `text_tiles_scroll` | done |
| `_t2_decodeScreenRight` | macro | `tiles::View::scroll_to`. With half a tile of vertical offset c64lib 0.5.0 writes to row 0 of the screen and the other rows without the offset | `text_tiles`, `text_tiles_scroll` | done |
| `_t2_decodeColorRight` | macro | `tiles::View::scroll_to`; the same mistake in c64lib | `text_tiles`, `text_tiles_scroll` | done |
| `_t2_validate` | macro | the checks in `tiles::View::new` | `text_tiles_fail` | done |

### `lib/tiles-color-ram-shift.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `_t2_calculateXOffset` | macro | not needed outside of `View` | `text_tiles_scroll` | done |
| `_t2_calculateYOffset` | macro | not needed outside of `View` | `text_tiles_scroll` | done |
| `_t2_shiftColorRamLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftColorRamRight` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftColorRamTop` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftColorRamBottom` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftColorRamTopLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftColorRamTopRight` | macro | `tiles::View::scroll_to`. c64lib 0.5.0 calls the one for top left here | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftColorRamBottomLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftColorRamBottomRight` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftInterleavedLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftInterleavedRight` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftInterleavedTop` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftInterleavedBottom` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftInterleavedTopLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftInterleavedTopRight` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftInterleavedBottomLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |
| `_t2_shiftInterleavedBottomRight` | macro | `tiles::View::scroll_to` | `text_tiles_scroll`, `machine_tiles` | done |

### `lib/tiles-common.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `TileCommonConfig` | struct | `tiles::View::new`, `tiles::View::with_panel` | `text_tiles`, `text_tiles_scroll` | done |
| `_t2_screenAddress` | function | `VideoLayout::screen` | `mem_video` | done |
| `_t2_pageToPageNumber` | function | `VideoLayout::pointers` | `mem_video` | done |

### `lib/tiles-screen-shift.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `_t2_shiftScreenLeft` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |
| `_t2_shiftScreenLeftTop` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |
| `_t2_shiftScreenTop` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |
| `_t2_shiftScreenRightTop` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |
| `_t2_shiftScreenRight` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |
| `_t2_shiftScreenRightBottom` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |
| `_t2_shiftScreenBottom` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |
| `_t2_shiftScreenLeftBottom` | macro | `tiles::View::scroll_to` | `text_tiles_scroll` | done |

## copper64 0.6.0 (6d4b092)


### `lib/copper64.asm`

| c64lib | Kind | Rust | Test | Status |
|---|---|---|---|---|
| `IRQH_BORDER_COL` | constant | `copper::border` | `machine_copper` | done |
| `IRQH_BG_COL_0` | constant | `copper::background` | `machine_copper` | done |
| `IRQH_BG_COL_1` | constant | `copper::background1` | `machine_copper` | done |
| `IRQH_BG_COL_2` | constant | `copper::background2` | `machine_copper` | done |
| `IRQH_BG_COL_3` | constant | `copper::background3` | `machine_copper` | done |
| `IRQH_BORDER_BG_0_COL` | constant | `copper::border_and_background` with the same colour twice | `machine_copper` | done |
| `IRQH_BORDER_BG_0_DIFF` | constant | `copper::border_and_background` | `machine_copper` | done |
| `IRQH_MEM_BANK` | constant | `copper::memory` | `machine_copper` | done |
| `IRQH_MODE_MEM` | constant | `copper::mode` | `machine_copper` | done |
| `IRQH_JSR` | constant | `Raster::new`, `Raster::stable` in the same list | `machine_copper` | done |
| `IRQH_MODE_HIRES_BITMAP` | constant | `copper::mode` | `machine_copper` | done |
| `IRQH_MODE_MULTIC_BITMAP` | constant | `copper::mode` | `machine_copper` | done |
| `IRQH_MODE_HIRES_TEXT` | constant | `copper::mode` | `machine_copper` | done |
| `IRQH_MODE_MULTIC_TEXT` | constant | `copper::mode` | `machine_copper` | done |
| `IRQH_MODE_EXTENDED_TEXT` | constant | `copper::mode` | `machine_copper` | done |
| `IRQH_FULL_RASTER_BAR` | constant | `copper::bar`; below it the old colours are back | `machine_copper` | done |
| `IRQH_BG_RASTER_BAR` | constant | `copper::background_bar` | `machine_copper` | done |
| `IRQH_HSCROLL` | constant | `copper::scroll_x` | `machine_copper`, `machine_copper_lines` | done |
| `IRQH_HSCROLL_MAP` | constant | `copper::wave` | `machine_copper`, `machine_copper_lines` | done |
| `IRQH_MEMORY_CONTROL` | constant | `copper::memory` | `machine_copper` | done |
| `IRQH_VSCROLL` | constant | `copper::memory_and_scroll_y`, `copper::scroll_y` | `machine_copper` | done |
| `IRQH_VSCROLL_NTSC` | constant | the same; every entry is exact on PAL and NTSC | `machine_copper` | done |
| `IRQH_CTRL_RASTER8` | constant | not needed: lines are `u16` | `machine_copper` | done |
| `IRQH_SKIP` | constant | `copper::nothing` | `machine_copper` | done |
| `IRQH_LOOP` | constant | not needed: a list begins again in every picture | `machine_copper` | done |
| `_stabilize` | macro | not needed: every entry is exact; for your own code `Raster::stable` | `machine_copper`, `machine_copper_lines` | done |
| `_stabilizeCommonEnd` | macro | the same | `machine_copper_lines` | done |
| `_cycleDelay` | macro | not needed outside of the entries | `machine_copper_lines` | done |
| `_cycleRaster` | macro | the same | `machine_copper_lines` | done |
| `_setMasterIrqHandler` | macro | `irq::set_rasters` | `irq_raster` | done |
| `_setBankMemoryAndMode` | macro | `copper::mode` | `machine_copper` | done |
| `_handlersToHashmap` | function | not needed: only the routines a program uses are in it | `machine_copper` | done |
| `_has` | function | the same | `machine_copper` | done |
| `copperEntry` | macro | the functions of `copper`; `copper::Copper::set` while the list runs | `machine_copper`, `copper_fail` | done |
| `copperLoop` | macro | not needed: `copper::Copper::new` knows the length | `machine_copper` | done |
| `startCopper` | macro | `copper::Copper::new`, `copper::Copper::start` | `machine_copper` | done |
| `stopCopper` | macro | `copper::Copper::stop` | `machine_copper` | done |
