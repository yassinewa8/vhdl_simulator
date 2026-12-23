//! A temporary folder for one simulation, deleted when it's over.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Numbers the folders made by this program.
static NEXT_NUMBER: AtomicU32 = AtomicU32::new(0);

/// A folder nobody else uses. Dropping this deletes it with its contents.
pub(crate) struct RunTempDir {
    path: PathBuf,
}

impl RunTempDir {
    /// Makes a new folder inside the system's temporary folder.
    pub fn create() -> std::io::Result<RunTempDir> {
        loop {
            let number = NEXT_NUMBER.fetch_add(1, Ordering::Relaxed);
            let name = format!("nvc-studio-run-{}-{number}", std::process::id());
            let path = std::env::temp_dir().join(name);
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(RunTempDir { path }),
                // Left behind by an earlier program with the same process
                // id that was killed: try the next number.
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The variables that make a program use this folder: Windows looks at
    /// `TMP` then `TEMP`, Linux at `TMPDIR`.
    pub fn env(&self) -> Vec<(String, OsString)> {
        ["TMP", "TEMP", "TMPDIR"]
            .into_iter()
            .map(|name| (name.to_string(), self.path().as_os_str().to_owned()))
            .collect()
    }
}

impl Drop for RunTempDir {
    fn drop(&mut self) {
        // Nothing useful to do if it fails; it's in the temporary folder.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_folder_is_separate_and_deleted_afterwards() {
        let first = RunTempDir::create().unwrap();
        let second = RunTempDir::create().unwrap();
        assert_ne!(first.path(), second.path());
        assert!(first.path().is_dir() && second.path().is_dir());

        let path = first.path().to_path_buf();
        std::fs::write(path.join("scratch.tmp"), "left behind by nvc").unwrap();
        drop(first);
        assert!(!path.exists());
        assert!(second.path().is_dir(), "the other run's folder stays");
    }
}
