# A demo: parts, joins, music

[`c64::demo`] ([`Part`](demo::Part), [`Until`](demo::Until), [`Step`](demo::Step), [`run`](demo::run), [`Blank`](demo::Blank), [`darker`](demo::darker)), [`irq::frames`], [`sound::music_time`] · code:
[`c64-rs/c64/src/demo.rs`](../../../../c64-rs/c64/src/demo.rs), the counters in [`c64-rs/c64-irq/asm/entry.s`](../../../../c64-rs/c64-irq/asm/entry.s) and [`c64-rs/c64-sound/asm/player.s`](../../../../c64-rs/c64-sound/asm/player.s) ·
test: `c64rs-loader_demo` (PAL and both NTSC machines) · example [`little_demo`](../../../../c64-rs/c64/examples/little_demo.rs) · decision: [ADR 0074](../../../adr/0074-demo-framework.md)

![The example `little_demo`: colour bars while the sunset loads, the sunset, which fades to black, and the end](../../../../c64-rs/c64/examples/little_demo.png)

## What you see

A demo of the C64 scene is a show: a logo, a picture, a scroller, a cube, the credits, with one piece of music
from the first second to the last. The effects get the applause, but what makes a demo feel *finished* is the
joins between them. The picture changes exactly when the drums come in. The next part is already there when the
old one fades, although the disk drive needed fifteen seconds to load it. And the music never stumbles.

`little_demo` shows it in three parts: colour bars that scroll through the border while the sunset loads, the
sunset itself, which fades to black step by step, and the end. The music plays throughout; the parts change on
its moments 900 and 1500.

## Parts and their five steps

Most demo groups write their own framework sooner or later. The best known public one is Spindle by lft (Linus
Åkesson), and its manual (the *Spindle Operator's Handbook*, chapter "Effect linking framework") describes a
lifecycle in which every part has up to six routines: `prepare`, `setup`, `interrupt`, `main`, `fadeout` and
`cleanup`. `c64::demo` follows it closely, because it is right:

| Step | Spindle | When | What it may do |
|---|---|---|---|
| `prepare` | prepare | while the part before still shows | load files, unpack, build tables; no VIC registers, and nothing of the memory that the part on the screen uses |
| `start` | setup (interrupts off) | the switch | VIC registers, colours, the raster table: everything the part before may have left differently |
| `run` | main | while the part shows, again and again | draw in the main program (a cube, a rotozoomer) |
| `fade` | fadeout | after the part's end, again and again until true | darker colours, a curtain, a picture that slides away |
| `stop` | cleanup | before the next part starts | give back an NMI, a timer |

Spindle's sixth routine, `interrupt`, is the part's raster table here: `start` sets it with `irq::set_rasters`,
and the interrupt code switches from the old part's table to the new one at the next entry. `start` runs with
interrupts blocked, so no entry of the old table comes after the new part has begun to set up its picture.

### Loading while the show goes on

The order is the trick. Right after a part has started, `run` calls the **next** part's `prepare`, and the
loader (`c64::loader`) works in the main program while the raster interrupts of the shown part go on. Spindle
does the same: it "prefers to load during parts that lack a main routine". A part that draws in `run` (it says so
with `runs() -> true`) would freeze meanwhile, so for such a part the next one is prepared only after its fade,
when nothing moves any more.

What may two neighbouring parts share? Spindle asks every part to declare its memory pages and inserts a blank
part when two collide. Here that is your job: if the next part's `prepare` needs memory that the shown part
uses, put a `demo::Blank` between them. It switches the screen off, so all the time belongs to the loader, and it
runs a raster table of its own, so its `Until::Frames` counts.

## When a part ends

`Until` is the second column of Spindle's script:

- `Until::Space`: while you work on a part, look at it as long as you like. A key that was already down when the
  part started counts only after it has been let go, so one long press doesn't skip three parts. (Joystick 1's
  fire button is the same wire as space, on every C64.)
- `Until::Frames(n)`: so many frames from the part's start.
- `Until::Music(moment)`: when the music has reached this moment. This is what a finished demo uses.
- `Until::Done`: when the part's `run` says so; for a part without `run`, never: the last part.

A part's `run` returning `true` ends it under any condition: an animation that has played to its end.

### Two clocks that never miss a beat

A loop that waits for a raster line misses frames while the main program loads or draws. So both clocks are
counted by interrupts:

- `irq::frames()` counts the rounds of the raster table: the entry code adds one after the handler of the table's
  last entry. After, not before: the first version counted before the handler, and those 9 cycles made the last
  entry of every table late. `fx_sides` failed and five example pictures moved. Now each ordinary entry pays
  about 14 cycles after its handler, a direct one 9 at the end of the frame (counted in `entry.s`). It stands
  still while no table runs; that is why `Blank` has one.
- `sound::music_time()` counts the moments of the `SidTune` that plays: each time its play routine is called. A
  tune made for PAL is called 50 times a second on every C64 (the player's timer runs at the tune's speed), so
  the moment where the drums come in is the same number on PAL and NTSC, although NTSC has 60 frames a second.

Both are read without blocking interrupts (high byte, low byte, high byte again), because the main program asks
again and again, and every blocked moment would delay a raster entry.

Why not wait until the music *writes* something? Spindle's simplest condition waits until an address inside the
player holds a value, and its manual warns that this is "somewhat brittle: If there are read errors, loading
might take longer than usual, and the playroutine will keep going and may eventually update the address a second
time. Then, by the time the condition is actually checked, it will be too late, and the trackmo will hang
forever." A counter that only grows can't be passed: `Until::Music` waits for *at least* its moment. A part that
comes late gets less time, and the next one begins on its beat again. (Spindle's robust answer is an interlock
that pauses the music until the part is ready; we keep the music going and shorten the part.)

## Transitions

- `demo::darker(color)`: the colour one step darker, at most 4 steps to black from any colour, by the brightness
  the VIC gives its colours, with a hue near the colour's own where there is one: white goes over the greys, yellow
  over orange and brown, cyan over the blues. The brightness is Pepto's table (levels of 32: black 0, blue and brown
  8, red and dark grey 10, purple and orange 12, grey and light blue 15, green and light red 16, light grey and
  cyan 20, yellow and light green 24, white 32), measured on all VIC revisions after the first; the test checks
  every colour against it. The very first VIC had only four levels, and there red and brown are equally bright:
  that one step doesn't get darker.
- A Koala picture fades with it in four steps: each byte of its screen colours holds two colours, so a table of
  256 bytes, made at compile time, darkens both at once; the colour RAM and the background follow.
- `demo::Blank`: a black pause.

## Memory: what a demo runs out of first

`little_demo` has 43 KB of program (the C64 runtime with its error screen, the loader, the music player, the
parts). A Koala picture is 10,003 bytes, and its dots must end up at `$E000` anyway. So the picture is on the disk
as two files: the 8,000 bytes of dots, loaded straight to `$E000` (the RAM under the KERNAL: writes go there, and
the VIC always sees RAM), and 2,001 bytes of colours. The tune was made for `$BC00`, above the program and the
colours (`tools/make_sid.py --address BC00`). The first version kept the whole file in claimed memory and put the
tune at `$A000`: the program itself reached `$AFF8`, and `SidTune::play` stopped with its message.

## Measured

On PAL, NTSC and old NTSC (`c64rs-loader_demo`):

| What | PAL | NTSC | old NTSC |
|---|---|---|---|
| Steps of three parts in Spindle's order (also: next part prepared after the fade of one that runs, `fade` until true, `run` during the fade) | as expected | as expected | as expected |
| `Until::Frames(10)`, from `start` to the first `fade` | 10 | 10 | 10 |
| 50 frames counted by watching the raster line, by `irq::frames` | 50 | 50 | 50 |
| Cycles of a frame (from that; measured with a timer, exactly 19,656, 17,095 and 16,768) | 19,656 | 17,096 | 16,770 |
| The main program busy for 7 frames without looking: `irq::frames` | 7 | 7 | 7 |
| 100 moments of a PAL tune, in cycles (expected 1/50 s each: 1,965,600 / 2,040,400) | 1,965,328 | 2,040,080 | 2,040,080 |
| `Until::Music`: late by | 0 | 0 | 0 |
| `Until::Space`: held from before, let go after 10 frames, pressed after 20: ends after | 20 | 20 | 20 |
| A file of 507 bytes loaded in the second part's `prepare` while the first shows: frames | 80 | 97 | 99 |
| `Blank` with `Until::Frames(5)`: screen off, border in its colour | 5 frames | 5 frames | 5 frames |

Space is pressed in the test by CIA 1 itself: its port B line 4 switched to an output at 0, which the keyboard
read can't tell from a key.

## Using it

```text
struct Logo;
impl demo::Part for Logo {
    fn start(&mut self) {
        vic::BORDER.write(Color::Black);
        irq::set_rasters(&LOGO_RASTERS);
    }
}

let mut loader = Loader::install().unwrap();
MUSIC.play();
demo::run(
    &mut [
        demo::Step::new(&mut Logo, Until::Music(400)),
        demo::Step::new(&mut picture, Until::Music(1200)), // loads while the logo shows
        demo::Step::new(&mut end, Until::Done),
    ],
    Some(&mut loader),
);
```

## Limits

- One program: the parts' code is all in memory from the start; only their data is loaded. A demo bigger than
  memory needs parts that load their code, which Spindle and Bitfire do (Bitfire: "any code in the memory can be
  overwritten, except the resident part of the loader during the loading-operation").
- No declared memory: two parts that need the same memory need a `Blank` between them, by your judgement.
- The music plays from CIA 1's timer, not from a raster line. During a long stretch with interrupts blocked (an
  FLI part's lines, a part's `start`) a play call waits until it ends; on PAL a PAL tune's timer has the period of
  a frame and comes at the same line each time, on NTSC it drifts through the frame. Nobody has listened to it.
- `music_time` counts for a `SidTune`, not for the SDK's own `Tune`s.
- Not tested on a real C64.

## References

- Linus Åkesson (lft), *Spindle Operator's Handbook*, rev. 2, Spindle 3.1, part II "Effect linking framework":
  http://linusakesson.net/software/spindle/v3manual.pdf (read; the lifecycle, the script conditions, music and its
  synchronisation; "Go ahead and use this in your demos!").
- Bitfire by bboxy, `readme.txt`: https://github.com/bboxy/bitfire (BSD-3-Clause): a frame counter "bumped each
  frame", music called once per frame, `setup_sync` / `sync` to cover loading with a timer.
- Pepto, "Calculating the color palette of the VIC II", v1, Feb 2017: https://www.pepto.de/projects/colorvic/
  (read; the luminance levels of both VIC revisions; no licence stated, only the numbers are used).
