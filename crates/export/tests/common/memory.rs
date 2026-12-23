use std::{
    collections::BTreeMap,
    io::{self, Cursor, Seek, SeekFrom, Write},
    sync::{Arc, Mutex, MutexGuard},
};

use soundscape_export::Storage;

/// Keeps files in memory.
#[derive(Default)]
pub(crate) struct Memory(BTreeMap<String, MemoryFile>);

#[derive(Default, Clone)]
pub(crate) struct MemoryFile(Arc<Mutex<Cursor<Vec<u8>>>>);

impl MemoryFile {
    fn lock(&self) -> MutexGuard<'_, Cursor<Vec<u8>>> {
        self.0.lock().expect("no writer panicked")
    }
}

impl Memory {
    /// The names of all files, in alphabetical order.
    pub(crate) fn names(&self) -> Vec<&str> {
        self.0.keys().map(String::as_str).collect()
    }

    /// The contents of a file.
    pub(crate) fn file(&self, name: &str) -> Vec<u8> {
        self.0[name].lock().get_ref().clone()
    }
}

impl Storage for Memory {
    type File = MemoryFile;

    fn create(&mut self, name: &str) -> io::Result<MemoryFile> {
        let file = MemoryFile::default();
        self.0.insert(name.into(), file.clone());
        Ok(file)
    }
}

impl Write for MemoryFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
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
