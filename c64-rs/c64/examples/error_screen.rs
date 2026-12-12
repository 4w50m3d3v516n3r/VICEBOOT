// What you see when a program has a mistake: here an array index that is too
// high. The C64 shows the message and the line instead of crashing.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    let scores = [100, 250, 75];
    let mut sum = 0u16;
    // The mistake: there are scores 0, 1 and 2, but no score 3.
    for i in 0..=3 {
        sum += scores[i];
        println!("after score {i}: {sum}");
    }
}
