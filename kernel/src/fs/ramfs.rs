//! Read-only filesystem over a ustar archive in memory (the ramdisk, Phase 4a).
//! File contents are borrowed from the archive (zero copy): the Limine module
//! lives in "executable and modules" memory, which is never reclaimed.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use super::{DirEntry, Error, File, FileSystem, Kind, Metadata, OpenMode, Result};

enum Node {
    File(&'static [u8]),
    Dir,
}

pub struct RamFs {
    /// Normalized path → node; "" is the root. Parent directories always exist.
    nodes: BTreeMap<String, Node>,
}

impl RamFs {
    pub fn from_ustar(archive: &'static [u8]) -> core::result::Result<RamFs, ustar::Error> {
        let mut nodes = BTreeMap::new();
        nodes.insert(String::new(), Node::Dir);
        for e in ustar::parse(archive)? {
            // Implicit parent directories (archives needn't list them).
            let mut p = e.path.as_str();
            while let Some((parent, _)) = p.rsplit_once('/') {
                nodes.entry(String::from(parent)).or_insert(Node::Dir);
                p = parent;
            }
            if e.path.is_empty() {
                continue;
            }
            let node = match e.kind {
                ustar::Kind::File => Node::File(e.data),
                ustar::Kind::Dir => Node::Dir,
            };
            // A later entry with the same name wins (tar semantics).
            nodes.insert(e.path, node);
        }
        Ok(RamFs { nodes })
    }

    pub fn file_count(&self) -> usize {
        self.nodes.values().filter(|n| matches!(n, Node::File(_))).count()
    }

    pub fn total_bytes(&self) -> u64 {
        self.nodes.values().map(|n| if let Node::File(d) = n { d.len() as u64 } else { 0 }).sum()
    }
}

struct RamFile {
    data: &'static [u8],
}

impl File for RamFile {
    fn size(&self) -> u64 {
        self.data.len() as u64
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        let Ok(off) = usize::try_from(offset) else { return Ok(0) };
        if off >= self.data.len() {
            return Ok(0);
        }
        let n = buf.len().min(self.data.len() - off);
        buf[..n].copy_from_slice(&self.data[off..off + n]);
        Ok(n)
    }
}

impl FileSystem for RamFs {
    fn kind(&self) -> &'static str {
        "ramfs"
    }

    fn metadata(&self, path: &str) -> Result<Metadata> {
        match self.nodes.get(path) {
            Some(Node::File(d)) => Ok(Metadata { kind: Kind::File, size: d.len() as u64 }),
            Some(Node::Dir) => Ok(Metadata { kind: Kind::Dir, size: 0 }),
            None => Err(Error::NotFound),
        }
    }

    fn read_dir(&self, path: &str) -> Result<Vec<DirEntry>> {
        match self.nodes.get(path) {
            None => return Err(Error::NotFound),
            Some(Node::File(_)) => return Err(Error::NotADirectory),
            Some(Node::Dir) => {}
        }
        let prefix = if path.is_empty() { String::new() } else { alloc::format!("{path}/") };
        let mut v = Vec::new();
        for (k, n) in self.nodes.range(prefix.clone()..) {
            if !k.starts_with(prefix.as_str()) {
                break;
            }
            let rest = &k[prefix.len()..];
            if rest.is_empty() || rest.contains('/') {
                continue;
            }
            let (kind, size) = match n {
                Node::File(d) => (Kind::File, d.len() as u64),
                Node::Dir => (Kind::Dir, 0),
            };
            v.push(DirEntry { name: String::from(rest), kind, size });
        }
        Ok(v)
    }

    fn open(&self, path: &str, mode: OpenMode) -> Result<Box<dyn File>> {
        let node = self.nodes.get(path);
        if let OpenMode::Write { create, .. } = mode {
            // Same answers a writable filesystem would give, then "read-only".
            return Err(match node {
                Some(Node::Dir) => Error::IsADirectory,
                None if !create => Error::NotFound,
                _ => Error::ReadOnly,
            });
        }
        match node {
            Some(Node::File(d)) => Ok(Box::new(RamFile { data: d })),
            Some(Node::Dir) => Err(Error::IsADirectory),
            None => Err(Error::NotFound),
        }
    }
}
