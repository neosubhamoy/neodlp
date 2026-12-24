//! The log file: `NeoDLP.log` in the app's log folder. It is replaced once it gets too big.

use crate::paths::APP_NAME;
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use time::macros::format_description;
use time::UtcDateTime;

const MAX_BYTES: u64 = 5 * 1024 * 1024;

/// Sends the `log` macros to the log file and the terminal. Call once, early. Without a usable log
/// folder only the terminal is left, which is no reason not to start.
pub fn init(log_dir: &Path) {
    let file = LogFile::open(&log_dir.join(format!("{APP_NAME}.log")), MAX_BYTES);
    let problem = file.as_ref().err().map(ToString::to_string);
    if log::set_boxed_logger(Box::new(Logger(file.ok().map(Mutex::new)))).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
    if let Some(e) = problem {
        log::warn!("Not writing a log file in {}: {e}", log_dir.display());
    }
}

struct Logger(Option<Mutex<LogFile>>);

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        is_wanted(metadata.target(), metadata.level())
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format_line(UtcDateTime::now(), record.target(), record.level(), &record.args().to_string());
        // Not `print!`, which panics when nobody reads the output any more.
        let _ = io::stdout().write_all(line.as_bytes());
        if let Some(file) = &self.0 {
            let _ = file.lock().unwrap_or_else(|e| e.into_inner()).write(&line);
        }
    }

    fn flush(&self) {}
}

/// Libraries describe their inner workings at the info level; only their problems matter here.
fn is_wanted(target: &str, level: Level) -> bool {
    level <= if target.starts_with("neodlp") { Level::Info } else { Level::Warn }
}

fn format_line(now: UtcDateTime, target: &str, level: Level, message: &str) -> String {
    let format = format_description!("[[[year]-[month]-[day]][[[hour]:[minute]:[second]]");
    let time = now.format(format).unwrap_or_default();
    format!("{time}[{target}][{level}] {message}\n")
}

struct LogFile {
    path: PathBuf,
    max_bytes: u64,
    file: File,
    size: u64,
}

impl LogFile {
    fn open(path: &Path, max_bytes: u64) -> io::Result<Self> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let size = file.metadata()?.len();
        let mut log = Self { path: path.into(), max_bytes, file, size };
        if log.size >= max_bytes {
            log.restart()?;
        }
        Ok(log)
    }

    fn restart(&mut self) -> io::Result<()> {
        // Windows can't shorten a file through a handle opened for appending.
        File::create(&self.path)?;
        self.size = 0;
        Ok(())
    }

    fn write(&mut self, line: &str) -> io::Result<()> {
        if self.size > 0 && self.size + line.len() as u64 > self.max_bytes {
            self.restart()?;
        }
        self.file.write_all(line.as_bytes())?;
        self.size += line.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::utc_datetime;

    #[test]
    fn lines_look_like_the_ones_earlier_versions_wrote() {
        let line = format_line(utc_datetime!(2026-12-04 08:06:01.5), "neodlp_core::app", Level::Info, "NEODLP: hi");
        assert_eq!(line, "[2026-12-04][08:06:01][neodlp_core::app][INFO] NEODLP: hi\n");
    }

    #[test]
    fn other_crates_only_report_problems() {
        assert!(is_wanted("neodlp_core::downloader", Level::Info));
        assert!(is_wanted("neodlp", Level::Info));
        assert!(!is_wanted("neodlp_core", Level::Debug));
        assert!(!is_wanted("zbus::connection", Level::Info));
        assert!(is_wanted("zbus::connection", Level::Warn));
    }

    #[test]
    fn a_full_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs/NeoDLP.log");
        let read = || std::fs::read_to_string(&path).unwrap();
        let mut log = LogFile::open(&path, 10).unwrap();
        log.write("12345").unwrap();
        log.write("67890").unwrap();
        assert_eq!(read(), "1234567890");
        log.write("next").unwrap();
        assert_eq!(read(), "next");
        // Longer than the limit on its own: written anyway, not lost.
        log.write("a very long line").unwrap();
        assert_eq!(read(), "a very long line");
        drop(log);
        LogFile::open(&path, 100).unwrap().write("!").unwrap();
        assert_eq!(read(), "a very long line!", "reopening appends");
        LogFile::open(&path, 10).unwrap();
        assert_eq!(read(), "", "a file that is already full is replaced");
    }
}
