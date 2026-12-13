//! Recoverable ownership of ProxiFyre's fixed configuration filename.
//! Originals and concurrent edits are retained as private, byte-for-byte backups.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const CONFIG: &str = "app-config.json";
const JOURNAL: &str = "routelab-config-lease.json";
const BACKUPS: &str = "routelab-backups";
const LIMIT: u64 = 16 * 1024 * 1024;
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > limit {
        return Err("File cấu hình/khôi phục không phải file thường hoặc quá lớn".into());
    }
    fs::read(path).map_err(|e| e.to_string())
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())
}
fn backup_name() -> String {
    format!("app-config-{}.json", Uuid::new_v4())
}
#[derive(Serialize, Deserialize)]
struct Journal {
    backup: Option<String>,
    original_hash: Option<String>,
    generated_hash: String,
}
impl Journal {
    fn backup_path(&self, root: &Path) -> Result<Option<PathBuf>, String> {
        self.backup
            .as_ref()
            .map(|name| {
                let uuid = name
                    .strip_prefix("app-config-")
                    .and_then(|s| s.strip_suffix(".json"))
                    .and_then(|s| Uuid::parse_str(s).ok());
                if uuid.is_none() || name.contains(['/', '\\']) {
                    return Err("Tên bản sao lưu trong nhật ký không hợp lệ".into());
                }
                Ok(root.join(BACKUPS).join(name))
            })
            .transpose()
    }
}
pub struct ConfigLease {
    root: PathBuf,
    _lock: File,
    finished: bool,
}
impl ConfigLease {
    fn lock(root: &Path) -> Result<File, String> {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        options.open(root.join("routelab-engine.lock")).map_err(|e| format!("Engine đang được một phiên RouteLab khác sử dụng hoặc thư mục không ghi được: {e}"))
    }
    pub fn recover(root: &Path) -> Result<(), String> {
        Self::recover_with(root, || Ok(()))
    }
    pub fn recover_with(
        root: &Path,
        cleanup: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let _lock = Self::lock(root)?;
        Self::restore(root)?;
        cleanup()
    }
    pub fn acquire(root: &Path, generated: &[u8]) -> Result<Self, String> {
        let lock = Self::lock(root)?;
        Self::restore(root)?;
        let directory = root.join(BACKUPS);
        fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        if fs::symlink_metadata(&directory)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_symlink()
        {
            return Err("Thư mục sao lưu không được là liên kết".into());
        }
        let path = root.join(CONFIG);
        let original = match fs::symlink_metadata(&path) {
            Ok(_) => Some(read(&path, LIMIT)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let journal = Journal {
            backup: original.as_ref().map(|_| backup_name()),
            original_hash: original.as_ref().map(|bytes| hash(bytes)),
            generated_hash: hash(generated),
        };
        // Journal first, so a crash on either side of the rename can be recovered.
        let staged = directory.join(format!("lease-{}.tmp", Uuid::new_v4()));
        let bytes = serde_json::to_vec(&journal).map_err(|e| e.to_string())?;
        if let Err(error) = write_new(&staged, &bytes)
            .and_then(|()| fs::rename(&staged, root.join(JOURNAL)).map_err(|e| e.to_string()))
        {
            let _ = fs::remove_file(&staged);
            return Err(error);
        }
        let mut lease = Self {
            root: root.into(),
            _lock: lock,
            finished: false,
        };
        let result = (|| {
            if let Some(backup) = journal.backup_path(root)? {
                fs::rename(&path, backup).map_err(|e| e.to_string())?;
            }
            write_new(&path, generated)
        })();
        if let Err(error) = result {
            return Err(match lease.finish() {
                Ok(()) => error,
                Err(recovery) => format!("{error}. Khôi phục chưa hoàn tất: {recovery}"),
            });
        }
        Ok(lease)
    }
    fn restore(root: &Path) -> Result<(), String> {
        let journal_path = root.join(JOURNAL);
        if !journal_path.try_exists().map_err(|e| e.to_string())? {
            return Ok(());
        }
        let journal: Journal = serde_json::from_slice(&read(&journal_path, 16384)?)
            .map_err(|e| format!("Nhật ký khôi phục không hợp lệ: {e}"))?;
        let path = root.join(CONFIG);
        let original = if let Some(backup) = journal.backup_path(root)? {
            if !backup.try_exists().map_err(|e| e.to_string())? {
                // Crash before the original was moved to its backup.
                if path.is_file()
                    && journal.original_hash.as_ref().is_some_and(|expected| {
                        read(&path, LIMIT).is_ok_and(|bytes| hash(&bytes) == *expected)
                    })
                {
                    return fs::remove_file(journal_path).map_err(|e| e.to_string());
                }
                return Err(
                    "Chưa tìm thấy bản sao lưu để khôi phục cấu hình; giữ nguyên các file hiện tại"
                        .into(),
                );
            }
            let bytes = read(&backup, LIMIT)?;
            if journal.original_hash.as_ref() != Some(&hash(&bytes)) {
                return Err("Bản sao lưu đã thay đổi; giữ nguyên file để bảo toàn dữ liệu".into());
            }
            Some(bytes)
        } else {
            None
        };
        if path.try_exists().map_err(|e| e.to_string())? {
            let bytes = read(&path, LIMIT)?;
            if hash(&bytes) == journal.generated_hash {
                fs::remove_file(&path).map_err(|e| e.to_string())?;
            } else if original.as_ref().is_some_and(|original| *original == bytes) {
                // A prior recovery completed the copy but not journal cleanup.
                return fs::remove_file(journal_path).map_err(|e| e.to_string());
            } else {
                fs::create_dir_all(root.join(BACKUPS)).map_err(|e| e.to_string())?;
                fs::rename(&path, root.join(BACKUPS).join(backup_name()))
                    .map_err(|e| e.to_string())?;
            }
        }
        if let Some(bytes) = original {
            // Write to a unique file and promote only after sync, never leave a
            // partially restored original across a process crash.
            let temporary = root.join(BACKUPS).join(backup_name());
            write_new(&temporary, &bytes)?;
            fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
        }
        fs::remove_file(journal_path).map_err(|e| e.to_string())
    }
    pub fn finish(&mut self) -> Result<(), String> {
        if !self.finished {
            Self::restore(&self.root)?;
            self.finished = true;
        }
        Ok(())
    }
}
impl Drop for ConfigLease {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("routelab-config-test-{}", Uuid::new_v4()));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn existing_configuration_is_backed_up_and_restored_byte_for_byte() {
        let f = Folder::new();
        let original = b"{\r\n  \"secret\": \"fixture\"\r\n}\r\n";
        fs::write(f.0.join(CONFIG), original).unwrap();
        let mut lease = ConfigLease::acquire(&f.0, b"generated").unwrap();
        assert_eq!(fs::read(f.0.join(CONFIG)).unwrap(), b"generated");
        assert_eq!(fs::read_dir(f.0.join(BACKUPS)).unwrap().count(), 1);
        #[cfg(windows)]
        assert!(ConfigLease::acquire(&f.0, b"second session").is_err());
        lease.finish().unwrap();
        assert_eq!(fs::read(f.0.join(CONFIG)).unwrap(), original);
        assert!(!f.0.join(JOURNAL).exists());
    }
    #[test]
    fn edits_made_while_routing_are_also_preserved() {
        let f = Folder::new();
        fs::write(f.0.join(CONFIG), b"original").unwrap();
        let mut lease = ConfigLease::acquire(&f.0, b"generated").unwrap();
        fs::write(f.0.join(CONFIG), b"concurrent edit").unwrap();
        lease.finish().unwrap();
        let backups: Vec<_> = fs::read_dir(f.0.join(BACKUPS))
            .unwrap()
            .map(|e| fs::read(e.unwrap().path()).unwrap())
            .collect();
        assert!(backups.contains(&b"concurrent edit".to_vec()));
        assert!(backups.contains(&b"original".to_vec()));
        assert_eq!(fs::read(f.0.join(CONFIG)).unwrap(), b"original");
    }
    #[test]
    fn crash_recovery_restores_original_before_next_session() {
        let f = Folder::new();
        fs::write(f.0.join(CONFIG), b"original").unwrap();
        let mut interrupted = ConfigLease::acquire(&f.0, b"interrupted").unwrap();
        interrupted.finished = true; // Simulate process death releasing its handle.
        drop(interrupted);
        ConfigLease::recover(&f.0).unwrap();
        assert_eq!(fs::read(f.0.join(CONFIG)).unwrap(), b"original");
        {
            let _next = ConfigLease::acquire(&f.0, b"next").unwrap();
        }
        assert_eq!(fs::read(f.0.join(CONFIG)).unwrap(), b"original");
    }
    #[test]
    fn new_configuration_is_removed_and_untrusted_journal_paths_are_rejected() {
        let f = Folder::new();
        {
            let _lease = ConfigLease::acquire(&f.0, b"new").unwrap();
        }
        assert!(!f.0.join(CONFIG).exists());
        fs::write(
            f.0.join(JOURNAL),
            br#"{"backup":"../../outside.json","original_hash":"x","generated_hash":"x"}"#,
        )
        .unwrap();
        assert!(ConfigLease::recover(&f.0).is_err());
    }
    #[test]
    fn crash_before_backup_move_and_changed_backup_keep_original_safe() {
        let f = Folder::new();
        fs::write(f.0.join(CONFIG), b"original").unwrap();
        let journal = Journal {
            backup: Some(backup_name()),
            original_hash: Some(hash(b"original")),
            generated_hash: hash(b"generated"),
        };
        write_new(&f.0.join(JOURNAL), &serde_json::to_vec(&journal).unwrap()).unwrap();
        ConfigLease::recover(&f.0).unwrap();
        assert_eq!(fs::read(f.0.join(CONFIG)).unwrap(), b"original");
        let mut lease = ConfigLease::acquire(&f.0, b"generated").unwrap();
        let backup = fs::read_dir(f.0.join(BACKUPS))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        fs::write(backup, b"changed backup").unwrap();
        assert!(lease.finish().is_err());
        assert_eq!(fs::read(f.0.join(CONFIG)).unwrap(), b"generated");
    }
}
