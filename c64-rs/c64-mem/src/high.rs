//! Functions and tables in the RAM under the KERNAL.

use crate::{Area, RAM_UNDER_KERNAL, Region, current};

unsafe extern "C" {
    // The link script's (asm/under-kernal.ld).
    static __c64_high_end: u8;
}

/// What [`under_kernal!`](macro@crate::under_kernal) doesn't use of the RAM there.
pub(crate) fn rest() -> Region {
    let start = core::ptr::addr_of!(__c64_high_end) as u16;
    Region { start, len: RAM_UNDER_KERNAL.end() as u16 - start }
}

/// Runs before `main`, after [`prepare!`](macro@crate::prepare).
#[doc(hidden)]
pub extern "C" fn check_under_kernal() {
    assert!(
        current().e000() == Area::Ram,
        "mem::under_kernal!: the KERNAL is still there and hides what you put under it. Write mem::prepare!(mem::Config::Io); outside of any function"
    );
}

/// Puts functions and tables into the 8 KB under the KERNAL, `$E000`–`$FFF9`. Then there is
/// more room for the rest of your program.
///
/// ```ignore
/// mem::prepare!(mem::Config::Io); // without the KERNAL
///
/// mem::under_kernal! {
///     static HEIGHTS: [u8; 8] = [0, 3, 5, 6, 6, 5, 3, 0];
///
///     /// How high the ball is.
///     fn height(step: u8) -> u8 {
///         HEIGHTS[step as usize % HEIGHTS.len()]
///     }
/// }
/// ```
///
/// You use them like all others. Good for big things: the levels of a game, its title
/// picture. Interrupt handlers (`extern "C" fn`) can be there as well. The macro can stand in several places of a program.
///
/// Four rules:
/// - The program needs `mem::prepare!(mem::Config::Io)`; without it, it stops at the start
///   and says so.
/// - Functions there can use the keyboard and the disk through `c64-kernal`. But what you
///   give to `kernal::with_kernal` or [`with`](crate::with) must not call a function or
///   read a table from here: the KERNAL's ROM covers them until it is done.
/// - Write texts as bytes: `static NAME: [u8; 6] = *b"CASTLE";` with the right number. In a
///   `&str` only the address would be here; the letters would stay in the other memory. So do
///   the texts inside of functions.
/// - For an empty table that your program fills, take
///   [`claim_under_kernal`](crate::claim_under_kernal) instead: it gives you what is left
///   here, and needs no room in the file.
///
/// If it is too much, the program doesn't build: `section '.c64_high' will not fit in region
/// 'c64_high'`. Everything together, with what lies here, must also fit into `$0801`–`$CFFF`
/// while it is loaded; afterwards that memory is free. For more than that, load
/// the rest from the disk.
///
/// (How it works: what is here is loaded behind your variables, and copied up before `main`,
/// in 0.14 seconds for all 8 KB. The functions are never inlined.)
#[macro_export]
macro_rules! under_kernal {
    ($($items:tt)+) => {
        $crate::__under_kernal! { $($items)+ }
        const _: () = {
            unsafe extern "C" {
                fn c64_mem_high_up();
                fn __do_init_array();
            }
            #[used]
            #[unsafe(link_section = ".init_array.200")]
            static CHECK: extern "C" fn() = $crate::check_under_kernal;
            // Link the copy routine, and the C runtime's caller of the check.
            #[used]
            static NEEDED: [unsafe extern "C" fn(); 2] = [c64_mem_high_up, __do_init_array];
        };
    };
}

/// One item after the other.
#[doc(hidden)]
#[macro_export]
macro_rules! __under_kernal {
    () => {};
    ($(#[$m:meta])* $v:vis static $name:ident: $t:ty = $init:expr; $($rest:tt)*) => {
        $(#[$m])*
        #[unsafe(link_section = ".c64_high.data")]
        $v static $name: $t = $init;
        $crate::__under_kernal! { $($rest)* }
    };
    ($(#[$m:meta])* $v:vis fn $name:ident($($args:tt)*) $(-> $r:ty)? $body:block $($rest:tt)*) => {
        $(#[$m])*
        #[inline(never)]
        #[unsafe(link_section = ".c64_high.text")]
        $v fn $name($($args)*) $(-> $r)? $body
        $crate::__under_kernal! { $($rest)* }
    };
    // Interrupt handlers.
    ($(#[$m:meta])* $v:vis extern "C" fn $name:ident($($args:tt)*) $(-> $r:ty)? $body:block $($rest:tt)*) => {
        $(#[$m])*
        #[inline(never)]
        #[unsafe(link_section = ".c64_high.text")]
        $v extern "C" fn $name($($args)*) $(-> $r)? $body
        $crate::__under_kernal! { $($rest)* }
    };
    ($($other:tt)+) => {
        compile_error!("mem::under_kernal! takes `static NAME: Type = value;` and `fn name(...) { ... }`, without `mut`, `unsafe`, `const` or <T>");
    };
}
