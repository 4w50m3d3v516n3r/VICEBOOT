//! c64-mem: the optional heap, used directly and through the `alloc` crate.
//! (No `BTreeMap`: it alone adds about 12 KB of code.)
#![no_std]
#![no_main]

extern crate alloc;

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};

use c64_mem::{Heap, claim};

#[global_allocator]
static HEAP: Heap = Heap::new();

const SIZE: u16 = 4096;

fn empty_until_init() {
    let l = Layout::from_size_align(1, 1).unwrap();
    // SAFETY: a valid layout; null is checked.
    assert!(unsafe { HEAP.alloc(l) }.is_null());
    assert!(HEAP.free() == 0 && HEAP.allocated() == 0 && HEAP.largest() == 0);
    HEAP.init(claim(SIZE + 3).unwrap());
    // The start is rounded up to a multiple of 4.
    assert!(HEAP.free() == SIZE && HEAP.allocated() == 0 && HEAP.largest() == SIZE);
}

fn boxes_vecs_strings() {
    {
        let b = Box::new(0x1234u16);
        let mut v: Vec<u8> = (0..100).collect();
        v.extend_from_slice(&[7; 50]);
        let mut s = String::from("c64");
        s.push_str(" heap");
        assert!(*b == 0x1234);
        assert!(v.len() == 150 && v[99] == 99 && v[149] == 7);
        assert!(s == "c64 heap");
        assert!(HEAP.allocated() >= 2 + 150 + 8);
    }
    // Everything dropped: one hole again.
    assert!(HEAP.allocated() == 0 && HEAP.largest() == SIZE);
}

/// A small pseudo-random sequence (16-bit LFSR, $B400 taps).
fn next(r: &mut u16) -> u16 {
    *r = (*r >> 1) ^ if *r & 1 != 0 { 0xB400 } else { 0 };
    *r
}

/// 300 random allocations and frees of 16 blocks with sizes 1–128 and
/// alignments 1–64: every block keeps its fill byte, is aligned, and the
/// heap's own sums agree; at the end one hole is left.
fn random_blocks() {
    let mut slots: [Option<(*mut u8, Layout, u8)>; 16] = [None; 16];
    let mut r = 0xACE1;
    let (mut allocs, mut fails) = (0u16, 0u16);
    for _ in 0..300 {
        let x = next(&mut r);
        let i = (x & 15) as usize;
        match slots[i].take() {
            Some((p, l, fill)) => {
                // SAFETY: the block is ours until dealloc.
                unsafe {
                    for k in 0..l.size() {
                        assert!(p.add(k).read() == fill, "a block was overwritten");
                    }
                    HEAP.dealloc(p, l);
                }
            }
            None => {
                let l = Layout::from_size_align((x >> 4 & 127) as usize + 1, 1 << ((x >> 11) % 7)).unwrap();
                // SAFETY: a valid layout; filled only inside the block.
                let p = unsafe { HEAP.alloc(l) };
                if p.is_null() {
                    fails += 1;
                    continue;
                }
                assert!(p as usize % l.align() == 0, "not aligned");
                let fill = x as u8 | 1;
                unsafe { p.write_bytes(fill, l.size()) };
                slots[i] = Some((p, l, fill));
                allocs += 1;
            }
        }
        let sum: u16 = slots.iter().flatten().map(|(_, l, _)| (l.size() as u16 + 3) & !3).sum();
        assert!(HEAP.allocated() == sum, "free list lost or gained bytes");
    }
    c64_test::log!("{} allocations, {} refused, largest hole {}\n", allocs, fails, HEAP.largest());
    assert!(allocs > 100);
    for (p, l, _) in slots.iter_mut().filter_map(Option::take) {
        // SAFETY: allocated above with this layout.
        unsafe { HEAP.dealloc(p, l) };
    }
    assert!(HEAP.allocated() == 0 && HEAP.largest() == SIZE);
}

fn full_heap_returns_null() {
    let l = Layout::from_size_align(1024, 1).unwrap();
    // SAFETY: valid layouts; null is checked; freed with the same layout.
    unsafe {
        let p: [*mut u8; 4] = core::array::from_fn(|_| HEAP.alloc(l));
        assert!(p.iter().all(|p| !p.is_null()));
        assert!(HEAP.free() == 0);
        assert!(HEAP.alloc(Layout::from_size_align(1, 1).unwrap()).is_null());
        // Free 1 and 3, then 2: the three merge into one hole.
        HEAP.dealloc(p[1], l);
        HEAP.dealloc(p[3], l);
        assert!(HEAP.free() == 2048 && HEAP.largest() == 1024);
        HEAP.dealloc(p[2], l);
        assert!(HEAP.largest() == 3072);
        HEAP.dealloc(p[0], l);
    }
    assert!(HEAP.largest() == SIZE);
}

c64_test::tests!(empty_until_init, boxes_vecs_strings, random_blocks, full_heap_returns_null);
