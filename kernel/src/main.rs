//! VICEBOOT kernel entry. Phase 2 (in progress): CPU basics, boot report,
//! test pattern (or the on-screen log with `debug` on the command line).

#![no_std]
#![no_main]

use kernel::{boot, exit, fb, kprintln};

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    kernel::init();
    kernel::memory::stack::run_on_new_stack(kmain)
}

extern "C" fn kmain() -> ! {
    kprintln!("VICEBOOT kernel {} starting", env!("CARGO_PKG_VERSION"));

    if let Err(e) = boot::report() {
        exit::fail(format_args!("{e}"));
    }

    if kernel::console::enabled() {
        kprintln!("debug mode: on-screen log active, test pattern skipped");
    } else {
        draw_test_pattern_on_all_framebuffers();
    }

    if cfg!(feature = "selftest-fail") {
        panic!("selftest-fail: deliberate failure to check the harness");
    }

    exit::pass_and_hold()
}

fn draw_test_pattern_on_all_framebuffers() {
    let Some(r) = boot::FRAMEBUFFER.response() else { return };
    for (i, f) in r.framebuffers().iter().enumerate() {
        match fb::Fb::new(f) {
            Ok(fb) if fb.width >= testpattern::MIN_W && fb.height >= testpattern::MIN_H => {
                fb.draw_test_pattern();
                kprintln!("boot.fb{i}.pattern: drawn, {} readback mismatches", fb.verify_test_pattern());
            }
            Ok(fb) => kprintln!("boot.fb{i}.pattern: skipped, {}x{} too small", fb.width, fb.height),
            Err(e) => kprintln!("boot.fb{i}.pattern: unusable ({e})"),
        }
    }
}
