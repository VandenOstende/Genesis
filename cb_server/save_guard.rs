//! Save directory guard. SPDX-License-Identifier: AGPL-3.0-only
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const LOCK: &str = "__cb_lock";
const DIRTY: &str = "__cb_unclean";
const VERSION: &str = "__cb_version.txt";

pub struct SaveGuard {
    folder: PathBuf,
    // Keep the OS handle alive until all mapped state has been dropped.
    _lock: File,
    pub exists: bool,
}

impl SaveGuard {
    pub fn acquire(folder: &Path, version: &str) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let folder = fs::canonicalize(folder)?;
        let lock = exclusive_file(&folder.join(LOCK)).map_err(|e| {
            io::Error::new(e.kind(), format!("Cannot lock city directory (already open or inaccessible): {}", e))
        })?;
        if folder.join(DIRTY).exists() {
            return Err(io::Error::new(io::ErrorKind::InvalidData,
                "This city did not shut down cleanly. Keep it unchanged and restore a verified backup before continuing."));
        }
        let exists = match fs::read_to_string(folder.join(VERSION)) {
            Ok(saved) if saved.trim() == version.trim() => true,
            Ok(_) => return Err(io::Error::new(io::ErrorKind::InvalidData,
                "Save version differs from this build. Use the matching version or migrate a backup first.")),
            Err(ref e) if e.kind() == io::ErrorKind::NotFound => {
                for entry in fs::read_dir(&folder)? {
                    if entry?.file_name() != LOCK {
                        return Err(io::Error::new(io::ErrorKind::InvalidData,
                            "Nonempty city directory has no valid version marker; refusing to overwrite it."));
                    }
                }
                false
            }
            Err(e) => return Err(e),
        };
        let mut marker = OpenOptions::new().write(true).create_new(true).open(folder.join(DIRTY))?;
        marker.write_all(b"Citybound simulation open; remove only by verified clean shutdown.\n")?;
        marker.sync_all()?;
        Ok(Self { folder, _lock: lock, exists })
    }

    pub fn initialized(&self, version: &str) -> io::Result<()> {
        if !self.exists {
            let mut file = OpenOptions::new().write(true).create_new(true).open(self.folder.join(VERSION))?;
            file.write_all(version.as_bytes())?;
            file.sync_all()?;
        }
        Ok(())
    }

    pub fn finish(self) -> io::Result<()> {
        // Called only AFTER all mapped actor state is dropped/flushed.
        fs::remove_file(self.folder.join(DIRTY))
    }
}

#[cfg(windows)]
fn exclusive_file(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    OpenOptions::new().read(true).write(true).create(true).share_mode(0).open(path)
}

#[cfg(unix)]
fn exclusive_file(path: &Path) -> io::Result<File> {
    use std::os::unix::io::AsRawFd;
    extern "C" { fn flock(fd: i32, operation: i32) -> i32; }
    // LOCK_EX | LOCK_NB, on Linux/macOS/BSD. OS unlocks on last close.
    let file = OpenOptions::new().read(true).write(true).create(true).open(path)?;
    if unsafe { flock(file.as_raw_fd(), 2 | 4) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("citybound-guard-{}-{}-{:?}", std::process::id(), name, std::thread::current().id()));
        fs::create_dir_all(&path).unwrap();
        path
    }
    #[test] fn lock_rejects_duplicate_and_reopens_cleanly() {
        let p = folder("lock");
        let g = SaveGuard::acquire(&p, "test").unwrap();
        assert!(!g.exists);
        assert!(SaveGuard::acquire(&p, "test").is_err());
        g.initialized("test").unwrap();
        g.finish().unwrap();
        let g2 = SaveGuard::acquire(&p, "test").unwrap();
        assert!(g2.exists);
        g2.finish().unwrap();
    }
    #[test] fn dirty_marker_survives_abandoned_guard() {
        let p = folder("dirty");
        let g = SaveGuard::acquire(&p, "test").unwrap();
        g.initialized("test").unwrap();
        drop(g);
        assert!(SaveGuard::acquire(&p, "test").is_err());
        assert!(p.join(DIRTY).exists());
    }
    #[test] fn version_mismatch_is_not_rewritten() {
        let p = folder("version");
        fs::write(p.join(VERSION), "old").unwrap();
        assert!(SaveGuard::acquire(&p, "new").is_err());
        assert_eq!(fs::read_to_string(p.join(VERSION)).unwrap(), "old");
        assert!(!p.join(DIRTY).exists());
    }
    #[test] fn nonempty_unversioned_folder_is_preserved() {
        let p = folder("partial");
        fs::write(p.join("existing-data"), "keep").unwrap();
        assert!(SaveGuard::acquire(&p, "test").is_err());
        assert_eq!(fs::read_to_string(p.join("existing-data")).unwrap(), "keep");
        assert!(!p.join(VERSION).exists());
    }
}
