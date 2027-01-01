//! 设置文件的读写。原则：读不出来时绝不覆盖原文件。
use std::{cell::Cell, fs, io, path::{Path, PathBuf}, thread, time::Duration};

use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

const FILE: &str = "mailboxes.json";
const BACKUP: &str = "mailboxes.backup.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// 文件在，但读不出来。这次运行什么都不保存。
    Locked,
    /// 文件坏了或不见了，已换成备份。
    Restored,
    /// 文件坏了，也没有备份。坏文件另存了一份。
    Lost,
}

impl Problem {
    pub fn key(self) -> &'static str {
        match self { Self::Locked => "settingsLocked", Self::Restored => "settingsRestored", Self::Lost => "settingsLost" }
    }
}

pub struct Storage { dir: PathBuf, pub problem: Option<Problem>, failed: Cell<bool> }

/// 文件不存在时为 `None`。临时读不出来的，再试几次。
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut tries = 0;
    loop {
        match fs::read(path) {
            Ok(data) => return Ok(Some(data)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) if tries == 3 => return Err(e),
            Err(_) => { tries += 1; thread::sleep(Duration::from_millis(150)) }
        }
    }
}

fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, data)?;
    fs::rename(tmp, path)
}

impl Storage {
    pub fn load<T: DeserializeOwned + Default>(dir: &Path) -> (Self, T) {
        let file = dir.join(FILE);
        let backup = || read(&dir.join(BACKUP)).ok().flatten().and_then(|data| serde_json::from_slice::<T>(&data).ok());
        let (value, problem) = match read(&file) {
            Ok(Some(data)) => match serde_json::from_slice(&data) {
                Ok(value) => { let _ = write(&dir.join(BACKUP), &data); (value, None) }
                // 坏文件先挪开；挪不开就当作读不出来，不去碰它。
                Err(_) if fs::rename(&file, dir.join(format!("mailboxes.broken-{}.json", Uuid::new_v4()))).is_err() =>
                    (backup().unwrap_or_default(), Some(Problem::Locked)),
                Err(_) => backup().map_or_else(|| (T::default(), Some(Problem::Lost)), |v| (v, Some(Problem::Restored))),
            },
            Ok(None) => backup().map_or_else(|| (T::default(), None), |v| (v, Some(Problem::Restored))),
            Err(e) => { eprintln!("读取设置：{e}"); (backup().unwrap_or_default(), Some(Problem::Locked)) }
        };
        (Self { dir: dir.to_owned(), problem, failed: Cell::new(false) }, value)
    }

    pub fn locked(&self) -> bool { self.problem == Some(Problem::Locked) }

    pub fn save(&self, value: &impl Serialize) {
        if self.locked() { return }
        let done = serde_json::to_vec_pretty(value).map_err(io::Error::from).and_then(|data| write(&self.dir.join(FILE), &data));
        if let Err(e) = &done { eprintln!("保存失败：{e}") }
        self.failed.set(done.is_err());
    }

    /// 更新备份。删除邮箱后调用，免得恢复时它又回来。
    pub fn back_up(&self) {
        if self.locked() || self.failed.get() { return }
        if let Ok(Some(data)) = read(&self.dir.join(FILE)) { let _ = write(&self.dir.join(BACKUP), &data); }
    }

    /// 上次保存是否失败；问过一次就清掉。
    pub fn take_failure(&self) -> bool { self.failed.take() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("maildown-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn load(dir: &Path) -> (Storage, Vec<u32>) { Storage::load(dir) }

    #[test]
    fn a_new_folder_is_not_a_problem() {
        let dir = folder();
        let (storage, value) = load(&dir);
        assert_eq!((value, storage.problem), (vec![], None));
        storage.save(&vec![1]);
        let (storage, value) = load(&dir);
        assert_eq!((value, storage.problem), (vec![1], None));
    }

    #[test]
    fn a_broken_file_is_kept_and_the_backup_used() {
        let dir = folder();
        fs::write(dir.join(FILE), "[1, 2]").unwrap();
        load(&dir);
        fs::write(dir.join(FILE), [0xff, 0xfe]).unwrap();
        let (storage, value) = load(&dir);
        assert_eq!((value, storage.problem), (vec![1, 2], Some(Problem::Restored)));
        let kept = fs::read_dir(&dir).unwrap().flatten().find(|f| f.file_name().to_string_lossy().contains("broken")).unwrap();
        assert_eq!(fs::read(kept.path()).unwrap(), [0xff, 0xfe]);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_replaced() {
        let dir = folder();
        fs::write(dir.join(BACKUP), "[3]").unwrap();
        // 读文件夹会出错，和没有权限时一样。
        fs::create_dir(dir.join(FILE)).unwrap();
        let (storage, value) = load(&dir);
        assert_eq!((value, storage.problem), (vec![3], Some(Problem::Locked)));
        storage.save(&vec![9]);
        storage.back_up();
        assert!(dir.join(FILE).is_dir());
        assert_eq!(fs::read_to_string(dir.join(BACKUP)).unwrap(), "[3]");
    }

    #[test]
    fn a_failed_save_is_reported_once() {
        let dir = folder();
        let (storage, _) = load(&dir);
        fs::create_dir(dir.join(FILE)).unwrap();
        storage.save(&vec![1]);
        assert!(storage.take_failure() && !storage.take_failure());
    }
}
