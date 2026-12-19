// Tests of the logic in tools.js (case c64rs-site-js): node --test tools.test.js
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const L = require("./tools.js");

test("a sprite's rows become the bytes shape::sprite makes", () => {
  const grid = L.empty("sprite", false);
  grid[0][0] = 1; // the leftmost dot: the highest bit of the first byte
  grid[0][23] = 1; // the rightmost: the lowest bit of the third
  grid[20][8] = 1;
  const b = L.toBytes(grid, false);
  assert.equal(b.length, 63);
  assert.deepEqual(b.slice(0, 3), [0x80, 0x00, 0x01]);
  assert.equal(b[61], 0x80);
  assert.deepEqual(L.fromBytes(b, "sprite", false), grid);
});

test("multicolour: two bits a dot, .+o# are 0 to 3 (as shape::multicolor)", () => {
  const grid = L.empty("character", true);
  grid[0] = [0, 1, 2, 3];
  assert.equal(L.toBytes(grid, true)[0], 0b00_01_10_11);
  assert.equal(L.rowText(grid[0], true), ".+o#");
  assert.deepEqual(L.fromBytes(L.toBytes(grid, true), "character", true), grid);
});

test("Rust code and back", () => {
  const grid = L.empty("character", false);
  grid[3] = [1, 1, 1, 1, 1, 1, 1, 1];
  const code = L.toRust(grid, "character", false, "BAR");
  assert.match(code, /^static BAR: \[u8; 8\] = shape::character\(\[\n {4}"\.\.\.\.\.\.\.\.",/);
  assert.match(code, /"########",/);
  const back = L.fromRust(code, "character");
  assert.equal(back.multi, false);
  assert.deepEqual(back.grid, grid);
  // A multicolour sprite: 21 rows of 12.
  const m = L.empty("sprite", true);
  m[5][0] = 3;
  const mc = L.toRust(m, "sprite", true, "MAN");
  assert.match(mc, /shape::multicolor_sprite/);
  assert.deepEqual(L.fromRust(mc, "sprite"), { grid: m, multi: true });
  // What shape:: refuses, the editor refuses too.
  assert.ok(L.fromRust('"........"', "character").error);
  assert.ok(L.fromRust(code.replace('"########"', '"### ####"'), "character").error);
  assert.ok(L.fromRust(mc.replace('"#...........",', '"#..........x",'), "sprite").error);
});

test("hires to multicolour and back keeps the shape's width", () => {
  const grid = L.empty("sprite", false);
  grid[0][2] = 1;
  const m = L.convert(grid, true);
  assert.equal(m[0].length, 12);
  assert.equal(m[0][1], 2);
  const h = L.convert(m, false);
  assert.equal(h[0].length, 24);
  assert.equal(h[0][2], 1);
  assert.equal(h[0][3], 1);
});

test("raster lines: sprites and bad lines, as measured (docs/c64-notes.md)", () => {
  assert.equal(L.free("pal", false, 0), 63);
  // One sprite: its 2 cycles and the 3 before them.
  assert.equal(L.free("pal", false, 1), 58);
  // All 8: 19 cycles ("0 to 19 cycles per line").
  assert.equal(L.free("pal", false, 0xff), 44);
  // A bad line: 43 cycles.
  assert.equal(L.free("pal", true, 0), 20);
  // A bad line with 8 sprites: about 1 cycle.
  assert.equal(L.free("pal", true, 0xff), 1);
  // Sprites 0 and 2 share the time sprite 1 would need: their windows overlap.
  assert.equal(L.stolen("pal", false, 0b101).size, 9);
  // NTSC: 65 cycles, the same costs.
  assert.equal(L.free("ntsc", false, 0xff), 65 - 19);
  assert.equal(L.free("ntscold", true, 0), 64 - 43);
  // Sprite 3's window begins in the line before: cycles 61 to 63 and 1 to 2 of a PAL line.
  assert.deepEqual([...L.stolen("pal", false, 1 << 3)].sort((a, b) => a - b), [1, 2, 61, 62, 63]);
});

test("bad lines: every 8th line of $30 to $F7, at YSCROLL", () => {
  const bad = [];
  for (let l = 0; l < 312; l++) if (L.isBadLine(l, 3)) bad.push(l);
  assert.equal(bad.length, 25);
  assert.equal(bad[0], 0x33);
  assert.equal(bad[24], 0xf3);
  const frame = L.range("pal", 0, 311, { yscroll: 3 });
  assert.equal(frame.all, 19656);
  assert.equal(frame.cycles, 19656 - 25 * 43);
  assert.equal(L.range("pal", 0, 311, { screen: false }).cycles, 19656);
});

test("the SID's envelope, as reSID measured it", () => {
  assert.equal(L.RATE.length, 16);
  // reSID: a full envelope with A = D = 1, S = 0 takes (255 + 162*1 + 39*2 + 28*4 + 12*8 + 8*16 + 6*30) * 32 =
  // 32,352 cycles, "the timed value" on the chip. (Its comment says 756 * 32; the sum is 1,011.)
  assert.equal(L.fullLength(1, 1, 0), 32352);
  // Attack 0: 255 steps of 9 cycles, the data sheet's 2 ms.
  assert.equal(255 * L.RATE[0], 2295);
  // The curve: up to 255, down to the sustain level, held, then down to 0.
  const pts = L.envelope(0, 0, 8, 0, 100000);
  assert.deepEqual(pts[1], [2295, 255]);
  assert.equal(pts.find((p) => p[1] === 136)[1], 136);
  assert.equal(pts[pts.length - 1][1], 0);
  for (let i = 1; i < pts.length; i++) assert.ok(pts[i][0] >= pts[i - 1][0]);
  // A gate shorter than the attack: the release starts from where the envelope is.
  const short = L.envelope(15, 0, 15, 0, 1000);
  assert.ok(short[1][1] < 255);
  assert.equal(short[short.length - 1][1], 0);
});

test("register values as flags", () => {
  // As c64-sys names the bits of $D011.
  const reg = { type: "Control1", flags: [{ name: "YSCROLL", mask: 0x07 }, { name: "ROWS25", mask: 0x08 }, { name: "DISPLAY_ON", mask: 0x10 }, { name: "BITMAP", mask: 0x20 }, { name: "EXTENDED_COLOR", mask: 0x40 }, { name: "RASTER8", mask: 0x80 }] };
  assert.equal(L.flagsExpr(reg, 0x1b), "Control1::DISPLAY_ON | Control1::ROWS25 | Control1::from_bits_retain(0x03)");
  assert.equal(L.flagsExpr(reg, 0x1f), "Control1::DISPLAY_ON | Control1::ROWS25 | Control1::YSCROLL");
  assert.equal(L.flagsExpr(reg, 0), "Control1::empty()");
  assert.equal(L.c64hex(0xd011, 4), "$D011");
  assert.equal(L.bin(5, 8), "%00000101");
});

test("colours: the code, and a warning for text that can't be read", () => {
  assert.equal(L.colorCode("Black", "Blue", "White"), "vic::BORDER.write(Color::Black);\nvic::BACKGROUND0.write(Color::Blue);\nscreen::set_text_color(Color::White);\nscreen::clear();");
  assert.ok(L.contrast("#000000", "#ffffff") > 0.9);
  assert.ok(L.contrast("#68372b", "#352879") < 0.12);
});
