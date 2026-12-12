// A timer that calls a function 100 times per second, whatever the main
// program is doing: a stopwatch.
#![no_std]
#![no_main]

use c64::cia::CiaInterrupts;
use c64::irq::Timer;
use c64::prelude::*;

c64::main!(start);

zero_page! {
    // The handler changes these, the main program shows them.
    static HUNDREDTHS: u8 = 0;
    static SECONDS: u16 = 0;
}

extern "C" fn tick(_why: CiaInterrupts) {
    let n = HUNDREDTHS.get() + 1;
    if n < 100 {
        HUNDREDTHS.set(n);
    } else {
        HUNDREDTHS.set(0);
        SECONDS.set(SECONDS.get() + 1);
    }
}

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    println!("A clock that runs by itself:");

    irq::set_cia1_handler(Some(tick));
    Timer::B1.start(PAL_HZ / 100, true);

    loop {
        // Both values together: no tick may come in between.
        let (s, h) = irq::critical(|| (SECONDS.get(), HUNDREDTHS.get()));
        screen::move_to(15, 10);
        print!("{s:4}.{h:02}");
    }
}
