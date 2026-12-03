//! Intel High Definition Audio controller driver (Phase 6, ADR 0015 and 0023):
//! PCI class 04/03, any vendor. Hardware access only; the codec logic (verbs,
//! widget graph, output paths, volume) is in the host-tested `hda` crate.
//!
//! - `regs`: register offsets, widths and bits; the MMIO accessor.
//! - `controller`: PCI enable, reset, codec discovery, verbs over CORB/RIRB
//!   with the Immediate Command interface as fallback.
//! - `codec`: reads a codec's audio function group into `hda::Codec`.
//! - `stream`: the output stream (BDL, format, position buffer or LPIB) and
//!   applying volume / mute / output choice.
//!
//! See docs/hda.md for the boot log lines and how to test.

mod codec;
mod controller;
pub mod regs;
mod stream;

pub use controller::{CmdPath, Controller, find_controllers};
pub use stream::{PositionSource, RING_BYTES, Stream};
