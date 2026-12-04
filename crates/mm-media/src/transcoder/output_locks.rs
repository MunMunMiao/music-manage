use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, Weak};

pub(super) fn output_lock(destination: &Path) -> Arc<Mutex<()>> {
    type OutputLocks = HashMap<PathBuf, Weak<Mutex<()>>>;
    static OUTPUT_LOCKS: LazyLock<Mutex<OutputLocks>> = LazyLock::new(Mutex::default);
    let destination = crate::support::absolute_path(destination);
    let key = destination
        .ancestors()
        .find_map(|ancestor| {
            let mut key = ancestor.canonicalize().ok()?;
            for part in destination.strip_prefix(ancestor).ok()?.components() {
                if part == Component::ParentDir {
                    key.pop();
                } else {
                    key.push(part);
                }
            }
            Some(key)
        })
        .unwrap_or(destination);
    let mut locks = OUTPUT_LOCKS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(&key).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(Mutex::new(()));
    locks.insert(key, Arc::downgrade(&lock));
    lock
}

#[cfg(test)]
#[test]
fn output_locks_only_serialize_the_same_destination() {
    let dir = tempfile::tempdir().unwrap();
    let first_dir = dir.path().join("first");
    let first = output_lock(&first_dir);
    let _guard = first.try_lock().unwrap();
    let same = output_lock(&dir.path().canonicalize().unwrap().join("first/../first"));
    let second = output_lock(&dir.path().join("second"));
    assert!(same.try_lock().is_err());
    assert!(second.try_lock().is_ok());
    assert!(!first_dir.exists());
}
