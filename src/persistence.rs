use crate::model::{Result, Store};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

/// Errors mean replacement did not happen. A warning means the new file is
/// committed, but its directory entry could not be confirmed durable.
#[derive(Debug)]
pub struct SaveOutcome {
    pub warning: Option<String>,
}

pub struct TaskFile {
    path: PathBuf,
    _lock: File,
}
fn resolve_storage_path(path: &Path) -> Result<PathBuf> {
    let mut current = path.to_path_buf();
    for _ in 0..40 {
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let target = fs::read_link(&current).map_err(|e| e.to_string())?;
                current = if target.is_relative() {
                    let parent = current
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(Path::new("."));
                    parent.join(target)
                } else {
                    target
                };
            }
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.to_string()),
        }
    }
    if fs::symlink_metadata(&current).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err("Too many levels of symbolic links.".to_owned());
    }
    let file_name = current
        .file_name()
        .ok_or_else(|| "Invalid task file path.".to_owned())?
        .to_owned();
    let parent = current
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let canonical_parent = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    Ok(canonical_parent.join(file_name))
}

impl TaskFile {
    pub fn open(path: &Path) -> Result<(Self, Store)> {
        let path = resolve_storage_path(path)?;
        let mut lock_name = path.as_os_str().to_os_string();
        lock_name.push(".lock");
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(PathBuf::from(lock_name))
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| "This task file is already open in another instance.".to_owned())?;
        let store = match File::open(&path) {
            Ok(file) => {
                let store: Store = serde_json::from_reader(BufReader::new(file)).map_err(|e| {
                    format!("Cannot read task file: {e}. Existing data is untouched.")
                })?;
                store.validate()?;
                store
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Store::default(),
            Err(e) => return Err(e.to_string()),
        };
        Ok((Self { path, _lock: lock }, store))
    }
    pub fn save(&self, store: &Store) -> Result<SaveOutcome> {
        self.save_with_directory_sync(store, File::sync_all)
    }

    fn save_with_directory_sync(
        &self,
        store: &Store,
        sync_directory: impl FnOnce(&File) -> std::io::Result<()>,
    ) -> Result<SaveOutcome> {
        store.validate()?;
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        // Acquire the directory handle before committing, so a permissions or
        // open failure cannot be mistaken for a failure after replacement.
        let directory = File::open(parent).map_err(|e| e.to_string())?;
        let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        {
            let mut writer = BufWriter::with_capacity(64 * 1024, &mut temp);
            serde_json::to_writer(&mut writer, store).map_err(|e| e.to_string())?;
            writer
                .write_all(b"\n")
                .and_then(|_| writer.flush())
                .map_err(|e| e.to_string())?;
        }
        temp.as_file().sync_all().map_err(|e| e.to_string())?;
        temp.persist(&self.path).map_err(|e| e.to_string())?;
        // Replacement is the commit point. Returning an ordinary error from
        // here would make callers retain a snapshot older than the file.
        let warning = sync_directory(&directory).err().map(|error| {
            format!("Changes are saved, but storage durability could not be confirmed: {error}")
        });
        Ok(SaveOutcome { warning })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Draft;

    #[test]
    fn directory_sync_failure_returns_committed_state_and_later_save_preserves_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let (file, mut store) = TaskFile::open(&path).unwrap();
        store
            .add(&Draft {
                title: "First".into(),
                notes: String::new(),
                due: None,
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
        let outcome = file
            .save_with_directory_sync(&store, |_| {
                Err(std::io::Error::other("injected sync failure"))
            })
            .unwrap();
        assert!(
            outcome
                .warning
                .as_deref()
                .unwrap()
                .contains("Changes are saved")
        );
        let committed: Store = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(committed, store);
        store
            .add(&Draft {
                title: "Second".into(),
                notes: String::new(),
                due: None,
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
        assert!(file.save(&store).unwrap().warning.is_none());
        let committed: Store = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(committed, store);
        assert_eq!(committed.tasks.len(), 2);
    }

    #[test]
    fn directory_open_failure_leaves_existing_file_unchanged() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let (file, mut store) = TaskFile::open(&path).unwrap();
        file.save(&store).unwrap();
        let before = fs::read(&path).unwrap();
        store
            .add(&Draft {
                title: "Not saved".into(),
                notes: String::new(),
                due: None,
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o300)).unwrap();
        // Root can bypass directory permissions; only assert this condition when
        // the filesystem actually denies opening the directory for reading.
        let denied = File::open(dir.path()).is_err();
        let result = if denied {
            Some(file.save(&store))
        } else {
            None
        };
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        if let Some(result) = result {
            assert!(result.is_err());
            assert_eq!(fs::read(&path).unwrap(), before);
        }
    }

    #[test]
    fn symlink_open_locks_canonical_target_and_preserves_symlink() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.json");
        let link = dir.path().join("link.json");
        symlink(&target, &link).unwrap();

        let (file, mut store) = TaskFile::open(&link).unwrap();
        assert!(TaskFile::open(&target).is_err());
        store
            .add(&Draft {
                title: "Via symlink".into(),
                notes: String::new(),
                due: None,
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
        file.save(&store).unwrap();
        drop(file);

        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let (_, loaded) = TaskFile::open(&target).unwrap();
        assert_eq!(loaded, store);
    }
}
