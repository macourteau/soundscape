use std::{
    collections::BTreeMap,
    io::{self, Cursor, Seek, SeekFrom, Write},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

use soundscape_export::Storage;

/// Keeps files in memory. A clone holds the same files.
#[derive(Default, Clone)]
pub(crate) struct Memory {
    files: Arc<Mutex<BTreeMap<String, MemoryFile>>>,
    is_full: Arc<AtomicBool>,
}

#[derive(Default, Clone)]
pub(crate) struct MemoryFile {
    contents: Arc<Mutex<Cursor<Vec<u8>>>>,
    is_full: Arc<AtomicBool>,
}

impl MemoryFile {
    fn lock(&self) -> MutexGuard<'_, Cursor<Vec<u8>>> {
        self.contents.lock().expect("no writer panicked")
    }
}

impl Memory {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, MemoryFile>> {
        self.files.lock().expect("no writer panicked")
    }

    /// The names of all files, in alphabetical order.
    pub(crate) fn names(&self) -> Vec<String> {
        self.lock().keys().cloned().collect()
    }

    /// The contents of a file.
    pub(crate) fn file(&self, name: &str) -> Vec<u8> {
        self.lock()[name].lock().get_ref().clone()
    }

    /// From now on, nothing can be written.
    #[allow(dead_code, reason = "only the tests inside the crate need it")]
    pub(crate) fn fill_up(&self) {
        self.is_full.store(true, Ordering::Relaxed);
    }
}

impl Storage for Memory {
    type File = MemoryFile;

    fn create(&mut self, name: &str) -> io::Result<MemoryFile> {
        let file = MemoryFile {
            is_full: self.is_full.clone(),
            ..MemoryFile::default()
        };
        self.lock().insert(name.into(), file.clone());
        Ok(file)
    }
}

impl Write for MemoryFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.is_full.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.lock().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for MemoryFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.lock().seek(to)
    }
}
