//! The log of the program, to the standard error stream used by the console orders and under the file log.

use std::io::Write;

use spectrifex_domain::log::{set_sink, Level, LogSink};

pub(crate) struct Stderr;

impl LogSink for Stderr {
    fn write(&self, level: Level, message: &str) {
        let _ = writeln!(std::io::stderr(), "{:<5} {message}", level.label());
    }
}

/// Sends the log to the standard error stream.
pub fn install_stderr_log() {
    set_sink(Box::new(Stderr));
}
