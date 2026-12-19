# ADR 0080: the SDK's documentation becomes one rendered site, in English and German, with pictures, animations, diagrams and pages to try things out

Status: accepted, 2026-12-19. Owner: "We need to rework all of the documentation. It needs to be very clear on how
things work. Those should be rendered. The documentation needs to be extraordinarily good, so that it is clear on how not
only to use the examples, but each and every function, or constant or whatever. Add Graphics, be creative and make it the
best out there." Asked about the details, the owner chose:
- **scope:** the SDK only (`c64-rs`, `cargo-c64`, the effect articles); VICEBOOT's own docs stay as they are;
- **format:** our own site generator;
- **languages:** English and German;
- **graphics:** screenshots from VICE, animated pictures, diagrams, and interactive pages.

## What there is today

- rustdoc for 16 crates: 1,076 API entries, each with a sample (`c64rs-doc-samples`), 896 code blocks that compile
  (`c64rs-doc-snippets`).
- A guide of 572 lines (`c64-rs/README.md`), and 15 effect articles (`docs/effects/`).
- Not one picture or diagram in any of them. Only rustdoc is rendered; the guide and the articles are Markdown files.
- Everything is in English only.

## Decision

### One site, made by `xtask`

`cargo xtask c64 --site` writes `out/c64/site/`, a static HTML site with an `en/` and a `de/` half. Every page links to
its twin in the other language. It contains:
- the guide, the tutorials and the explanations of the machine;
- the effect articles;
- the API reference of every crate;
- the examples with their pictures;
- the pages to try things out.

The site works offline from the installed folder (`file://`): no CDN, no fonts or scripts from the net, and the search
index is a script file, not a `fetch`. It uses no fonts made from the C64's character ROM, which is Commodore's.

The generator lives in `xtask/src/site/` and has these parts:
- **Markdown:** a renderer of our own for the subset these docs use. That subset is written down in the generator and
  checked: anything else is an error, not a guess.
- **Highlighting:** Rust and 6502 assembly.
- **API pages:** made from rustdoc's JSON (`c64rs-docjson` already makes it). That includes the intra-doc links, the
  signatures, the methods and the trait implementations. The format version is pinned, and checked against what
  rustdoc writes.
- **Navigation and search:** each page in its place in the navigation, a full-text search in both languages, and
  "see also" links.

No new outside tool. The tests use the Node.js and the Chrome that are installed on this PC.

### Where the text comes from

- **English API text:** the doc comments in the code, as now. rustdoc and the editors keep working, and there is one
  place to change.
- **German API text:** `docs/sdk/de/api/<crate>.md`, one section per API entry, keyed by its path. Each section carries a
  fingerprint of the English text it translates. A missing section, or one whose English has changed since, fails the
  test. So an English change needs its German in the same commit.
- **Guide, explanations and articles:** `docs/sdk/en/**.md` and `docs/sdk/de/**.md`, with the same file names. The effect
  articles move there from `docs/effects/`.
- **German style:** "Sie", as in `README.de.md`. Terms of the C64 scene stay as German users know them (Sprite,
  Rasterzeile, Bad Line), and each is explained at its first use.

### Graphics

1. **Screenshots** come from our x64sc, taken by the pipeline that already pictures the examples:
   - every example;
   - doc samples that draw something. Those are marked as pictures, built as whole programs, run, and pictured.
   The pictures are stored in `docs/sdk/pictures/` and compared on every run, like the examples' pictures. So a picture
   in the docs always shows what the code does today.
2. **Animations** are APNG (the `png` crate xtask already uses writes them), recorded from x64sc picture by picture.
   They show:
   - the effects: scrollers, raster bars, FLD, sprites;
   - what moves in an example.
   An addendum will say how the pictures are taken.
3. **Diagrams** are SVG.
   - Where the SDK has the data, xtask generates them from it, so that they can't drift from the code:
     - memory maps from `c64-mem`'s regions;
     - the bits of a register from its type;
     - a raster line's cycles from the machine's constants.
   - Diagrams that can't be generated are drawn by hand in `docs/sdk/diagrams/`.
4. **Pages to try things out** are plain JavaScript, without libraries:
   - the 16 colours;
   - a sprite editor and a character editor, both of which give the Rust code;
   - a register explorer: click the bits, see the value and the SDK call;
   - a raster time calculator with bad lines and sprites;
   - the SID's envelope.
   Their logic is in modules that Node.js tests. Each page is loaded in headless Chrome and must show no errors.

### Each API entry answers the same questions

What it does, and when to use it. How it works, in words for someone new to the C64, with a diagram or picture where one
helps. What it costs where that matters (cycles, bytes, memory it takes). When it panics. A sample. "See also". The test
`c64rs-doc-samples` keeps asking for the sample; the site's test checks that every entry has a page in both languages.

### Tests

- `c64rs-site` checks:
  - the site builds;
  - every link and anchor resolves;
  - every API entry has an English page and a German one that is up to date;
  - every picture exists;
  - nothing is loaded from outside.
- `c64rs-site-js`: the logic of the interactive pages, with Node.js.
- `c64rs-site-browser`: every page in headless Chrome, without errors in its console.
- The doc pictures and animations are compared like the examples' pictures.

### Shipping

The SDK installer's `doc/` becomes the site. `c64-rs/README.md` keeps the first program and points to the site.

## Alternatives

- **mdBook for the guide, rustdoc for the API:** an outside tool that needs the owner's approval to download and run.
  rustdoc can't make a German API, and the two would look like two sites.
- **rustdoc only:** the guide as crate-level pages. No German, little freedom in layout, no interactive pages.
- **German in the doc comments, next to the English:** doubles every comment in the editor, and rustdoc would show both.
- **GIF instead of APNG:** needs a new crate; APNG has full colour and shows in every current browser.

## Consequences

- A lot of writing: 1,076 API entries reviewed in English and translated, the guide rewritten, 15 articles translated.
  It is done in phases (PROGRESS.md, "SDK documentation"), and each phase ends with its tests passing.
- Changing an English doc comment now also means changing its German section; the test says which.
- The SDK installer grows by the site's pictures and animations; `release-sdk-*` shows the size.

## Addendum 1 (2026-12-19): how D2 and D3 were built, and where they differ from the plan

**Pictures of doc samples** are stored in `c64-rs/doc-pictures/<key>.png`, not in `docs/sdk/pictures/`: they belong to
the SDK's sources, and the installer's copy of the SDK carries them. A sample is marked with the code block word
`picture` (```` ```ignore,picture ````; rustdoc accepts it without a warning, tried with the pinned nightly). The key is a
fingerprint of the block's lines (`site::picture_key`), so a changed sample fails `c64rs-doc-pictures` until its
picture is taken again (`cargo xtask c64 --doc-pictures`), and a picture no block uses any more fails it too.

**Diagrams**: the bits of a register come from the type, as planned (its `bitflags!` block). The memory map, the
picture's lines and the raster line's cycles are drawn from numbers written in `diagrams.rs`, not read from
`c64-mem`'s regions or the machine's constants: the regions don't say what is ROM, what the start-up switches show,
or where the stack grows, and the drawing needs all of that. Each number there is one `docs/c64-notes.md` or the
SDK's docs state with its evidence; a change of those has to change the drawing by hand.

**Animations**: our headless VICE (`vice-port/arch/headless/video.c`) records with `VICEBOOT_FRAMES=<file>`: from cycle
`VICEBOOT_FRAMES_FROM` on, every `VICEBOOT_FRAMES_EVERY`-th picture, `VICEBOOT_FRAMES_COUNT` of them, each with the
cycle at which it was drawn. xtask records every example from the moment its picture is taken: 100 pictures, every
second one (25 a second, 4 seconds). The cycles must be 2 × 19,656 apart, or the recording fails: VICE left out a
picture. Without warp, at `-speed 1000`, it never has so far. An example whose pictures are all the same stays a
still picture. The APNG keeps of each picture only the rectangle that changed (`site::apng`); equal pictures in a
row become one that lasts longer. Recordings are cached under the hash of the program
(`~/.cache/viceboot/c64rs-anim/`): only a changed example is recorded again. They are not stored in the repository
(33 examples move, 8 MB). The site's build makes them, so `c64rs-site` builds the examples and, on an empty cache,
runs for about 3 minutes.

Headless Chrome doesn't advance an APNG by its virtual time (`--virtual-time-budget`): two screenshots that way were
the same. Through the DevTools protocol in real time (screenshots 1.5 s apart) `swarm`'s page showed the balls
moved, and the pictures built from changed rectangles without stray dots. That check becomes part of
`c64rs-site-browser` (D6); until then `apng`'s test reads a file back with the png crate's decoder, and all 33 files
were checked by hand for their chunks' CRCs, their number of pictures and that every picture lies inside.

## Addendum 2 (2026-12-19): the pages to try things out (D6), and the API review (D4b)

**The tools are Markdown pages with a placeholder.** `docs/sdk/en/tools/<name>.md` is an ordinary page; a picture
`![caption](tool:<name>)` alone in its paragraph becomes `<div class="tool" data-tool="<name>">` with the caption as
its label and as the text without JavaScript. `xtask/src/site/tools.rs` knows the six names (`colors`,
`sprite-editor`, `character-editor`, `registers`, `raster-time`, `sid-envelope`); an unknown one is a problem of the
build. Only pages with a tool load the two scripts.

**What the tools know comes from the SDK, not from a second copy.**
- `assets/c64data.js` is written by the build: the palette, and every register that `c64-sys` declares
  (`pub const NAME: RW<Type> = unsafe { X::at(0xADDR) }` and the CIAs' `const fn` registers), with its bits from the
  `bitflags!` types and its first doc sentence. Four registers whose writing goes through a function are listed by
  hand (`BY_HAND`: filter, volume, CIA interrupts, the processor port). A test fails if `DISPLAY_ON` or a CIA
  register goes missing.
- The rules in `assets/tools.js` are plain functions, exported under Node and tested there
  (`assets/tools.test.js`, case `c64rs-site-js`): shapes to bytes and back, Rust code to rows and back, the raster
  model (Bauer's: bad line cycles 12 to 54, the sprites' p-accesses), the envelope. The SID's envelope uses reSID's
  rate periods and its exponential steps (VICE's `src/resid/envelope.cc`, the numbers only); the test holds it to
  32,352 cycles for attack 1, decay 1, sustain 0, which is the sum of reSID's own table, not its comment's "756*32".
- The sprite and character editors start with the shapes of their pages' samples; those samples run as doc
  pictures, so the page shows what the shape looks like on a C64.

**`c64rs-site-browser` uses Chrome through the DevTools protocol, from Node** (`tools/site-check.js`): every page
with a tool, the front pages, the effect articles and some API pages, in light and dark colours. A page fails on an
exception, a console error, a file that didn't load, a tool that didn't build, or an animation that doesn't move:
pictures of it after 0.37, 0.9 and 1.81 s must not all equal the first (uneven times: the bouncing logo of `fld`
looked the same 1.5 s later once, a whole number of bounces; a still PNG put in an animation's place failed, as
it should). On this PC WSL has neither
Node nor Chrome; the case takes Linux's if there are any, else Windows' through WSL, with `wslpath -w` paths
(Chrome opens `file://wsl.localhost/...`). Without either the case fails and says so.

**The review of the API entries (D4b)** went crate by crate, doc comments only, with these rules: what it is, when to
use it, how it works where that matters, what it costs only where measured or counted (with the source), every
panic checked against the code (a `const` that doesn't compile says so), a sample, and the way on. It found mistakes
in the docs (a division by 128 that is 127; "about 100,000 cycles" where the test measures 56,596; "a stable interrupt"
that is a direct one) and in the code; two were fixed at once (`SineScroller::free` and `SidTune::play_song(256)`
overflowed), the others are listed in `PROGRESS.md`.

## Addendum 3 (2026-12-19): how the German half is written (D5)

- **Code stays English, byte for byte**, in German pages too: comments in code blocks, `text` blocks, hidden lines.
  The blocks are compiled and photographed by their exact bytes (`picture_key`); a translated comment would make a
  second picture of the same program, and code that nobody compiles. Rust's own words are English anyway.
- **A translated heading keeps its English anchor**: `## Eigene Zeichen {#characters-of-your-own}`
  (`markdown.rs`). Links into a page are the same in both languages, and a German page can be written without
  knowing which links point into it.
- **Numbers in German form** (19.656 Takte, 2,5 ms); hex as in English.
- **What is missing**: `SITE_GERMAN_TODO=<folder> cargo xtask c64 --site` writes, per crate, every API entry without
  an up-to-date German section, in the form of `docs/sdk/de/api/<crate>.md` with the English still in it. A crate's
  entries may be spread over several files (`c64_sys.md`, `c64_sys-vic.md`).
- **Examples**: what an example shows is its program's first comment; its German is `docs/sdk/de/examples.md`, a
  section `<!-- example: <name> en:<fingerprint> -->` each (the fingerprint of the comment as one line, so that
  paragraphs and code in it don't count). The program's code and its comments stay English.
- **Keys**: a macro's key ends in `!` (`c64_mem::prepare!`), as a macro and a function may share a name.
- **Links** in a German page are resolved from its English file: both have the same name, and so the same links.
- From D5 on `c64rs-site` fails while an API entry lacks its German (or its English changed since) or a German page
  shows English, as this ADR's "Sources" planned. The first translation was made by thirteen translators in
  parallel from one brief, then read and checked by the site's own tests.
