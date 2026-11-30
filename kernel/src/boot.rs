//! Limine boot protocol requests and the boot report.
//!
//! The report is a stable, machine-readable block on serial. The harness checks
//! it: for example `boot.firmware` must match the firmware the VM was started
//! with, so a BIOS run that somehow came up via UEFI fails.

use limine::firmware::{FIRMWARE_TYPE_EFI32, FIRMWARE_TYPE_EFI64, FIRMWARE_TYPE_X86BIOS};
use limine::request::{BootloaderInfoRequest, ExecutableCmdlineRequest, FirmwareTypeRequest};
use limine::{BaseRevision, RequestsEndMarker, RequestsStartMarker};

use crate::kprintln;

#[used]
#[unsafe(link_section = ".requests_start")]
static REQUESTS_START: RequestsStartMarker = RequestsStartMarker::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static BASE_REVISION: BaseRevision = BaseRevision::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static BOOTLOADER: BootloaderInfoRequest = BootloaderInfoRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static FIRMWARE: FirmwareTypeRequest = FirmwareTypeRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static CMDLINE: ExecutableCmdlineRequest = ExecutableCmdlineRequest::new();

#[used]
#[unsafe(link_section = ".requests_end")]
static REQUESTS_END: RequestsEndMarker = RequestsEndMarker::new();

pub fn firmware_name() -> &'static str {
    match FIRMWARE.response().map(|r| r.firmware_type) {
        Some(FIRMWARE_TYPE_X86BIOS) => "bios",
        Some(FIRMWARE_TYPE_EFI64) => "uefi",
        Some(FIRMWARE_TYPE_EFI32) => "uefi32",
        Some(_) => "other",
        None => "unknown",
    }
}

/// Print the boot report. Errors if the boot contract isn't met.
pub fn report() -> Result<(), &'static str> {
    kprintln!("boot.base_revision_supported: {}", BASE_REVISION.is_supported());
    kprintln!("boot.base_revision_actual: {:?}", BASE_REVISION.actual_revision());
    match BOOTLOADER.response() {
        Some(r) => kprintln!("boot.loader: {} {}", r.name(), r.version()),
        None => kprintln!("boot.loader: (no response)"),
    }
    kprintln!("boot.firmware: {}", firmware_name());
    if let Some(r) = CMDLINE.response() {
        kprintln!("boot.cmdline: {}", r.cmdline());
    }

    if !BASE_REVISION.is_supported() {
        return Err("Limine does not support base revision 6");
    }
    if FIRMWARE.response().is_none() {
        return Err("no firmware-type response from Limine");
    }
    Ok(())
}
