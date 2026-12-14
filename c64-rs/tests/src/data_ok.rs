//! `unwrap` for c64-data's tests, without Rust's formatting, for which they have no room: `mod ok` with this file.

use c64::data::Error;
use c64::prelude::*;
use c64_test::{Log, log};

#[track_caller]
pub fn ok<T>(r: Result<T, Error>) -> T {
    match r {
        Ok(t) => t,
        Err(e) => stop(e),
    }
}

#[inline(never)]
#[track_caller]
fn stop(e: Error) -> ! {
    let (text, number) = match e {
        Error::Disk(drive, e) => {
            log!("drive ");
            Log::number(drive as u16);
            match e {
                disk::Error::Drive(n) => (": its error number ", n as u16),
                disk::Error::NoDrive => (": not there ", 0),
                disk::Error::DiskFull => (": full ", 0),
                disk::Error::ReadError => (": can't read ", 0),
                disk::Error::TooManyFiles => (": too many files ", 0),
                disk::Error::NotFound => (": not found ", 0),
                _ => (": another error ", 0),
            }
        }
        Error::WrongDisk(drive) => ("wrong disk in ", drive as u16),
        Error::Drives(n) => ("made for drives: ", n as u16),
        Error::BadLine(n) => ("bad line ", n),
        Error::NoDatabase => ("no database ", 0),
        Error::OtherFields => ("other fields ", 0),
        Error::TooManyTables => ("too many tables ", 0),
        Error::Exists => ("exists ", 0),
        Error::TooMuch => ("too much ", 0),
        Error::Damaged => ("damaged ", 0),
    };
    text.bytes().for_each(Log::byte);
    Log::number(number);
    log!("\n");
    panic!("an error of the database")
}
