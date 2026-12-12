// How much memory there is, and how to get some of it.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

#[derive(Clone, Copy)]
struct Enemy {
    x: u16,
    y: u8,
}

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    println!("Free: {} bytes", mem::free_low());

    // A big array: not a local variable, but claimed memory.
    let map = mem::claim(1000).into_slice(b'.');
    map[0] = b'A';
    println!("Claimed {} bytes for a map", map.len());
    println!("Free: {} bytes", mem::free_low());
    println!();

    // An arena: for everything that belongs to one level.
    let mut arena = mem::Arena::new(mem::claim(500));
    for level in 1..=3 {
        let enemies = arena.alloc_slice(level * 10, Enemy { x: 24, y: 50 });
        for (i, e) in enemies.iter_mut().enumerate() {
            e.x += i as u16 * 8;
        }
        let last = enemies[enemies.len() - 1];
        println!("Level {level}: {} enemies, last at {},{}", enemies.len(), last.x, last.y);
        println!("  the arena has {} bytes left", arena.remaining());
        arena.reset(); // the level is over, all memory is free again
    }
}
