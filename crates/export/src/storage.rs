use std::io::{self, Seek, Write};

/// Where the files of an export are kept.
pub trait Storage {
    /// A file being written. Writes are buffered before they reach it.
    type File: Write + Seek;

    /// Creates an empty file, replacing any earlier one of this name.
    ///
    /// # Errors
    ///
    /// When the file cannot be created.
    fn create(&mut self, name: &str) -> io::Result<Self::File>;
}
