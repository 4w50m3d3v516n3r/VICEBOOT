//! A writable filesystem in RAM (Phase 9): `/tmp` always, and `/config`,
//! `/disks`, `/logs` when there is no writable boot partition (booted from an
//! ISO), so VICE can still write its settings and log. Nothing survives a reset.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;

use spin::Mutex;

use super::{DirEntry, Error, File, FileSystem, Kind, Metadata, OpenMode, Result};

type Data = Arc<Mutex<Vec<u8>>>;

enum Node {
    File(Data),
    Dir(BTreeMap<String, Node>),
}

pub struct MemFs {
    root: Mutex<Node>,
    /// Upper bound for all file contents together.
    limit: usize,
}

impl MemFs {
    pub fn new(limit: usize) -> MemFs {
        MemFs { root: Mutex::new(Node::Dir(BTreeMap::new())), limit }
    }
}

fn split(path: &str) -> Vec<&str> {
    if path.is_empty() { Vec::new() } else { path.split('/').collect() }
}

fn lookup<'a>(root: &'a Node, path: &str) -> Result<&'a Node> {
    let mut n = root;
    for p in split(path) {
        match n {
            Node::Dir(m) => n = m.get(p).ok_or(Error::NotFound)?,
            Node::File(_) => return Err(Error::NotADirectory),
        }
    }
    Ok(n)
}

/// The directory that holds `path`'s last component, and that component.
fn parent_mut<'a, 'p>(root: &'a mut Node, path: &'p str) -> Result<(&'a mut BTreeMap<String, Node>, &'p str)> {
    let mut parts = split(path);
    let name = parts.pop().ok_or(Error::InvalidPath)?;
    let mut n = root;
    for p in parts {
        match n {
            Node::Dir(m) => n = m.get_mut(p).ok_or(Error::NotFound)?,
            Node::File(_) => return Err(Error::NotADirectory),
        }
    }
    match n {
        Node::Dir(m) => Ok((m, name)),
        Node::File(_) => Err(Error::NotADirectory),
    }
}

fn used(n: &Node) -> usize {
    match n {
        Node::File(d) => d.lock().len(),
        Node::Dir(m) => m.values().map(used).sum(),
    }
}

struct MemFile {
    data: Data,
    fs_limit: usize,
    /// Bytes used by all files when the file was opened, without this one (approximate quota).
    others: usize,
}

impl File for MemFile {
    fn size(&self) -> u64 {
        self.data.lock().len() as u64
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        let d = self.data.lock();
        let off = (offset as usize).min(d.len());
        let n = buf.len().min(d.len() - off);
        buf[..n].copy_from_slice(&d[off..off + n]);
        Ok(n)
    }
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<usize> {
        let mut d = self.data.lock();
        let end = offset as usize + buf.len();
        if end > d.len() {
            if self.others + end > self.fs_limit {
                return Err(Error::NoSpace);
            }
            d.resize(end, 0);
        }
        d[offset as usize..end].copy_from_slice(buf);
        Ok(buf.len())
    }
    fn set_len(&mut self, len: u64) -> Result<()> {
        if self.others + len as usize > self.fs_limit {
            return Err(Error::NoSpace);
        }
        self.data.lock().resize(len as usize, 0);
        Ok(())
    }
}

impl FileSystem for MemFs {
    fn kind(&self) -> &'static str {
        "memfs"
    }
    fn metadata(&self, path: &str) -> Result<Metadata> {
        let root = self.root.lock();
        Ok(match lookup(&root, path)? {
            Node::File(d) => Metadata { kind: Kind::File, size: d.lock().len() as u64 },
            Node::Dir(_) => Metadata { kind: Kind::Dir, size: 0 },
        })
    }
    fn read_dir(&self, path: &str) -> Result<Vec<DirEntry>> {
        let root = self.root.lock();
        match lookup(&root, path)? {
            Node::Dir(m) => Ok(m
                .iter()
                .map(|(k, n)| match n {
                    Node::File(d) => DirEntry { name: k.clone(), kind: Kind::File, size: d.lock().len() as u64 },
                    Node::Dir(_) => DirEntry { name: k.clone(), kind: Kind::Dir, size: 0 },
                })
                .collect()),
            Node::File(_) => Err(Error::NotADirectory),
        }
    }
    fn open(&self, path: &str, mode: OpenMode) -> Result<Box<dyn File>> {
        let mut root = self.root.lock();
        let total = used(&root);
        let data = match mode {
            OpenMode::Read => match lookup(&root, path)? {
                Node::File(d) => d.clone(),
                Node::Dir(_) => return Err(Error::IsADirectory),
            },
            OpenMode::Write { create, truncate } => {
                let (dir, name) = parent_mut(&mut root, path)?;
                match dir.get(name) {
                    Some(Node::Dir(_)) => return Err(Error::IsADirectory),
                    Some(Node::File(d)) => {
                        if truncate {
                            d.lock().clear();
                        }
                        d.clone()
                    }
                    None if create => {
                        let d: Data = Arc::new(Mutex::new(Vec::new()));
                        dir.insert(name.to_string(), Node::File(d.clone()));
                        d
                    }
                    None => return Err(Error::NotFound),
                }
            }
        };
        let others = total - data.lock().len();
        Ok(Box::new(MemFile { data, fs_limit: self.limit, others }))
    }
    fn create_dir(&self, path: &str) -> Result<()> {
        let mut root = self.root.lock();
        let (dir, name) = parent_mut(&mut root, path)?;
        if dir.contains_key(name) {
            return Err(Error::AlreadyExists);
        }
        dir.insert(name.to_string(), Node::Dir(BTreeMap::new()));
        Ok(())
    }
    fn remove(&self, path: &str) -> Result<()> {
        let mut root = self.root.lock();
        let (dir, name) = parent_mut(&mut root, path)?;
        match dir.get(name) {
            None => Err(Error::NotFound),
            Some(Node::Dir(m)) if !m.is_empty() => Err(Error::NotEmpty),
            Some(_) => {
                dir.remove(name);
                Ok(())
            }
        }
    }
    fn rename(&self, from: &str, to: &str) -> Result<()> {
        if from == to {
            return Ok(());
        }
        if to.starts_with(from) && to.as_bytes().get(from.len()) == Some(&b'/') {
            return Err(Error::InvalidPath); // into itself
        }
        let mut root = self.root.lock();
        // The target must be absent or a file (replaced), and its directory must exist.
        {
            let (dir, name) = parent_mut(&mut root, to)?;
            if let Some(Node::Dir(_)) = dir.get(name) {
                return Err(Error::IsADirectory);
            }
        }
        let node = {
            let (dir, name) = parent_mut(&mut root, from)?;
            dir.remove(name).ok_or(Error::NotFound)?
        };
        let (dir, name) = parent_mut(&mut root, to)?;
        dir.insert(name.to_string(), node);
        Ok(())
    }
    fn read_only(&self) -> bool {
        false
    }
}
