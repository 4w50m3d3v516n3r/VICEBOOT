//! Linux x86-64 system calls, the subset musl and VICE need (Phase 8, ADR 0017).
//!
//! Numbers, argument order, structures and error numbers are Linux's
//! (`arch/x86/entry/syscalls/syscall_64.tbl`, `asm-generic/errno*.h`), so a
//! static musl program behaves the same here and on Linux; the tests run the
//! same binaries on both and compare. Anything not implemented returns
//! `-ENOSYS` and is logged once.

use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use spin::Mutex;
use x86_64::structures::paging::PageTableFlags as F;

use super::entry::{self, SyscallFrame};
use super::{BRK_MAX, MMAP_END, PROC, Process};
use crate::fs::{self, OpenMode};
use crate::memory::PAGE;
use crate::memory::paging::{self, USER_TOP};
use crate::{kprintln, time};

// Linux error numbers.
pub const EPERM: i64 = 1;
pub const ENOENT: i64 = 2;
pub const EIO: i64 = 5;
pub const EBADF: i64 = 9;
pub const EAGAIN: i64 = 11;
pub const ENOMEM: i64 = 12;
pub const EFAULT: i64 = 14;
pub const EBUSY: i64 = 16;
pub const EEXIST: i64 = 17;
pub const ENOTDIR: i64 = 20;
pub const EISDIR: i64 = 21;
pub const EINVAL: i64 = 22;
pub const EMFILE: i64 = 24;
pub const ENOTTY: i64 = 25;
pub const ENOSPC: i64 = 28;
pub const ESPIPE: i64 = 29;
pub const EROFS: i64 = 30;
pub const ENAMETOOLONG: i64 = 36;
pub const ENOSYS: i64 = 38;
pub const ENOTEMPTY: i64 = 39;
pub const ETIMEDOUT: i64 = 110;

const AT_FDCWD: i64 = -100;
const AT_EMPTY_PATH: u64 = 0x1000;
const AT_REMOVEDIR: u64 = 0x200;
const O_ACCMODE: u64 = 3;
const O_CREAT: u64 = 0x40;
const O_EXCL: u64 = 0x80;
const O_TRUNC: u64 = 0x200;
const O_APPEND: u64 = 0x400;
const O_DIRECTORY: u64 = 0x1_0000;
const MAX_FDS: usize = 256;

pub type R = Result<i64, i64>;

/// An open file description (shared by `dup`ed descriptors).
pub enum Fd {
    /// stdin/stdout/stderr (0/1/2): the kernel log (stdin reads end of file).
    Console(u8),
    File { f: Box<dyn fs::File>, pos: u64, append: bool, flags: u64, path: String },
    Dir { entries: Vec<fs::DirEntry>, pos: usize, path: String },
    Tcp(Box<super::sock::TcpFd>),
    Udp(Box<super::sock::UdpFd>),
    /// /dev/vbvideo, /dev/vbaudio, /dev/vbinput, /dev/null, /dev/zero (Phase 9).
    Dev(super::dev::Dev),
    /// eventfd: a counter (libcurl's wake-up channel, docs/vice-features.md F2).
    Event { count: u64, nonblock: bool, semaphore: bool },
}

impl Drop for super::sock::TcpFd {
    fn drop(&mut self) {
        // The last descriptor closed: let the connection finish sending (FIN).
        if let super::sock::TcpState::Conn(s) = core::mem::replace(&mut self.state, super::sock::TcpState::Fresh(0)) {
            super::sock::linger(s);
        }
    }
}

pub type FdRef = Arc<Mutex<Fd>>;

fn errno(e: fs::Error) -> i64 {
    match e {
        fs::Error::NotFound => ENOENT,
        fs::Error::NotADirectory => ENOTDIR,
        fs::Error::IsADirectory => EISDIR,
        fs::Error::ReadOnly => EROFS,
        fs::Error::InvalidPath => ENOENT,
        fs::Error::AlreadyExists => EEXIST,
        fs::Error::NotEmpty => ENOTEMPTY,
        fs::Error::NoSpace => ENOSPC,
        fs::Error::Busy => EBUSY,
        fs::Error::Io => EIO,
    }
}

// ------------------------------------------------------------------ user memory

/// Every page of [ptr, ptr+len) is mapped for user mode (and writable if asked).
fn user_ok(ptr: u64, len: u64, write: bool) -> bool {
    if len == 0 {
        return true;
    }
    let Some(end) = ptr.checked_add(len) else { return false };
    if end > USER_TOP || ptr == 0 {
        return false;
    }
    let mut p = ptr & !(PAGE - 1);
    while p < end {
        match paging::translate(p) {
            Some((_, f)) if f.contains(F::USER_ACCESSIBLE) && (!write || f.contains(F::WRITABLE)) => {}
            _ => return false,
        }
        p += PAGE;
    }
    true
}

pub(super) fn ubuf<'a>(ptr: u64, len: u64) -> Result<&'a [u8], i64> {
    if !user_ok(ptr, len, false) {
        return Err(EFAULT);
    }
    // SAFETY: checked mapped for user mode; one process, so it stays mapped meanwhile.
    Ok(if len == 0 { &[] } else { unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) } })
}

pub(super) fn ubuf_mut<'a>(ptr: u64, len: u64) -> Result<&'a mut [u8], i64> {
    if !user_ok(ptr, len, true) {
        return Err(EFAULT);
    }
    // SAFETY: as above, and writable.
    Ok(if len == 0 { &mut [] } else { unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, len as usize) } })
}

pub(super) fn put<T: Copy>(ptr: u64, v: T) -> Result<(), i64> {
    let b = ubuf_mut(ptr, size_of::<T>() as u64)?;
    // SAFETY: the buffer has exactly size_of::<T>() writable bytes.
    unsafe { (b.as_mut_ptr() as *mut T).write_unaligned(v) };
    Ok(())
}

pub(super) fn get<T: Copy>(ptr: u64) -> Result<T, i64> {
    let b = ubuf(ptr, size_of::<T>() as u64)?;
    // SAFETY: as above, readable.
    Ok(unsafe { (b.as_ptr() as *const T).read_unaligned() })
}

/// A NUL-terminated string from user memory (paths: at most 4095 bytes).
fn ustr(ptr: u64) -> Result<String, i64> {
    let mut v = Vec::new();
    let mut p = ptr;
    loop {
        if !user_ok(p, 1, false) {
            return Err(EFAULT);
        }
        // SAFETY: checked just above.
        let b = unsafe { (p as *const u8).read() };
        if b == 0 {
            break;
        }
        v.push(b);
        if v.len() >= 4096 {
            return Err(ENAMETOOLONG);
        }
        p += 1;
    }
    String::from_utf8(v).map_err(|_| ENOENT)
}

// ------------------------------------------------------------------ process state

fn with_proc<T>(f: impl FnOnce(&mut Process) -> T) -> T {
    f(PROC.lock().as_mut().expect("system call without a process"))
}

pub(super) fn with_proc_pub<T>(f: impl FnOnce(&mut Process) -> T) -> T {
    with_proc(f)
}

pub(super) fn fd_get_pub(fd: u64) -> Result<FdRef, i64> {
    fd_get(fd)
}

pub(super) fn fd_alloc_pub(p: &mut Process, f: FdRef, min: usize) -> R {
    fd_alloc(p, f, min)
}

fn fd_get(fd: u64) -> Result<FdRef, i64> {
    with_proc(|p| p.fds.get(fd as usize).and_then(|x| x.clone()).ok_or(EBADF))
}

fn fd_alloc(p: &mut Process, f: FdRef, min: usize) -> R {
    let slot = (min..MAX_FDS).find(|&i| p.fds.get(i).is_none_or(|x| x.is_none())).ok_or(EMFILE)?;
    if p.fds.len() <= slot {
        p.fds.resize(slot + 1, None);
    }
    p.fds[slot] = Some(f);
    Ok(slot as i64)
}

/// Absolute, normalized path for `path` relative to `dirfd` (or the cwd).
fn resolve(dirfd: i64, path: &str) -> Result<String, i64> {
    if path.is_empty() {
        return Err(ENOENT);
    }
    let full = if path.starts_with('/') {
        String::from(path)
    } else {
        let base = if dirfd == AT_FDCWD {
            with_proc(|p| p.cwd.clone())
        } else {
            match &*fd_get(dirfd as u64)?.lock() {
                Fd::Dir { path, .. } => path.clone(),
                _ => return Err(ENOTDIR),
            }
        };
        format!("{base}/{path}")
    };
    fs::normalize(&full).map(|p| format!("/{p}")).map_err(|_| ENOENT)
}

// ------------------------------------------------------------------ console

/// stdout/stderr: kept per process (tests, the crash screen), not mirrored to
/// the kernel log: on the serial port that costs the program the transmit
/// time (VICE writes its own log file). The debug image shows it on screen.
fn console_write(stream: u8, b: &[u8]) {
    with_proc(|p| if stream == 2 { p.errout.extend_from_slice(b) } else { p.output.extend_from_slice(b) });
    crate::console::write_fmt(format_args!("{}", String::from_utf8_lossy(b)));
}

// ------------------------------------------------------------------ files

fn do_read(fd: u64, buf: &mut [u8], at: Option<u64>) -> R {
    let f = fd_get(fd)?;
    if matches!(&*f.lock(), Fd::Tcp(_) | Fd::Udp(_)) {
        return if at.is_some() { Err(ESPIPE) } else { super::sock::recv(&f, buf, 0).map(|r| r.0) };
    }
    let dev = if let Fd::Dev(d) = &*f.lock() { Some(*d) } else { None };
    if let Some(d) = dev {
        return super::dev::read(d, buf);
    }
    let mut g = f.lock();
    match &mut *g {
        Fd::Event { count, semaphore, .. } => {
            if at.is_some() {
                return Err(ESPIPE);
            }
            if buf.len() < 8 {
                return Err(EINVAL);
            }
            // One thread per process: nobody could ever write while a
            // blocking read waits, so an empty counter is EAGAIN either way.
            if *count == 0 {
                return Err(EAGAIN);
            }
            let v = if *semaphore { 1 } else { *count };
            *count -= v;
            buf[..8].copy_from_slice(&v.to_le_bytes());
            Ok(8)
        }
        Fd::Console(_) => Ok(0), // stdin: end of file (keyboard input comes with VICE)
        Fd::Dir { .. } => Err(EISDIR),
        Fd::Tcp(_) | Fd::Udp(_) | Fd::Dev(_) => Err(ESPIPE),
        Fd::File { f, pos, .. } => {
            let off = at.unwrap_or(*pos);
            let n = f.read_at(off, buf).map_err(errno)?;
            if at.is_none() {
                *pos += n as u64;
            }
            Ok(n as i64)
        }
    }
}

fn do_write(fd: u64, buf: &[u8], at: Option<u64>) -> R {
    let f = fd_get(fd)?;
    if matches!(&*f.lock(), Fd::Tcp(_) | Fd::Udp(_)) {
        return if at.is_some() { Err(ESPIPE) } else { super::sock::send(&f, buf, None, 0) };
    }
    let dev = if let Fd::Dev(d) = &*f.lock() { Some(*d) } else { None };
    if let Some(d) = dev {
        return super::dev::write(d, buf);
    }
    let mut g = f.lock();
    match &mut *g {
        Fd::Event { count, .. } => {
            if at.is_some() {
                return Err(ESPIPE);
            }
            if buf.len() < 8 {
                return Err(EINVAL);
            }
            let v = u64::from_le_bytes(buf[..8].try_into().unwrap());
            if v == u64::MAX {
                return Err(EINVAL);
            }
            // The counter's maximum is 2^64 - 2; more would block (EAGAIN here).
            match count.checked_add(v).filter(|&c| c < u64::MAX) {
                Some(c) => *count = c,
                None => return Err(EAGAIN),
            }
            Ok(8)
        }
        Fd::Console(s) => {
            let s = *s;
            drop(g);
            console_write(s, buf);
            Ok(buf.len() as i64)
        }
        Fd::Dir { .. } => Err(EISDIR),
        Fd::Tcp(_) | Fd::Udp(_) | Fd::Dev(_) => Err(ESPIPE),
        Fd::File { f, pos, append, flags, .. } => {
            if *flags & O_ACCMODE == 0 {
                return Err(EBADF);
            }
            let off = match at {
                Some(o) => o,
                None if *append => f.size(),
                None => *pos,
            };
            let mut done = 0;
            while done < buf.len() {
                let n = f.write_at(off + done as u64, &buf[done..]).map_err(errno)?;
                if n == 0 {
                    break;
                }
                done += n;
            }
            if at.is_none() {
                *pos = off + done as u64;
            }
            Ok(done as i64)
        }
    }
}

fn readlink(dirfd: i64, path: u64, buf: u64, size: u64) -> R {
    let p = ustr(path)?;
    if p == "/proc/self/exe" {
        let exe = with_proc(|p| p.exe.clone());
        let n = exe.len().min(size as usize);
        ubuf_mut(buf, n as u64)?.copy_from_slice(&exe.as_bytes()[..n]);
        return Ok(n as i64);
    }
    let p = resolve(dirfd, &p)?;
    fs::metadata(&p).map_err(errno)?;
    Err(EINVAL) // exists, but is not a link
}

fn openat(dirfd: i64, path: u64, flags: u64) -> R {
    let path = resolve(dirfd, &ustr(path)?)?;
    if let Some(d) = super::dev::open(&path) {
        let fd = Arc::new(Mutex::new(Fd::Dev(d)));
        return with_proc(|p| fd_alloc(p, fd, 0));
    }
    let meta = fs::metadata(&path);
    if let Ok(m) = meta {
        if flags & O_CREAT != 0 && flags & O_EXCL != 0 {
            return Err(EEXIST);
        }
        if m.kind == fs::Kind::Dir {
            if flags & O_ACCMODE != 0 {
                return Err(EISDIR);
            }
            let entries = fs::read_dir(&path).map_err(errno)?;
            let fd = Arc::new(Mutex::new(Fd::Dir { entries, pos: 0, path }));
            return with_proc(|p| fd_alloc(p, fd, 0));
        }
    }
    if flags & O_DIRECTORY != 0 {
        return Err(if meta.is_ok() { ENOTDIR } else { ENOENT });
    }
    let mode = if flags & O_ACCMODE == 0 {
        OpenMode::Read
    } else {
        OpenMode::Write { create: flags & O_CREAT != 0, truncate: flags & O_TRUNC != 0 }
    };
    let f = fs::open(&path, mode).map_err(errno)?;
    let fd = Arc::new(Mutex::new(Fd::File { f, pos: 0, append: flags & O_APPEND != 0, flags, path }));
    with_proc(|p| fd_alloc(p, fd, 0))
}

/// Linux `struct stat` (x86-64, 144 bytes).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Stat {
    dev: u64,
    ino: u64,
    nlink: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    _pad: u32,
    rdev: u64,
    size: i64,
    blksize: i64,
    blocks: i64,
    atime: [i64; 2],
    mtime: [i64; 2],
    ctime: [i64; 2],
    _reserved: [i64; 3],
}

fn ino(path: &str) -> u64 {
    path.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)) | 1
}

/// access/faccessat: a path exists if a file has it or it is one of our devices.
fn access(path: &str) -> R {
    if super::dev::open(path).is_some() {
        return Ok(0);
    }
    fs::metadata(path).map(|_| 0).map_err(errno)
}

fn stat_of(kind: Option<fs::Kind>, size: u64, path: &str) -> Stat {
    let mode = match kind {
        Some(fs::Kind::Dir) => 0o040755,
        Some(fs::Kind::File) => 0o100644,
        None => 0o020620, // character device (the console)
    };
    Stat { dev: 1, ino: ino(path), nlink: 1, mode, size: size as i64, blksize: 4096, blocks: size.div_ceil(512) as i64, ..Default::default() }
}

fn fstat(fd: u64, out: u64) -> R {
    let f = fd_get(fd)?;
    let st = match &*f.lock() {
        Fd::Console(_) => stat_of(None, 0, "/dev/console"),
        Fd::Dir { path, .. } => stat_of(Some(fs::Kind::Dir), 0, path),
        Fd::File { f, path, .. } => stat_of(Some(fs::Kind::File), f.size(), path),
        Fd::Tcp(_) | Fd::Udp(_) => Stat { mode: 0o140777, nlink: 1, blksize: 4096, ..Default::default() },
        Fd::Dev(_) => stat_of(None, 0, "/dev"),
        // anon_inode:[eventfd] on Linux: a regular-looking file of size 0, mode 0600.
        Fd::Event { .. } => Stat { mode: 0o000600, nlink: 1, blksize: 4096, ..Default::default() },
    };
    put(out, st)?;
    Ok(0)
}

fn fstatat(dirfd: i64, path: u64, out: u64, flags: u64) -> R {
    let p = ustr(path)?;
    if p.is_empty() && flags & AT_EMPTY_PATH != 0 {
        if dirfd != AT_FDCWD {
            return fstat(dirfd as u64, out);
        }
        let cwd = with_proc(|pr| pr.cwd.clone());
        put(out, stat_of(Some(fs::Kind::Dir), 0, &cwd))?;
        return Ok(0);
    }
    let full = resolve(dirfd, &p)?;
    let m = fs::metadata(&full).map_err(errno)?;
    put(out, stat_of(Some(m.kind), m.size, &full))?;
    Ok(0)
}

fn getdents64(fd: u64, buf: u64, len: u64) -> R {
    let out = ubuf_mut(buf, len)?;
    let f = fd_get(fd)?;
    let mut g = f.lock();
    let Fd::Dir { entries, pos, .. } = &mut *g else { return Err(ENOTDIR) };
    let mut off = 0usize;
    // "." and ".." first, as Linux lists them.
    while *pos < entries.len() + 2 {
        let (name, ty) = match *pos {
            0 => (".", 4u8),
            1 => ("..", 4u8),
            i => {
                let e = &entries[i - 2];
                (e.name.as_str(), if e.kind == fs::Kind::Dir { 4 } else { 8 })
            }
        };
        let reclen = (19 + name.len() + 1).next_multiple_of(8);
        if off + reclen > out.len() {
            if off == 0 {
                return Err(EINVAL);
            }
            break;
        }
        let e = &mut out[off..off + reclen];
        e.fill(0);
        e[0..8].copy_from_slice(&ino(name).to_le_bytes());
        e[8..16].copy_from_slice(&((*pos + 1) as i64).to_le_bytes());
        e[16..18].copy_from_slice(&(reclen as u16).to_le_bytes());
        e[18] = ty;
        e[19..19 + name.len()].copy_from_slice(name.as_bytes());
        off += reclen;
        *pos += 1;
    }
    Ok(off as i64)
}

fn lseek(fd: u64, off: i64, whence: u64) -> R {
    let f = fd_get(fd)?;
    let mut g = f.lock();
    match &mut *g {
        Fd::File { f, pos, .. } => {
            let base = match whence {
                0 => 0,
                1 => *pos as i64,
                2 => f.size() as i64,
                _ => return Err(EINVAL),
            };
            let n = base.checked_add(off).filter(|&n| n >= 0).ok_or(EINVAL)?;
            *pos = n as u64;
            Ok(n)
        }
        Fd::Dir { pos, .. } if whence == 0 && off == 0 => {
            *pos = 0;
            Ok(0)
        }
        _ => Err(ESPIPE),
    }
}

// ------------------------------------------------------------------ memory

fn brk(addr: u64) -> R {
    with_proc(|p| {
        if addr < p.brk_start || addr > p.brk_start + BRK_MAX {
            return Ok(p.brk as i64);
        }
        let (old_end, new_end) = (p.brk.next_multiple_of(PAGE), addr.next_multiple_of(PAGE));
        if new_end > old_end {
            if paging::map_user(old_end, (new_end - old_end) / PAGE, true, false).is_err() {
                paging::unmap_user(old_end, (new_end - old_end) / PAGE);
                return Ok(p.brk as i64);
            }
            p.maps.push((old_end, (new_end - old_end) / PAGE));
        } else if new_end < old_end {
            paging::unmap_user(new_end, (old_end - new_end) / PAGE);
        }
        p.brk = addr;
        Ok(addr as i64)
    })
}

const MAP_FIXED: u64 = 0x10;
const MAP_ANONYMOUS: u64 = 0x20;

fn mmap(addr: u64, len: u64, prot: u64, flags: u64, fd: i64, off: u64) -> R {
    if len == 0 || !off.is_multiple_of(PAGE) {
        return Err(EINVAL);
    }
    let pages = len.div_ceil(PAGE);
    let at = with_proc(|p| -> R {
        let at = if flags & MAP_FIXED != 0 {
            if !addr.is_multiple_of(PAGE) || addr.checked_add(pages * PAGE).is_none_or(|e| e > USER_TOP) {
                return Err(EINVAL);
            }
            paging::unmap_user(addr, pages);
            addr
        } else {
            let a = p.mmap_next;
            if a + pages * PAGE > MMAP_END {
                return Err(ENOMEM);
            }
            // One unmapped guard page between mappings.
            p.mmap_next = a + (pages + 1) * PAGE;
            a
        };
        if paging::map_user(at, pages, true, false).is_err() {
            paging::unmap_user(at, pages);
            return Err(ENOMEM);
        }
        p.maps.push((at, pages));
        Ok(at as i64)
    })? as u64;
    if flags & MAP_ANONYMOUS == 0 && fd >= 0 {
        // A private file mapping: a copy of the file contents.
        let buf = ubuf_mut(at, pages * PAGE)?;
        let f = fd_get(fd as u64)?;
        if let Fd::File { f, .. } = &mut *f.lock() {
            let mut done = 0;
            while done < buf.len() {
                let n = f.read_at(off + done as u64, &mut buf[done..]).map_err(errno)?;
                if n == 0 {
                    break;
                }
                done += n;
            }
        } else {
            return Err(EBADF);
        }
    }
    paging::protect_user(at, pages, prot & 2 != 0, prot & 4 != 0);
    Ok(at as i64)
}

// ------------------------------------------------------------------ time

/// Seconds since 1970 at boot (RTC), so that realtime = this + monotonic.
fn epoch_at_boot() -> i64 {
    static BASE: spin::Once<i64> = spin::Once::new();
    *BASE.call_once(|| {
        let t = crate::rtc::datetime();
        // Days from civil (Howard Hinnant's algorithm).
        let (y, m, d) = (t.year as i64 - if t.month <= 2 { 1 } else { 0 }, t.month as i64, t.day as i64);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        days * 86400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64 - (time::now_ns() / 1_000_000_000) as i64
    })
}

/// User clocks read the fast clock (`time::fast_now_ns`: no timer device
/// access when the TSC isn't usable; ADR 0018).
fn clock_ns(clk: u64) -> Result<u64, i64> {
    let mono = time::fast_now_ns();
    match clk {
        0 | 5 | 8 | 11 => Ok((epoch_at_boot().max(0) as u64) * 1_000_000_000 + mono), // REALTIME (+ COARSE, ALARM, TAI)
        1 | 2 | 3 | 4 | 6 | 7 | 9 => Ok(mono),
        _ => Err(EINVAL),
    }
}

/// After a sleep: also wait until the fast clock (what the program reads)
/// shows `until`, so a program that measures its sleep never sees it short.
fn fast_catch_up(until: u64) {
    while time::fast_now_ns() < until {
        crate::cpu::idle();
    }
}

fn sleep_until(deadline: u64) {
    while time::now_ns() + 1_500_000 < deadline {
        crate::cpu::idle();
    }
    while time::now_ns() < deadline {
        core::hint::spin_loop();
    }
}

fn read_timespec(ptr: u64) -> Result<u64, i64> {
    let ts: [i64; 2] = get(ptr)?;
    if ts[0] < 0 || !(0..1_000_000_000).contains(&ts[1]) {
        return Err(EINVAL);
    }
    Ok(ts[0] as u64 * 1_000_000_000 + ts[1] as u64)
}

// ------------------------------------------------------------------ misc

fn random_fill(buf: &mut [u8]) {
    static STATE: spin::Mutex<u64> = spin::Mutex::new(0);
    let mut s = STATE.lock();
    if *s == 0 {
        *s = time::rdtsc() | 1;
    }
    for b in buf {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *b = (*s >> 24) as u8;
    }
}

fn uname(out: u64) -> R {
    let mut u = [0u8; 65 * 6];
    for (i, s) in ["VICEBOOT", "viceboot", "0.1", env!("CARGO_PKG_VERSION"), "x86_64", "(none)"].iter().enumerate() {
        u[i * 65..i * 65 + s.len()].copy_from_slice(s.as_bytes());
    }
    ubuf_mut(out, u.len() as u64)?.copy_from_slice(&u);
    Ok(0)
}

static UNKNOWN: spin::Mutex<BTreeSet<u64>> = spin::Mutex::new(BTreeSet::new());

/// Per system call number: calls and nanoseconds spent (diagnostics, tests).
const NSTAT: usize = 512;
static CALLS: [core::sync::atomic::AtomicU64; NSTAT] = [const { core::sync::atomic::AtomicU64::new(0) }; NSTAT];
static CALL_NS: [core::sync::atomic::AtomicU64; NSTAT] = [const { core::sync::atomic::AtomicU64::new(0) }; NSTAT];

/// (number, calls, total ns) for every system call used since the last reset, most time first.
pub fn call_stats() -> alloc::vec::Vec<(usize, u64, u64)> {
    use core::sync::atomic::Ordering::Relaxed;
    // Counted in TSC ticks (a read costs nothing); converted here, roughly where
    // the TSC isn't trusted (statistics only).
    let hz = time::tsc_hz().max(1);
    let mut v: alloc::vec::Vec<_> = (0..NSTAT)
        .filter(|&i| CALLS[i].load(Relaxed) > 0)
        .map(|i| (i, CALLS[i].load(Relaxed), (CALL_NS[i].load(Relaxed) as u128 * 1_000_000_000 / hz as u128) as u64))
        .collect();
    v.sort_by(|a, b| b.2.cmp(&a.2));
    v
}

/// nanosleep: total time asked for (the time spent is in `call_stats`).
pub static SLEEP_ASKED_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub fn reset_call_stats() {
    SLEEP_ASKED_NS.store(0, core::sync::atomic::Ordering::Relaxed);
    use core::sync::atomic::Ordering::Relaxed;
    for i in 0..NSTAT {
        CALLS[i].store(0, Relaxed);
        CALL_NS[i].store(0, Relaxed);
    }
}

pub fn dispatch(f: &mut SyscallFrame) -> i64 {
    use core::sync::atomic::Ordering::Relaxed;
    let nr = f.nr as usize;
    // TSC, not `now_ns`: without a trusted TSC `now_ns` reads a timer device,
    // which cost two PM-timer exits (~60 us) per system call on VirtualBox.
    let t0 = time::rdtsc();
    // The kernel log onto the stick when due (process context, no lock held).
    crate::logsave::poll();
    let r = dispatch_inner(f);
    if nr < NSTAT {
        CALLS[nr].fetch_add(1, Relaxed);
        CALL_NS[nr].fetch_add(time::rdtsc().wrapping_sub(t0), Relaxed);
    }
    r
}

fn dispatch_inner(f: &mut SyscallFrame) -> i64 {
    let (a0, a1, a2, a3, a4, a5) = (f.a0, f.a1, f.a2, f.a3, f.a4, f.a5);
    let r: R = match f.nr {
        0 => ubuf_mut(a1, a2).and_then(|b| do_read(a0, b, None)),
        1 => ubuf(a1, a2).and_then(|b| do_write(a0, b, None)),
        17 => ubuf_mut(a1, a2).and_then(|b| do_read(a0, b, Some(a3))),
        18 => ubuf(a1, a2).and_then(|b| do_write(a0, b, Some(a3))),
        19 | 20 => (|| {
            // readv / writev: struct iovec { void *base; size_t len; }
            let mut total = 0i64;
            for i in 0..a2.min(1024) {
                let iov: [u64; 2] = get(a1 + i * 16)?;
                if iov[1] == 0 {
                    continue;
                }
                let n = if f.nr == 19 { do_read(a0, ubuf_mut(iov[0], iov[1])?, None)? } else { do_write(a0, ubuf(iov[0], iov[1])?, None)? };
                total += n;
                if (n as u64) < iov[1] {
                    break;
                }
            }
            Ok(total)
        })(),
        2 => openat(AT_FDCWD, a0, a1),
        257 => openat(a0 as i64, a1, a2),
        3 => with_proc(|p| match p.fds.get_mut(a0 as usize) {
            Some(slot @ Some(_)) => {
                *slot = None;
                Ok(0)
            }
            _ => Err(EBADF),
        }),
        8 => lseek(a0, a1 as i64, a2),
        // eventfd / eventfd2(initval, flags): EFD_SEMAPHORE 1, EFD_NONBLOCK 0x800 (EFD_CLOEXEC ignored).
        284 | 290 => {
            let flags = if f.nr == 290 { a1 } else { 0 };
            if flags & !(1 | 0x800 | 0x80000) != 0 {
                Err(EINVAL)
            } else {
                let fd = Arc::new(Mutex::new(Fd::Event { count: a0 & 0xFFFF_FFFF, nonblock: flags & 0x800 != 0, semaphore: flags & 1 != 0 }));
                with_proc(|p| fd_alloc(p, fd, 0))
            }
        }
        5 => fstat(a0, a1),
        4 => fstatat(AT_FDCWD, a0, a1, 0),
        6 => fstatat(AT_FDCWD, a0, a1, 0),
        262 => fstatat(a0 as i64, a1, a2, a3),
        217 => getdents64(a0, a1, a2),
        21 => ustr(a0).and_then(|p| resolve(AT_FDCWD, &p)).and_then(|p| access(&p)),
        269 => ustr(a1).and_then(|p| resolve(a0 as i64, &p)).and_then(|p| access(&p)),
        83 => ustr(a0).and_then(|p| resolve(AT_FDCWD, &p)).and_then(|p| fs::create_dir(&p).map(|_| 0).map_err(errno)),
        258 => ustr(a1).and_then(|p| resolve(a0 as i64, &p)).and_then(|p| fs::create_dir(&p).map(|_| 0).map_err(errno)),
        84 | 87 => ustr(a0).and_then(|p| resolve(AT_FDCWD, &p)).and_then(|p| {
            let is_dir = fs::metadata(&p).map_err(errno)?.kind == fs::Kind::Dir;
            if is_dir != (f.nr == 84) {
                return Err(if is_dir { EISDIR } else { ENOTDIR });
            }
            fs::remove(&p).map(|_| 0).map_err(errno)
        }),
        263 => ustr(a1).and_then(|p| resolve(a0 as i64, &p)).and_then(|p| {
            let is_dir = fs::metadata(&p).map_err(errno)?.kind == fs::Kind::Dir;
            if is_dir != (a2 & AT_REMOVEDIR != 0) {
                return Err(if is_dir { EISDIR } else { ENOTDIR });
            }
            fs::remove(&p).map(|_| 0).map_err(errno)
        }),
        82 => (|| {
            let (from, to) = (resolve(AT_FDCWD, &ustr(a0)?)?, resolve(AT_FDCWD, &ustr(a1)?)?);
            fs::rename(&from, &to).map(|_| 0).map_err(errno)
        })(),
        264 | 316 => (|| {
            let (from, to) = (resolve(a0 as i64, &ustr(a1)?)?, resolve(a2 as i64, &ustr(a3)?)?);
            fs::rename(&from, &to).map(|_| 0).map_err(errno)
        })(),
        74 | 75 => fd_get(a0).and_then(|f| match &mut *f.lock() {
            Fd::File { f, .. } => f.sync().map(|_| 0).map_err(errno),
            _ => Ok(0),
        }),
        77 => fd_get(a0).and_then(|f| match &mut *f.lock() {
            Fd::File { f, .. } => f.set_len(a1).map(|_| 0).map_err(errno),
            _ => Err(EINVAL),
        }),
        76 => ustr(a0).and_then(|p| resolve(AT_FDCWD, &p)).and_then(|p| {
            // truncate(path, length)
            let mut f = fs::open(&p, OpenMode::Write { create: false, truncate: false }).map_err(errno)?;
            f.set_len(a1).map(|_| 0).map_err(errno)
        }),
        79 => (|| {
            let cwd = with_proc(|p| p.cwd.clone());
            let b = cwd.as_bytes();
            if (b.len() + 1) as u64 > a1 {
                return Err(34); // ERANGE
            }
            let out = ubuf_mut(a0, b.len() as u64 + 1)?;
            out[..b.len()].copy_from_slice(b);
            out[b.len()] = 0;
            Ok(b.len() as i64 + 1)
        })(),
        // readlink(path, buf, size), readlinkat(dirfd, path, buf, size): there are
        // no symbolic links; only /proc/self/exe exists (VICE finds its files with it).
        89 => readlink(AT_FDCWD, a0, a1, a2),
        267 => readlink(a0 as i64, a1, a2, a3),
        80 => ustr(a0).and_then(|p| resolve(AT_FDCWD, &p)).and_then(|p| {
            if fs::metadata(&p).map_err(errno)?.kind != fs::Kind::Dir {
                return Err(ENOTDIR);
            }
            with_proc(|pr| pr.cwd = p);
            Ok(0)
        }),
        72 => fd_get(a0).and_then(|fd| match a1 {
            0 | 1030 => with_proc(|p| fd_alloc(p, fd, a2 as usize)), // F_DUPFD(_CLOEXEC)
            1 | 2 => Ok(0),                                         // F_GETFD, F_SETFD
            4 => {
                // F_SETFL: only O_NONBLOCK means something (sockets).
                super::sock::set_nonblock(&fd, a2 & 0x800 != 0);
                Ok(0)
            }
            3 => {
                // (Don't hold the descriptor's lock while is_nonblock takes it.)
                let file_flags = match &*fd.lock() {
                    Fd::File { flags, .. } => Some((*flags & 0o3) as i64),
                    _ => None,
                };
                Ok(file_flags.unwrap_or_else(|| 2 | if super::sock::is_nonblock(&fd) { 0x800 } else { 0 }))
            }
            _ => Err(EINVAL),
        }),
        32 => fd_get(a0).and_then(|fd| with_proc(|p| fd_alloc(p, fd, 0))),
        33 | 292 => fd_get(a0).and_then(|fd| {
            if a1 as usize >= MAX_FDS {
                return Err(EBADF);
            }
            with_proc(|p| {
                if p.fds.len() <= a1 as usize {
                    p.fds.resize(a1 as usize + 1, None);
                }
                p.fds[a1 as usize] = Some(fd);
                Ok(a1 as i64)
            })
        }),
        16 => fd_get(a0).and_then(|fd| {
            // Sockets (FIONREAD, FIONBIO; review N2) lock the descriptor themselves.
            if matches!(&*fd.lock(), Fd::Tcp(_) | Fd::Udp(_)) {
                return super::sock::ioctl(&fd, a1, a2);
            }
            match (&*fd.lock(), a1) {
                (Fd::Dev(d), _) => super::dev::ioctl(*d, a1, a2),
                // TIOCGWINSZ on the console: 25 rows, 80 columns (so stdout is a tty).
                (Fd::Console(_), 0x5413) => put(a2, [25u16, 80, 0, 0]).map(|_| 0),
                (Fd::Console(_), _) => Err(EINVAL),
                _ => Err(ENOTTY),
            }
        }),
        12 => brk(a0),
        9 => mmap(a0, a1, a2, a3, a4 as i64, a5),
        11 => {
            if !a0.is_multiple_of(PAGE) || a0.checked_add(a1).is_none_or(|e| e > USER_TOP) {
                Err(EINVAL)
            } else {
                paging::unmap_user(a0, a1.div_ceil(PAGE));
                Ok(0)
            }
        }
        10 => {
            paging::protect_user(a0 & !(PAGE - 1), (a0 % PAGE + a1).div_ceil(PAGE), a2 & 2 != 0, a2 & 4 != 0);
            Ok(0)
        }
        25 => Err(ENOMEM), // mremap: musl falls back to allocate + copy
        28 => Ok(0),       // madvise
        60 | 231 => {
            entry::leave((a0 & 0xFF) as i64);
        }
        39 | 186 => Ok(1),
        110 => Ok(0),
        102 | 104 | 107 | 108 => Ok(0),
        63 => uname(a0),
        13 | 14 | 131 => {
            // Signals are not delivered: accept the setup, report empty old masks.
            if f.nr == 14 && a2 != 0 {
                let _ = put(a2, 0u64);
            }
            Ok(0)
        }
        218 => Ok(1),       // set_tid_address
        273 => Ok(0),       // set_robust_list
        334 => Err(ENOSYS), // rseq
        158 => match a0 {
            0x1002 => {
                // ARCH_SET_FS: the thread pointer (musl's TLS).
                // SAFETY: IA32_FS_BASE; a canonical user address is checked first.
                if a1 >= USER_TOP {
                    Err(EPERM)
                } else {
                    unsafe { x86_64::registers::model_specific::Msr::new(entry::IA32_FS_BASE).write(a1) };
                    with_proc(|p| p.fs_base = a1);
                    Ok(0)
                }
            }
            0x1003 => put(a1, with_proc(|p| p.fs_base)).map(|_| 0),
            _ => Err(EINVAL),
        },
        318 => ubuf_mut(a0, a1).map(|b| {
            random_fill(b);
            a1 as i64
        }),
        228 => clock_ns(a0).and_then(|ns| put(a1, [(ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i64]).map(|_| 0)),
        229 => {
            if a1 != 0 {
                let _ = put(a1, [0i64, 1000]);
            }
            clock_ns(a0).map(|_| 0)
        }
        96 => {
            let ns = clock_ns(0).unwrap_or(0);
            if a0 != 0 { put(a0, [(ns / 1_000_000_000) as i64, ((ns % 1_000_000_000) / 1000) as i64]).map(|_| 0) } else { Ok(0) }
        }
        201 => {
            let s = (clock_ns(0).unwrap_or(0) / 1_000_000_000) as i64;
            if a0 != 0 {
                let _ = put(a0, s);
            }
            Ok(s)
        }
        35 => read_timespec(a0).map(|d| {
            SLEEP_ASKED_NS.fetch_add(d, core::sync::atomic::Ordering::Relaxed);
            let start = time::fast_now_ns();
            sleep_until(time::now_ns() + d);
            fast_catch_up(start + d);
            0
        }),
        230 => (|| {
            let d = read_timespec(a2)?;
            let now = clock_ns(a0)?;
            let target = if a1 & 1 != 0 { d } else { now + d };
            sleep_until(time::now_ns() + target.saturating_sub(now));
            // The program measures with the fast clock: it must show the target too.
            while clock_ns(a0)? < target {
                crate::cpu::idle();
            }
            Ok(0)
        })(),
        24 => Ok(0),
        97 | 302 => {
            // getrlimit(resource, rlim) / prlimit64(pid, resource, new, old)
            let (res, out) = if f.nr == 97 { (a0, a1) } else { (a1, a3) };
            let v: [u64; 2] = match res {
                3 => [super::STACK_SIZE, super::STACK_SIZE],
                7 => [MAX_FDS as u64, MAX_FDS as u64],
                _ => [u64::MAX, u64::MAX],
            };
            if out != 0 { put(out, v).map(|_| 0) } else { Ok(0) }
        }
        95 => Ok(0o022),
        // Sockets (8b).
        41 => super::sock::socket(a0, a1),
        49 => super::sock::bind(a0, a1, a2),
        50 => super::sock::listen(a0, a1),
        43 => super::sock::accept(a0, a1, a2, 0),
        288 => super::sock::accept(a0, a1, a2, a3),
        42 => super::sock::connect(a0, a1, a2),
        44 => super::sock::sendto(a0, a1, a2, a3, a4, a5),
        46 => super::sock::sendmsg(a0, a1, a2),
        47 => super::sock::recvmsg(a0, a1, a2),
        45 => super::sock::recvfrom(a0, a1, a2, a3, a4, a5),
        48 => super::sock::shutdown(a0),
        51 => super::sock::sockname(a0, a1, a2, false),
        52 => super::sock::sockname(a0, a1, a2, true),
        54 => super::sock::setsockopt(a0, a1, a2, a3, a4),
        55 => super::sock::getsockopt(a0, a1, a2, a3, a4),
        7 => super::sock::poll(a0, a1, if (a2 as i64) < 0 { None } else { Some(a2) }),
        271 => (|| {
            let t = if a2 == 0 { None } else { Some(read_timespec(a2)? / 1_000_000) };
            super::sock::poll(a0, a1, t)
        })(),
        23 => (|| {
            let t = if a4 == 0 { None } else {
                let tv: [i64; 2] = get(a4)?;
                Some((tv[0].max(0) as u64) * 1000 + (tv[1].max(0) as u64) / 1000)
            };
            super::sock::select(a0, a1, a2, a3, t)
        })(),
        270 => (|| {
            let t = if a4 == 0 { None } else { Some(read_timespec(a4)? / 1_000_000) };
            super::sock::select(a0, a1, a2, a3, t)
        })(),
        202 => match a1 & 0x7F {
            // futex: one thread, so a wait could only wait forever.
            0 => Err(EAGAIN),
            1 => Ok(0),
            _ => Err(ENOSYS),
        },
        n => {
            if UNKNOWN.lock().insert(n) {
                kprintln!("user: system call {n} not implemented (ENOSYS)");
            }
            Err(ENOSYS)
        }
    };
    match r {
        Ok(v) => v,
        Err(e) => -e,
    }
}
