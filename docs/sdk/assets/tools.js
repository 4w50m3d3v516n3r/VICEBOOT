// The pages to try things out (ADR 0080): colours, sprite and character editors, the register explorer, the raster
// time calculator and the SID's envelope. Plain JavaScript, no libraries, nothing from outside.
//
// The first half is logic without the page: Node.js tests it (tools.test.js, case c64rs-site-js). The second half
// builds the tools into the elements `<div class="tool" data-tool="...">` that the site's Markdown makes from
// `![caption](tool:<name>)`. The machine's data (palette, registers) comes from c64data.js, which xtask writes from
// the SDK's sources, so that it can't drift from them.
(function (root) {
  "use strict";

  // ---------------------------------------------------------------- logic

  const L = {};

  /// The machines: cycles per line, lines per picture, clock in Hz.
  L.MACHINES = {
    pal: { cycles: 63, lines: 312, hz: 985248 },
    ntsc: { cycles: 65, lines: 263, hz: 1022727 },
    ntscold: { cycles: 64, lines: 262, hz: 1022727 },
  };

  // --- shapes: sprites (24 × 21) and characters (8 × 8), as shape::sprite and friends write them

  /// Dots per row and rows: `kind` "sprite" or "character", `multi` for multicolour (wide dots).
  L.shapeSize = function (kind, multi) {
    const w = kind === "sprite" ? 24 : 8;
    return { width: multi ? w / 2 : w, rows: kind === "sprite" ? 21 : 8, bits: multi ? 2 : 1 };
  };

  /// The dots of a row (numbers 0 to 3) as a string: `.#` for hires, `.+o#` for multicolour.
  L.rowText = function (dots, multi) {
    const chars = multi ? ".+o#" : ".#";
    return dots.map((d) => chars[d]).join("");
  };

  /// A grid of dots (rows of numbers) as bytes, as the VIC reads them: the leftmost dot in the highest bits.
  L.toBytes = function (grid, multi) {
    const bits = multi ? 2 : 1;
    const out = [];
    for (const row of grid) {
      let byte = 0, n = 0;
      for (const d of row) {
        byte = (byte << bits) | d;
        n += bits;
        if (n === 8) { out.push(byte); byte = 0; n = 0; }
      }
    }
    return out;
  };

  /// Bytes back to a grid.
  L.fromBytes = function (bytes, kind, multi) {
    const s = L.shapeSize(kind, multi);
    const perRow = (s.width * s.bits) / 8;
    const grid = [];
    for (let r = 0; r < s.rows; r++) {
      const row = [];
      for (let k = 0; k < perRow; k++) {
        const byte = bytes[r * perRow + k] || 0;
        for (let sh = 8 - s.bits; sh >= 0; sh -= s.bits) row.push((byte >> sh) & (s.bits === 2 ? 3 : 1));
      }
      grid.push(row);
    }
    return grid;
  };

  /// An empty grid.
  L.empty = function (kind, multi) {
    const s = L.shapeSize(kind, multi);
    return Array.from({ length: s.rows }, () => new Array(s.width).fill(0));
  };

  /// The Rust code for a shape: a `static` with `shape::sprite`, `shape::multicolor_sprite`, `shape::character` or
  /// `shape::multicolor_character`.
  L.toRust = function (grid, kind, multi, name) {
    const f = (multi ? "multicolor_" : "") + kind;
    const n = kind === "sprite" ? 63 : 8;
    const rows = grid.map((r) => '    "' + L.rowText(r, multi) + '",').join("\n");
    return "static " + name + ": [u8; " + n + "] = shape::" + f + "([\n" + rows + "\n]);";
  };

  /// The rows of a shape from Rust code (or any text with the rows in quotes). Returns { grid, multi } or an error
  /// text.
  L.fromRust = function (text, kind) {
    const rows = [...text.matchAll(/"([^"\n]*)"/g)].map((m) => m[1]);
    const want = L.shapeSize(kind, false).rows;
    if (rows.length !== want) return { error: "rows " + rows.length + " / " + want };
    const wide = L.shapeSize(kind, false).width;
    const multi = rows[0].length === wide / 2;
    const s = L.shapeSize(kind, multi);
    const grid = [];
    for (const r of rows) {
      if (r.length !== s.width) return { error: "length " + r.length + " / " + s.width };
      const row = [];
      for (const c of r) {
        if (multi) {
          const d = ".+o#".indexOf(c);
          if (d < 0) return { error: "char " + c };
          row.push(d);
        } else {
          if (c === " ") return { error: "char space" };
          row.push(c === "." ? 0 : 1);
        }
      }
      grid.push(row);
    }
    return { grid, multi };
  };

  /// Hires to multicolour and back: two dots become one wide dot (the left one's colour wins if they differ), and
  /// a wide dot becomes two.
  L.convert = function (grid, toMulti) {
    return grid.map((row) => {
      const out = [];
      if (toMulti) {
        for (let i = 0; i < row.length; i += 2) out.push(row[i] || row[i + 1] ? 2 : 0);
      } else {
        for (const d of row) { const v = d ? 1 : 0; out.push(v, v); }
      }
      return out;
    });
  };

  // --- the raster line's cycles (counted as in Christian Bauer's VIC article, 1 to 63 on PAL)

  /// The cycle in which the VIC reads sprite `s`'s pointer (its first of two cycles). Sprites 3 to 7 at the start
  /// of the line, 0 to 2 at its end; the NTSC VICs' extra cycles come before sprite 0.
  L.spriteCycle = function (machine, s) {
    const extra = L.MACHINES[machine].cycles - 63;
    return s >= 3 ? 1 + 2 * (s - 3) : 58 + extra + 2 * s;
  };

  /// The cycles of one line that the processor doesn't get, as a Set of cycle numbers (1 to cycles): for each sprite
  /// in `sprites` (a bit mask) the VIC stops the processor 3 cycles before its 2 cycles; a bad line holds it from
  /// cycle 12 to 54 (3 to stop it, 40 to read the characters).
  L.stolen = function (machine, badLine, sprites) {
    const n = L.MACHINES[machine].cycles;
    const set = new Set();
    for (let s = 0; s < 8; s++) {
      if (!(sprites & (1 << s))) continue;
      const p = L.spriteCycle(machine, s);
      for (let c = p - 3; c <= p + 1; c++) set.add(((c - 1 + n) % n) + 1);
    }
    if (badLine) for (let c = 12; c <= 54; c++) set.add(c);
    return set;
  };

  /// The cycles the processor gets in one line.
  L.free = function (machine, badLine, sprites) {
    return L.MACHINES[machine].cycles - L.stolen(machine, badLine, sprites).size;
  };

  /// Is `line` a bad line, with the screen on and `yscroll` (0 to 7) in $D011? Lines $30 to $F7.
  L.isBadLine = function (line, yscroll) {
    return line >= 0x30 && line <= 0xf7 && (line & 7) === yscroll;
  };

  /// From line `from` to `to` (both included): how many lines, bad lines, and cycles for the processor, with the
  /// sprites `sprites` in every line from `spritesFrom` to `spritesTo`, and the screen on or off.
  L.range = function (machine, from, to, opts) {
    const o = Object.assign({ yscroll: 3, screen: true, sprites: 0, spritesFrom: 0, spritesTo: -1 }, opts || {});
    let lines = 0, bad = 0, cycles = 0;
    for (let l = from; l <= to; l++) {
      const b = o.screen && L.isBadLine(l, o.yscroll);
      const s = l >= o.spritesFrom && l <= o.spritesTo ? o.sprites : 0;
      lines++;
      if (b) bad++;
      cycles += L.free(machine, b, s);
    }
    return { lines, bad, cycles, all: lines * L.MACHINES[machine].cycles };
  };

  // --- the SID's envelope (facts from reSID's envelope.cc in VICE: measured on the chip)

  /// Cycles per step of the envelope counter, for the values 0 to 15 of attack, decay and release.
  L.RATE = [9, 32, 63, 95, 149, 220, 267, 313, 392, 977, 1954, 3126, 3907, 11720, 19532, 31251];
  /// Attack goes from 0 to 255 in 2 ms to 8 s; decay and release take three times as long.
  L.ATTACK_MS = [2, 8, 16, 24, 38, 56, 68, 80, 100, 250, 500, 800, 1000, 3000, 5000, 8000];
  L.DECAY_MS = [6, 24, 48, 72, 114, 168, 204, 240, 300, 750, 1500, 2400, 3000, 9000, 15000, 24000];

  /// Going down from `level`, each step takes this many rate periods: 1 above 93, then 2, 4, 8, 16 and 30, a curve
  /// made of six straight pieces.
  L.downPeriods = function (level) {
    return level > 93 ? 1 : level > 54 ? 2 : level > 26 ? 4 : level > 14 ? 8 : level > 6 ? 16 : 30;
  };

  /// The envelope as points [cycle, level] (level 0 to 255): attack, decay to the sustain level (sustain × 17), held
  /// while the gate is on (`gate` cycles from the start), then release to 0. A gate that ends early starts the
  /// release from where the envelope is.
  L.envelope = function (a, d, s, r, gate) {
    const pts = [[0, 0]];
    let t = 0, level = 0;
    const sustain = s * 17;
    // Attack: one step up per period.
    const ap = L.RATE[a];
    if (gate >= 255 * ap) {
      t = 255 * ap; level = 255;
    } else {
      level = Math.floor(gate / ap); t = gate;
      pts.push([t, level]);
      return L.release(pts, t, level, r);
    }
    pts.push([t, level]);
    // Decay, down to the sustain level, while the gate is on.
    const dp = L.RATE[d];
    while (level > sustain) {
      const step = dp * L.downPeriods(level);
      if (t + step > gate) break;
      t += step; level--;
      if (L.downPeriods(level + 1) !== L.downPeriods(level) || level === sustain) pts.push([t, level]);
    }
    if (t < gate) { t = gate; pts.push([t, level]); }
    return L.release(pts, t, level, r);
  };

  L.release = function (pts, t, level, r) {
    const rp = L.RATE[r];
    while (level > 0) {
      t += rp * L.downPeriods(level);
      level--;
      if (level === 0 || L.downPeriods(level + 1) !== L.downPeriods(level)) pts.push([t, level]);
    }
    return pts;
  };

  /// The cycles a whole envelope takes when the gate is held until the decay ends (or forever, with sustain).
  L.fullLength = function (a, d, s) {
    let t = 255 * L.RATE[a];
    for (let l = 255; l > s * 17; l--) t += L.RATE[d] * L.downPeriods(l);
    return t;
  };

  // --- registers

  /// The Rust expression for the bits `value` of a register of the type `reg` ({ type, flags: [{ name, mask }] }):
  /// the named flags it contains, `from_bits_retain` for bits without a name.
  L.flagsExpr = function (reg, value) {
    const names = [];
    let rest = value;
    // Several bits under one name first (a field), then single bits.
    const flags = reg.flags.slice().sort((x, y) => L.popcount(y.mask) - L.popcount(x.mask));
    for (const f of flags) {
      if (f.mask !== 0 && (rest & f.mask) === f.mask) { names.push(f); rest &= ~f.mask; }
    }
    names.sort((x, y) => y.mask - x.mask);
    let e = names.map((f) => reg.type + "::" + f.name).join(" | ");
    if (rest) e = (e ? e + " | " : "") + reg.type + "::from_bits_retain(" + L.hex(rest, 2) + ")";
    return e || reg.type + "::empty()";
  };

  L.popcount = function (x) { let n = 0; while (x) { n += x & 1; x >>>= 1; } return n; };
  L.hex = function (v, digits) { return "0x" + v.toString(16).toUpperCase().padStart(digits, "0"); };
  L.c64hex = function (v, digits) { return "$" + v.toString(16).toUpperCase().padStart(digits, "0"); };
  L.bin = function (v, width) { return "%" + v.toString(2).padStart(width, "0"); };

  /// The colours: the code that sets border, background and text colour.
  L.colorCode = function (border, background, text) {
    return "vic::BORDER.write(Color::" + border + ");\nvic::BACKGROUND0.write(Color::" + background +
      ");\nscreen::set_text_color(Color::" + text + ");\nscreen::clear();";
  };

  /// How far apart two colours are for the eye (0 to 1), from their brightness: text needs about 0.25 to be easy
  /// to read.
  L.contrast = function (rgbA, rgbB) {
    const y = (rgb) => {
      const n = parseInt(rgb.slice(1), 16);
      return (0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
    };
    return Math.abs(y(rgbA) - y(rgbB));
  };

  if (typeof module === "object" && module.exports) {
    module.exports = L;
    return;
  }

  // ---------------------------------------------------------------- the pages

  const doc = root.document;
  const C64 = root.C64 || { palette: [], registers: [] };
  const de = doc.documentElement.lang === "de";
  const T = (en, deText) => (de ? deText : en);

  /// An element: el("div", { class: "x", onclick: f }, child, "text", ...).
  function el(tag, attrs, ...kids) {
    const e = doc.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
      else if (v !== false && v != null) e.setAttribute(k, v === true ? "" : v);
    }
    for (const k of kids) if (k != null) e.append(k.nodeType ? k : String(k));
    return e;
  }

  /// A block of code with a button that copies it.
  function codeBox() {
    const code = el("code");
    const copy = el("button", { class: "tool-copy", type: "button" }, T("Copy", "Kopieren"));
    copy.addEventListener("click", async () => {
      try { await navigator.clipboard.writeText(code.textContent); copy.textContent = T("Copied", "Kopiert"); } catch (e) { copy.textContent = "–"; }
      setTimeout(() => (copy.textContent = T("Copy", "Kopieren")), 1200);
    });
    const box = el("div", { class: "tool-code" }, el("pre", { class: "code" }, code), copy);
    return { box, set: (t) => (code.textContent = t) };
  }

  function select(options, value, onchange) {
    const s = el("select", { onchange: () => onchange(s.value) });
    for (const [v, label] of options) s.append(el("option", { value: v, selected: v === value }, label));
    return s;
  }

  function label(text, input) { return el("label", { class: "tool-field" }, el("span", null, text), input); }

  function number(value, min, max, onchange) {
    const i = el("input", { type: "number", value, min, max });
    i.addEventListener("input", () => {
      const v = Math.max(min, Math.min(max, parseInt(i.value, 10) || 0));
      onchange(v);
    });
    return i;
  }

  const machineOptions = [["pal", "PAL"], ["ntsc", "NTSC"], ["ntscold", T("old NTSC", "altes NTSC")]];
  const rgb = (name) => (C64.palette.find((c) => c.name === name) || { rgb: "#000000" }).rgb;

  // --- the 16 colours

  function colors(box) {
    const state = { border: "LightBlue", background: "Blue", text: "LightBlue" };
    let target = "background";
    const screen = el("div", { class: "tool-screen" });
    const inner = el("div", { class: "tool-screen-inner" });
    const line1 = el("div", null, "**** COMMODORE 64 BASIC V2 ****");
    const line2 = el("div", null, "READY.");
    inner.append(line1, el("div", null, "\u00a0"), line2);
    screen.append(inner);
    const hint = el("p", { class: "tool-hint" });
    const out = codeBox();
    const which = el("div", { class: "tool-tabs" });
    const tabs = {};
    for (const [k, t] of [["border", T("Border", "Rahmen")], ["background", T("Background", "Hintergrund")], ["text", T("Text", "Text")]]) {
      tabs[k] = el("button", { type: "button", onclick: () => { target = k; draw(); } }, t);
      which.append(tabs[k]);
    }
    const grid = el("div", { class: "tool-palette" });
    C64.palette.forEach((c, i) => {
      grid.append(el("button", {
        // Black writing on the light colours, white on the dark ones.
        type: "button", class: "tool-swatch" + (L.contrast(c.rgb, "#000000") > 0.5 ? " light" : ""), style: "background:" + c.rgb, title: c.name,
        onclick: () => { state[target] = c.name; draw(); },
      }, el("span", null, i), el("b", null, c.name)));
    });
    function draw() {
      screen.style.background = rgb(state.border);
      inner.style.background = rgb(state.background);
      inner.style.color = rgb(state.text);
      for (const k in tabs) tabs[k].classList.toggle("on", k === target);
      for (const b of grid.children) b.classList.toggle("on", b.title === state[target]);
      const c = L.contrast(rgb(state.text), rgb(state.background));
      hint.textContent = c < 0.12 ? T("Text and background are hard to tell apart on a television.", "Text und Hintergrund sind auf einem Fernseher schwer zu unterscheiden.") : "\u00a0";
      out.set(L.colorCode(state.border, state.background, state.text));
    }
    box.append(el("div", { class: "tool-row" }, screen, el("div", { class: "tool-col" }, which, grid, hint)), out.box);
    draw();
  }

  // --- sprite and character editors

  // What the editors start with: the shapes of the samples on their pages.
  const START = {
    sprite: [
      "...........##...........", "..........####..........", ".........######.........", "........########........",
      ".......##########.......", "......############......", ".....##############.....", "....################....",
      "...##################...", "..####################..", ".######################.", "########################",
      "########################", "#####..##########..#####", "####....########....####", "###......######......###",
      "##........####........##", "#..........##..........#", "........................", "........................",
      "........................"],
    character: ["...##...", "..####..", ".######.", "..####..", ".######.", "########", "...##...", "...##..."],
  };

  function editor(box, kind) {
    let multi = false;
    let grid = L.empty(kind, multi);
    START[kind].forEach((row, r) => {
      for (let c = 0; c < row.length; c++) grid[r][c] = row[c] === "#" ? 1 : 0;
    });
    let pen = 1;
    let drawing = null;
    const colorsOf = { bg: "Blue", c1: "LightRed", c2: "Yellow", c3: "White" };
    const canvas = el("div", { class: "tool-grid tool-grid-" + kind });
    const out = codeBox();
    const bytes = el("pre", { class: "code tool-bytes" });
    const bytesTitle = el("summary");
    const bytesBox = el("details", { class: "tool-bytes-box" }, bytesTitle, bytes);
    const pens = el("div", { class: "tool-pens" });
    const paste = el("textarea", { class: "tool-paste", rows: 3, placeholder: T("Paste the rows of a shape here (Rust code or the rows in quotes) and press Load.", "Fügen Sie hier die Zeilen einer Form ein (Rust-Code oder die Zeilen in Anführungszeichen) und drücken Sie Laden.") });
    const error = el("span", { class: "tool-hint" });
    const penNames = () => multi
      ? [[0, ".", T("background", "Hintergrund"), "bg"], [1, "+", kind === "sprite" ? "SPRITE_MULTICOLOR0" : "BACKGROUND1", "c1"], [2, "o", kind === "sprite" ? T("the sprite's colour", "Farbe des Sprites") : "BACKGROUND2", "c2"], [3, "#", kind === "sprite" ? "SPRITE_MULTICOLOR1" : T("colour RAM", "Farb-RAM"), "c3"]]
      : [[0, ".", T("background", "Hintergrund"), "bg"], [1, "#", T("dot", "Punkt"), "c2"]];
    function dotColor(d) {
      const k = penNames().find((p) => p[0] === d)[3];
      return rgb(colorsOf[k]);
    }
    function build() {
      const s = L.shapeSize(kind, multi);
      canvas.style.setProperty("--cols", s.width);
      canvas.classList.toggle("wide", multi);
      canvas.textContent = "";
      for (let r = 0; r < s.rows; r++) {
        for (let c = 0; c < s.width; c++) {
          const cell = el("div", { class: "tool-dot", "data-r": r, "data-c": c });
          canvas.append(cell);
        }
      }
      pens.textContent = "";
      for (const [d, ch, name, k] of penNames()) {
        const pick = select(C64.palette.map((c) => [c.name, c.name]), colorsOf[k], (v) => { colorsOf[k] = v; paint(); });
        pens.append(el("div", { class: "tool-pen" + (pen === d ? " on" : ""), "data-pen": d },
          el("button", { type: "button", onclick: () => { pen = d; build(); } }, el("i", { style: "background:" + rgb(colorsOf[k]) }), el("code", null, ch), " ", name), pick));
      }
      paint();
    }
    function paint() {
      for (const cell of canvas.children) {
        cell.style.background = dotColor(grid[cell.dataset.r][cell.dataset.c]);
      }
      for (const p of pens.querySelectorAll("i")) {
        const d = Number(p.closest(".tool-pen").dataset.pen);
        p.style.background = dotColor(d);
      }
      out.set(L.toRust(grid, kind, multi, kind === "sprite" ? "SHIP" : "TREE"));
      const b = L.toBytes(grid, multi);
      const perRow = kind === "sprite" ? 3 : 1;
      const lines = [];
      for (let i = 0; i < b.length; i += perRow * (kind === "sprite" ? 1 : 8)) {
        lines.push(b.slice(i, i + perRow * (kind === "sprite" ? 1 : 8)).map((x) => L.c64hex(x, 2)).join(" "));
      }
      bytesTitle.textContent = kind === "sprite" ? T("The 63 bytes, 3 for each row", "Die 63 Bytes, 3 für jede Zeile") : T("The 8 bytes, one for each row", "Die 8 Bytes, eines für jede Zeile");
      bytes.textContent = lines.join("\n");
    }
    function at(e) {
      const cell = e.target.closest(".tool-dot");
      return cell ? [Number(cell.dataset.r), Number(cell.dataset.c)] : null;
    }
    canvas.addEventListener("pointerdown", (e) => {
      const p = at(e);
      if (!p) return;
      e.preventDefault();
      drawing = grid[p[0]][p[1]] === pen ? 0 : pen;
      grid[p[0]][p[1]] = drawing;
      paint();
    });
    canvas.addEventListener("pointerover", (e) => {
      if (drawing === null) return;
      const p = at(e);
      if (p && grid[p[0]][p[1]] !== drawing) { grid[p[0]][p[1]] = drawing; paint(); }
    });
    doc.addEventListener("pointerup", () => (drawing = null));
    const mode = select([["hires", T("hires: one colour", "Hires: eine Farbe")], ["multi", T("multicolour: wide dots, three colours", "Multicolor: breite Punkte, drei Farben")]], "hires", (v) => {
      multi = v === "multi";
      grid = L.convert(grid, multi);
      pen = multi ? 2 : 1;
      build();
    });
    const actions = el("div", { class: "tool-actions" },
      mode,
      el("button", { type: "button", onclick: () => { grid = L.empty(kind, multi); paint(); } }, T("Clear", "Löschen")),
      el("button", { type: "button", onclick: () => { grid = grid.map((r) => r.slice().reverse()); paint(); } }, T("Mirror", "Spiegeln")),
      el("button", { type: "button", onclick: () => { grid = grid.map((r) => r.map((d) => (multi ? d : d ^ 1))); paint(); } }, T("Invert", "Umkehren")),
    );
    const load = el("button", { type: "button", onclick: () => {
      const r = L.fromRust(paste.value, kind);
      if (r.error) { error.textContent = T("That isn't a shape: ", "Das ist keine Form: ") + r.error; return; }
      error.textContent = "";
      multi = r.multi; grid = r.grid; mode.value = multi ? "multi" : "hires"; pen = multi ? 2 : 1;
      build();
    } }, T("Load", "Laden"));
    box.append(actions, el("div", { class: "tool-row" }, canvas, el("div", { class: "tool-col" }, pens, bytesBox)), out.box,
      el("div", { class: "tool-load" }, paste, el("div", null, load, " ", error)));
    build();
  }

  // --- the register explorer

  function registers(box) {
    const regs = C64.registers;
    // The first one shown: $D011, the register every newcomer meets first (screen on, rows, bitmap, scroll).
    const first = Math.max(0, regs.findIndex((r) => r.address === 0xD011));
    let reg = regs[first];
    let value = 0;
    const bits = el("div", { class: "tool-bits" });
    const about = el("p", { class: "tool-hint" });
    const shown = el("div", { class: "tool-value" });
    const out = codeBox();
    const pick = select(regs.map((r, i) => [String(i), r.label + "  " + L.c64hex(r.address, 4) + "  (" + r.type + ")"]), String(first), (v) => {
      reg = regs[Number(v)]; value = 0; build();
    });
    function build() {
      bits.textContent = "";
      for (let b = reg.width - 1; b >= 0; b--) {
        const flag = reg.flags.find((f) => f.mask === 1 << b) || reg.flags.find((f) => f.mask & (1 << b));
        // A long name may break after its underscores, not inside a word.
        const name = flag ? flag.name.replace(/_/g, "_\u200b") : "–";
        bits.append(el("button", { type: "button", class: "tool-bit", "data-bit": b, title: flag ? flag.doc : "", onclick: () => { value ^= 1 << b; draw(); } },
          el("span", { class: "tool-bit-n" }, b), el("span", { class: "tool-bit-v" }, "0"), el("span", { class: "tool-bit-name" }, name)));
      }
      about.textContent = reg.doc || "";
      draw();
    }
    function draw() {
      for (const b of bits.children) {
        const on = (value >> Number(b.dataset.bit)) & 1;
        b.classList.toggle("on", !!on);
        b.querySelector(".tool-bit-v").textContent = on;
      }
      shown.textContent = L.c64hex(value, reg.width / 4) + "   " + value + "   " + L.bin(value, reg.width);
      const e = L.flagsExpr(reg, value);
      out.set(reg.write.replace("{}", e));
    }
    box.append(el("div", { class: "tool-actions" }, pick), about, bits, shown, out.box);
    build();
  }

  // --- the raster time calculator

  function raster(box) {
    const s = { machine: "pal", from: 51, to: 250, yscroll: 3, screen: true, sprites: 0b111, spritesFrom: 100, spritesTo: 120 };
    const line = el("div", { class: "tool-line" });
    const result = el("div", { class: "tool-result" });
    const spriteBoxes = el("span", { class: "tool-sprites" });
    for (let i = 0; i < 8; i++) {
      const c = el("input", { type: "checkbox", "data-s": i, checked: (s.sprites >> i) & 1 ? "" : null, onchange: () => { s.sprites ^= 1 << i; draw(); } });
      spriteBoxes.append(el("label", null, c, i));
    }
    const lineInput = number(107, 0, 311, (v) => { lineNo = v; draw(); });
    let lineNo = 107; // a bad line (107 & 7 = YSCROLL) with three sprites: everything at once
    const screenBox = el("input", { type: "checkbox", checked: true, onchange: () => { s.screen = screenBox.checked; draw(); } });
    box.append(
      el("div", { class: "tool-actions" },
        label(T("Machine", "Rechner"), select(machineOptions, s.machine, (v) => { s.machine = v; draw(); })),
        label(T("Lines from", "Zeilen von"), number(s.from, 0, 311, (v) => { s.from = v; draw(); })),
        label(T("to", "bis"), number(s.to, 0, 311, (v) => { s.to = v; draw(); })),
        label("YSCROLL", number(s.yscroll, 0, 7, (v) => { s.yscroll = v; draw(); })),
        label(T("Screen on", "Bildschirm an"), screenBox)),
      el("div", { class: "tool-actions" },
        label(T("Sprites", "Sprites"), spriteBoxes),
        label(T("in lines", "in den Zeilen"), number(s.spritesFrom, 0, 311, (v) => { s.spritesFrom = v; draw(); })),
        label(T("to", "bis"), number(s.spritesTo, 0, 311, (v) => { s.spritesTo = v; draw(); }))),
      result,
      el("div", { class: "tool-actions" }, label(T("One line up close: line", "Eine Zeile genau: Zeile"), lineInput)),
      line);
    function draw() {
      const m = L.MACHINES[s.machine];
      const r = L.range(s.machine, Math.min(s.from, m.lines - 1), Math.min(s.to, m.lines - 1), s);
      const us = (r.cycles / m.hz) * 1e6;
      const frame = L.range(s.machine, 0, m.lines - 1, s);
      result.textContent = "";
      result.append(
        el("p", null, el("strong", null, r.cycles.toLocaleString("en")), T(" cycles for the processor in ", " Takte für den Prozessor in "), r.lines, T(" lines (", " Zeilen ("),
          Math.round(us).toLocaleString("en"), " µs), ", r.bad, T(" of them bad lines. Without the VIC there would be ", " davon Bad Lines. Ohne den VIC wären es "), r.all.toLocaleString("en"), "."),
        el("p", null, T("The whole picture: ", "Das ganze Bild: "), frame.cycles.toLocaleString("en"), T(" of ", " von "), frame.all.toLocaleString("en"),
          T(" cycles, ", " Takten, "), m.lines, T(" lines of ", " Zeilen zu "), m.cycles, T(" cycles.", " Takten.")));
      const l = Math.min(lineNo, m.lines - 1);
      const bad = s.screen && L.isBadLine(l, s.yscroll);
      const spr = l >= s.spritesFrom && l <= s.spritesTo ? s.sprites : 0;
      const stolen = L.stolen(s.machine, bad, spr);
      line.textContent = "";
      const cells = el("div", { class: "tool-cycles", style: "--n:" + m.cycles });
      for (let c = 1; c <= m.cycles; c++) {
        const kind = !stolen.has(c) ? "cpu" : bad && c >= 12 && c <= 54 ? "bad" : "sprite";
        cells.append(el("span", { class: "tool-cycle " + kind, title: T("cycle ", "Takt ") + c }, c % 10 === 0 ? c : ""));
      }
      line.append(cells, el("p", { class: "tool-hint" },
        T("Line ", "Zeile ") + l + ": " + (m.cycles - stolen.size) + T(" of ", " von ") + m.cycles + T(" cycles for the processor", " Takten für den Prozessor") +
        (bad ? T(" · a bad line", " · eine Bad Line") : "") + (spr ? T(" · sprites ", " · Sprites ") + [0, 1, 2, 3, 4, 5, 6, 7].filter((i) => spr & (1 << i)).join(", ") : "")));
    }
    draw();
  }

  // --- the SID's envelope

  function envelope(box) {
    const s = { a: 2, d: 9, s: 10, r: 9, gate: 400 };
    const svgNS = "http://www.w3.org/2000/svg";
    const svg = doc.createElementNS(svgNS, "svg");
    svg.setAttribute("class", "tool-env");
    svg.setAttribute("viewBox", "0 0 800 260");
    const info = el("p", { class: "tool-hint" });
    const out = codeBox();
    const sliders = el("div", { class: "tool-sliders" });
    const names = { a: T("Attack", "Attack"), d: T("Decay", "Decay"), s: T("Sustain", "Sustain"), r: T("Release", "Release") };
    for (const k of ["a", "d", "s", "r"]) {
      const v = el("output", null, s[k]);
      const i = el("input", { type: "range", min: 0, max: 15, value: s[k], oninput: () => { s[k] = Number(i.value); v.textContent = i.value; draw(); } });
      sliders.append(el("label", { class: "tool-field" }, el("span", null, names[k]), i, v));
    }
    const g = el("output", null, s.gate + " ms");
    const gi = el("input", { type: "range", min: 10, max: 4000, step: 10, value: s.gate, oninput: () => { s.gate = Number(gi.value); g.textContent = gi.value + " ms"; draw(); } });
    sliders.append(el("label", { class: "tool-field" }, el("span", null, T("Held for", "Gehalten")), gi, g));
    function draw() {
      const hz = L.MACHINES.pal.hz;
      const gate = Math.round((s.gate / 1000) * hz);
      const pts = L.envelope(s.a, s.d, s.s, s.r, gate);
      const end = pts[pts.length - 1][0];
      const W = 760, H = 200, x0 = 30, y0 = 220;
      const x = (c) => x0 + (c / end) * W;
      const y = (l) => y0 - (l / 255) * H;
      svg.textContent = "";
      const path = doc.createElementNS(svgNS, "path");
      path.setAttribute("d", "M" + pts.map((p) => x(p[0]).toFixed(1) + " " + y(p[1]).toFixed(1)).join(" L"));
      path.setAttribute("class", "tool-env-curve");
      const gateLine = doc.createElementNS(svgNS, "line");
      for (const [k, v] of [["x1", x(gate)], ["x2", x(gate)], ["y1", 10], ["y2", y0], ["class", "tool-env-gate"]]) gateLine.setAttribute(k, v);
      const base = doc.createElementNS(svgNS, "line");
      for (const [k, v] of [["x1", x0], ["x2", x0 + W], ["y1", y0], ["y2", y0], ["class", "tool-env-axis"]]) base.setAttribute(k, v);
      const label = doc.createElementNS(svgNS, "text");
      label.setAttribute("x", x(gate) + 6); label.setAttribute("y", 24); label.setAttribute("class", "tool-env-text");
      label.textContent = T("gate off", "Gate aus");
      svg.append(base, gateLine, path, label);
      const ms = (c) => Math.round((c / hz) * 1000).toLocaleString("en");
      info.textContent = T("Attack ", "Attack ") + L.ATTACK_MS[s.a] + " ms · " + T("decay ", "Decay ") + L.DECAY_MS[s.d] + T(" ms (to 0) · sustain level ", " ms (bis 0) · Sustain-Pegel ") + s.s * 17 + T(" of 255 · release ", " von 255 · Release ") + L.DECAY_MS[s.r] + T(" ms (from 255) · the whole sound: ", " ms (von 255) · der ganze Klang: ") + ms(end) + " ms";
      out.set("sid::set_envelope(Voice::V1, " + s.a + ", " + s.d + ", " + s.s + ", " + s.r + ");\n// " + T("or, for c64::sound:", "oder, für c64::sound:") + "\nconst MINE: Instrument = Instrument::new(Wave::Triangle).envelope(" + s.a + ", " + s.d + ", " + s.s + ", " + s.r + ");");
    }
    box.append(sliders, svg, info, out.box);
    draw();
  }

  const TOOLS = {
    colors,
    "sprite-editor": (b) => editor(b, "sprite"),
    "character-editor": (b) => editor(b, "character"),
    registers,
    "raster-time": raster,
    "sid-envelope": envelope,
  };

  for (const box of doc.querySelectorAll(".tool[data-tool]")) {
    const f = TOOLS[box.dataset.tool];
    if (f) f(box);
    else throw new Error("unknown tool " + box.dataset.tool);
  }
})(this);
