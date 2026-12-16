// A cube of lines that tumbles in perspective, 25 pictures a second (30 on NTSC).
//
// fx::Lines draws into a canvas of 14 × 14 characters (112 × 112 dots): a character set whose codes run
// down the columns, so a line steps from dot to dot with a single instruction. There are two canvases,
// in two character sets: the program clears and draws one while the VIC shows the other, and switches
// below the screen. Both use the same codes, so the screen never changes, only $D018.
//
// fx::Matrix::turn makes the turn for two angles from tables (no multiplication), and fx::Projection
// turns the 8 corners with it and puts them on the canvas in perspective: a corner further away is pulled
// towards the middle. Only the faces that look at the eye show: fx::facing tells them from the corners
// on the canvas (a face that looks at the eye turns clockwise), their edges come from a table made at
// compile time, and `edges` draws them in one call. The cube looks solid, and has 3 to 5 fewer lines to
// draw. Colour RAM gives the rows a shine, from blue at the edges to white in the middle.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::MemoryPointers;

c64::main!(start);
// The BASIC ROM off: the second canvas at $A000 must be read back as RAM.
mem::prepare!(mem::Config::Io);

/// The screen and two character sets, in the VIC's bank 2 ($8000-$BFFF; not $9000-$9FFF, where the VIC
/// sees its own characters).
const SCREEN: u16 = 0x8400;
const SETS: [u16; 2] = [0x8800, 0xA000];
/// Columns 13 to 26, rows 5 to 18.
const SIZE: u8 = 14;

/// The cube: corners 26 dots from the middle in each direction; x in bit 0, y in bit 1, z in bit 2 of
/// their number, so the edges join corners that differ in one bit.
const CUBE: [[i8; 3]; 8] = [
    [-26, -26, -26], [26, -26, -26], [-26, 26, -26], [26, 26, -26],
    [-26, -26, 26], [26, -26, 26], [-26, 26, 26], [26, 26, 26],
];
const EDGES: [[u8; 2]; 12] = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
/// The eye 200 dots in front of the cube; the middle of a canvas of 112 × 112 dots. A corner is 45 from
/// the middle; on the canvas it falls at most 49 dots from it (47 by perspective, 2 for rounding).
static VIEW: fx::Projection = fx::Projection::new(200, [56, 56]);

/// The faces, -x, +x, -y, +y, -z, +z, each by three of its corners, clockwise as seen from outside: on
/// the canvas they turn clockwise when the face looks at the eye (fx::facing).
const FACES: [[u8; 3]; 6] = [[0, 2, 6], [1, 5, 7], [0, 4, 5], [2, 3, 7], [0, 1, 3], [4, 6, 7]];
/// The two faces at each edge of EDGES.
const SIDES: [[u8; 2]; 12] = [[2, 4], [3, 4], [2, 5], [3, 5], [0, 4], [1, 4], [0, 5], [1, 5], [0, 2], [1, 2], [0, 3], [1, 3]];

/// The edges to draw for each set of faces that look at the eye, bit i for face i as fx::facing gives
/// them: an edge shows if one of its faces does; the others are hidden behind the cube: it looks solid,
/// and there are fewer lines to draw. Made at compile time.
static SHOWN: [([[u8; 2]; 12], u8); 64] = {
    let mut t = [([[0u8; 2]; 12], 0u8); 64];
    let mut set = 0;
    while set < 64 {
        let mut e = 0;
        while e < 12 {
            if (set >> SIDES[e][0]) & 1 != 0 || (set >> SIDES[e][1]) & 1 != 0 {
                let n = t[set].1 as usize;
                t[set].0[n] = EDGES[e];
                t[set].1 += 1;
            }
            e += 1;
        }
        set += 1;
    }
    t
};

/// The edges that show, from the corners on the canvas.
fn shown(points: &[[u8; 2]]) -> &'static [[u8; 2]] {
    let (edges, n) = &SHOWN[fx::facing(points, &FACES) as usize];
    &edges[..*n as usize]
}

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    let mut canvases = SETS.map(|set| fx::Lines::new(set, SIZE, SIZE));
    mem::fill(SCREEN, 1000, 255);
    canvases[0].show(SCREEN, 5, 13);
    // The shine: one colour for each row of the canvas.
    const SHINE: [Color; 14] = [
        Color::Blue, Color::Blue, Color::LightBlue, Color::LightBlue, Color::Cyan, Color::Cyan, Color::White,
        Color::White, Color::Cyan, Color::Cyan, Color::LightBlue, Color::LightBlue, Color::Blue, Color::Blue,
    ];
    for (r, c) in SHINE.into_iter().enumerate() {
        mem::fill(0xD800 + 40 * (5 + r as u16) + 13, SIZE as u16, c as u8);
    }
    VideoLayout::text(SCREEN, SETS[0]).apply();
    // The cycle: 256 pictures, then the angles repeat. b begins a little turned.
    let (mut a, mut b) = (0u8, 32u8);
    let mut hidden = 1;
    loop {
        let turn = fx::Matrix::turn(a, b, 0);
        let mut points = [[0u8; 2]; 8];
        VIEW.project(&turn, &CUBE, &mut points);
        canvases[hidden].clear();
        canvases[hidden].edges(&points, shown(&points));
        // Below the screen: show the new picture (the VIC's addresses count from its bank, $8000).
        vic::wait_line(251);
        vic::MEMORY.write(MemoryPointers::new(SCREEN - 0x8000, SETS[hidden] - 0x8000));
        hidden ^= 1;
        a = a.wrapping_add(2);
        b = b.wrapping_add(3);
    }
}
