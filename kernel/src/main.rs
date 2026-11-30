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
    kernel::late_init();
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

    if kernel::console::enabled() {
        exit::announce_pass_hold();
        input_echo()
    }
    exit::pass_and_hold()
}

/// Debug mode on real hardware: show every input event, so keyboard, mouse and
/// touchpad can be checked without a serial port.
fn input_echo() -> ! {
    use kernel::input::{self, Event};
    kprintln!("input echo: press keys, move the mouse / touchpad (power off to end)");
    loop {
        while let Some(e) = input::pop() {
            match e {
                Event::Key { usage, down, source } => {
                    kprintln!("key {:<12} {} ({:?}, usage {:#04x})", input::usage_name(usage), if down { "down" } else { "up" }, source, usage)
                }
                Event::MouseMove { dx, dy, source } => kprintln!("mouse move {dx:+} {dy:+} ({source:?})"),
                Event::MouseButton { button, down, source } => {
                    kprintln!("mouse button {button} {} ({source:?})", if down { "down" } else { "up" })
                }
                Event::MouseWheel { delta, source } => kprintln!("mouse wheel {delta:+} ({source:?})"),
            }
        }
        kernel::cpu::idle();
    }
}

fn draw_test_pattern_on_all_framebuffers() {
    for (i, f) in boot::info().framebuffers.iter().enumerate() {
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
