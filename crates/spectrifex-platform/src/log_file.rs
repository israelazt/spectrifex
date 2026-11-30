//! The log of the program: a file in its data folder that starts over when it
//! gets big, keeping one old copy, mirrored to the standard error stream.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use spectrifex_domain::log::{set_sink, Level, LogSink};

use crate::log_console::Stderr;

const FILE: &str = "spectrifex.log";
const OLD_FILE: &str = "spectrifex.old.log";
const MAX_BYTES: u64 = 1024 * 1024;

struct LogFile {
    folder: PathBuf,
    limit: u64,
    /// `None` until the first line, or when the file cannot be written.
    open: Mutex<Option<(File, u64)>>,
}

impl LogFile {
    fn new(folder: &Path, limit: u64) -> Self {
        Self {
            folder: folder.to_path_buf(),
            limit,
            open: Mutex::new(None),
        }
    }

    fn append(&self, line: &str) -> std::io::Result<()> {
        // A thread that panicked while logging leaves the file usable.
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if open.as_ref().is_some_and(|(_, size)| *size >= self.limit) {
            *open = None;
            fs::rename(self.folder.join(FILE), self.folder.join(OLD_FILE))?;
        }
        if open.is_none() {
            fs::create_dir_all(&self.folder)?;
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.folder.join(FILE))?;
            let size = file.metadata()?.len();
            *open = Some((file, size));
        }
        if let Some((file, size)) = open.as_mut() {
            writeln!(file, "{line}")?;
            *size += line.len() as u64 + 1;
        }
        Ok(())
    }
}

impl LogSink for LogFile {
    fn write(&self, level: Level, message: &str) {
        Stderr.write(level, message);
        // A log that cannot be written has nowhere to say so but the console.
        let _ = self.append(&format!("{:<5} {message}", level.label()));
    }
}

/// Sends the log to a file in `folder`, and to the standard error stream.
pub fn install_file_log(folder: &Path) {
    set_sink(Box::new(LogFile::new(folder, MAX_BYTES)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::TestFolder;

    #[test]
    fn a_full_log_starts_over_and_keeps_one_old_copy() {
        let folder = TestFolder::new("log");
        let log = LogFile::new(folder.path(), 20);
        for line in ["first line, long enough", "second", "third"] {
            log.append(line).unwrap();
        }
        let read = |name| fs::read_to_string(folder.path().join(name)).unwrap();
        assert_eq!(read(OLD_FILE), "first line, long enough\n");
        assert_eq!(read(FILE), "second\nthird\n");
    }
}
