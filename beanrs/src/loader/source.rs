//! `Source`: the only place where beanrs reads anything.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// Where journal files come from.
///
/// beanrs ships a disk source and a memory source; implement this trait to
/// read journals from anywhere else (an archive, a database, a network).
pub trait Source {
    /// The text of the file at `path`.
    fn read(&self, path: &Path) -> io::Result<String>;

    /// The entries of the directory at `path`, as full paths.
    fn list(&self, path: &Path) -> io::Result<Vec<PathBuf>>;
}

/// Reads files from the local file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct DiskSource;

impl Source for DiskSource {
    fn read(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn list(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        std::fs::read_dir(path)?
            .map(|entry| entry.map(|e| e.path()))
            .collect()
    }
}

/// Files kept in memory, keyed by path. Useful for tests and for journals
/// that do not live on disk.
#[derive(Debug, Clone, Default)]
pub struct MemorySource {
    files: BTreeMap<PathBuf, String>,
}

impl MemorySource {
    /// An empty source.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a file and returns the source, for chaining.
    pub fn with(mut self, path: impl Into<PathBuf>, text: impl Into<String>) -> Self {
        self.files.insert(path.into(), text.into());
        self
    }
}

impl Source for MemorySource {
    fn read(&self, path: &Path) -> io::Result<String> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.display().to_string()))
    }

    fn list(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        let children = self.files.keys().filter_map(|file| {
            let rest = file.strip_prefix(path).ok()?;
            let first = rest.components().next()?;
            Some(path.join(first))
        });
        let mut out: Vec<PathBuf> = children.collect();
        out.dedup();
        Ok(out)
    }
}
