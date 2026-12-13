//! 振り分けた回数の記録。振り分け先のフォルダ（設定に書かれたパス）× 日ごとの件数を、設定ファイルとは別のファイルに保存する。
//! AI（MCP）がキー割り当ての見直しなどに使う。

use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// 保存ファイルの形式
const VERSION: u32 = 1;
/// 新しい記録がこれだけたまったら書き出す（異常終了しても大半が残るように）
pub const SAVE_EVERY: usize = 20;
/// これより前の日の記録は、書き出すときに捨てる
pub const KEEP_DAYS: i64 = 730;

/// 今日（ローカル時刻の日付）
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// 振り分け先 1 つ分の集計
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetUsage {
    pub count: u32,
    pub last_day: Option<NaiveDate>,
}

#[derive(Serialize, Deserialize)]
struct UsageFile {
    version: u32,
    /// 日付 → 振り分け先のパス → 件数
    days: BTreeMap<NaiveDate, BTreeMap<String, u32>>,
}

#[derive(Default)]
struct Inner {
    loaded: bool,
    days: BTreeMap<NaiveDate, HashMap<PathBuf, u32>>,
    /// この起動中に数えた画像（元の場所 → 振り分け先・日）。取り消しのためだけに持ち、保存しない
    counted: HashMap<PathBuf, (PathBuf, NaiveDate)>,
    unsaved: usize,
    changed: bool,
}

pub struct UsageLog {
    file: PathBuf,
    inner: Mutex<Inner>,
    /// 書き出しを 1 本ずつにする
    saving: Mutex<()>,
}

impl UsageLog {
    /// 保存ファイルの場所を決めるだけで、まだ読まない
    pub fn new(file: PathBuf) -> Self {
        UsageLog { file, inner: Mutex::new(Inner::default()), saving: Mutex::new(()) }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.loaded {
            inner.days = read_file(&self.file);
            inner.loaded = true;
        }
        inner
    }

    /// 画像 `item`（元の場所）を振り分け先 `target` へ振り分けた。同じ画像をすでに数えていれば何もしない
    pub fn record_move(&self, item: &Path, target: &Path, day: NaiveDate) {
        let mut inner = self.lock();
        if inner.counted.contains_key(item) {
            return;
        }
        *inner.days.entry(day).or_default().entry(target.to_path_buf()).or_default() += 1;
        inner.counted.insert(item.to_path_buf(), (target.to_path_buf(), day));
        inner.unsaved += 1;
        inner.changed = true;
    }

    /// `item` の振り分けを取り消した。数えた日の件数から 1 引く（数えていなければ何もしない）
    pub fn undo_move(&self, item: &Path) {
        let mut inner = self.lock();
        let Some((target, day)) = inner.counted.remove(item) else { return };
        if let Some(targets) = inner.days.get_mut(&day) {
            if let Some(n) = targets.get_mut(&target) {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    targets.remove(&target);
                }
            }
            if targets.is_empty() {
                inner.days.remove(&day);
            }
        }
        inner.changed = true;
    }

    /// 前回の書き出しから新しく数えた件数
    pub fn unsaved(&self) -> usize {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).unsaved
    }

    /// 振り分け先ごとの件数と最後に振り分けた日。`since` 以降（その日を含む）だけを数える。`None` は全期間
    pub fn counts(&self, since: Option<NaiveDate>) -> HashMap<PathBuf, TargetUsage> {
        let inner = self.lock();
        let mut result: HashMap<PathBuf, TargetUsage> = HashMap::new();
        for (day, targets) in inner.days.range(since.unwrap_or(NaiveDate::MIN)..) {
            for (target, &n) in targets {
                if n == 0 {
                    continue;
                }
                let entry = result.entry(target.clone()).or_insert(TargetUsage { count: 0, last_day: None });
                entry.count += n;
                entry.last_day = Some(*day);
            }
        }
        result
    }

    /// 古い日を捨てて書き出す。前回から変わっていなければ書かない。失敗しても記録は使い続けられる
    pub fn save(&self, today: NaiveDate) -> io::Result<()> {
        let _saving = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        let stored = {
            let mut inner = self.lock();
            if !inner.changed {
                return Ok(());
            }
            if let Some(cutoff) = today.checked_sub_days(Days::new(KEEP_DAYS as u64)) {
                inner.days.retain(|day, _| *day >= cutoff);
            }
            let days = inner
                .days
                .iter()
                .map(|(day, targets)| {
                    let targets = targets
                        .iter()
                        .filter_map(|(path, &n)| Some((path.to_str()?.to_owned(), n)))
                        .collect::<BTreeMap<_, _>>();
                    (*day, targets)
                })
                .collect();
            inner.unsaved = 0;
            inner.changed = false;
            UsageFile { version: VERSION, days }
        };
        let result = write_file(&self.file, &stored);
        if result.is_err() {
            // 次の書き出しで、今回の分も含めて書く
            self.lock().changed = true;
        }
        result
    }
}

/// 保存ファイルを読む。ない・壊れている・形式が違うときは空として扱う
fn read_file(file: &Path) -> BTreeMap<NaiveDate, HashMap<PathBuf, u32>> {
    let Ok(text) = std::fs::read_to_string(file) else { return BTreeMap::new() };
    let Ok(stored) = serde_json::from_str::<UsageFile>(&text) else { return BTreeMap::new() };
    if stored.version != VERSION {
        return BTreeMap::new();
    }
    stored
        .days
        .into_iter()
        .map(|(day, targets)| (day, targets.into_iter().map(|(p, n)| (PathBuf::from(p), n)).collect()))
        .collect()
}

/// 一時ファイルに書いてから置き換える
fn write_file(file: &Path, stored: &UsageFile) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    let bytes = serde_json::to_vec(stored).map_err(io::Error::other)?;
    let result = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, file));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn file(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join("data").join("usage.json")
    }

    fn count(log: &UsageLog, target: &str, since: Option<NaiveDate>) -> Option<TargetUsage> {
        log.counts(since).get(Path::new(target)).cloned()
    }

    #[test]
    fn counts_moves_per_target_and_day() {
        let dir = tempfile::tempdir().unwrap();
        let log = UsageLog::new(file(&dir));
        log.record_move(Path::new("/src/1.jpg"), Path::new("/a"), day(2026, 12, 1));
        log.record_move(Path::new("/src/2.jpg"), Path::new("/a"), day(2026, 12, 2));
        log.record_move(Path::new("/src/3.jpg"), Path::new("/b"), day(2026, 12, 1));
        assert_eq!(count(&log, "/a", None), Some(TargetUsage { count: 2, last_day: Some(day(2026, 12, 2)) }));
        assert_eq!(count(&log, "/b", None), Some(TargetUsage { count: 1, last_day: Some(day(2026, 12, 1)) }));
        let since = Some(day(2026, 12, 2));
        assert_eq!(count(&log, "/a", since), Some(TargetUsage { count: 1, last_day: Some(day(2026, 12, 2)) }));
        assert_eq!(count(&log, "/b", since), None, "期間内に振り分けていなければ出さない");
    }

    #[test]
    fn undo_takes_the_count_back_from_the_day_it_was_counted() {
        let dir = tempfile::tempdir().unwrap();
        let log = UsageLog::new(file(&dir));
        log.record_move(Path::new("/src/1.jpg"), Path::new("/a"), day(2026, 12, 1));
        log.record_move(Path::new("/src/2.jpg"), Path::new("/a"), day(2026, 12, 2));
        // 12/1 に振り分けた画像を（12/2 以降に）取り消す: 12/1 の件数から引く
        log.undo_move(Path::new("/src/1.jpg"));
        assert_eq!(count(&log, "/a", None), Some(TargetUsage { count: 1, last_day: Some(day(2026, 12, 2)) }));
        log.undo_move(Path::new("/src/2.jpg"));
        assert_eq!(count(&log, "/a", None), None, "0 件になった振り分け先は出さない");
    }

    #[test]
    fn recording_the_same_item_twice_counts_once_and_unknown_undo_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let log = UsageLog::new(file(&dir));
        log.record_move(Path::new("/src/1.jpg"), Path::new("/a"), day(2026, 12, 1));
        log.record_move(Path::new("/src/1.jpg"), Path::new("/a"), day(2026, 12, 1));
        assert_eq!(count(&log, "/a", None).unwrap().count, 1);
        log.undo_move(Path::new("/src/9.jpg"));
        log.undo_move(Path::new("/src/1.jpg"));
        log.undo_move(Path::new("/src/1.jpg"));
        assert_eq!(count(&log, "/a", None), None, "負にならない");
    }

    #[test]
    fn saves_and_loads_counts() {
        let dir = tempfile::tempdir().unwrap();
        let log = UsageLog::new(file(&dir));
        log.record_move(Path::new("/src/1.jpg"), Path::new("/a"), day(2026, 12, 1));
        log.save(day(2026, 12, 13)).unwrap();
        let again = UsageLog::new(file(&dir));
        assert_eq!(count(&again, "/a", None), Some(TargetUsage { count: 1, last_day: Some(day(2026, 12, 1)) }));
        // 取り消しのために覚えている「数えた画像」は、アプリを終了したら持ち越さない
        again.undo_move(Path::new("/src/1.jpg"));
        assert_eq!(count(&again, "/a", None).unwrap().count, 1);
    }

    #[test]
    fn broken_or_missing_files_start_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = file(&dir);
        assert!(UsageLog::new(path.clone()).counts(None).is_empty(), "ファイルがない");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "壊れた").unwrap();
        assert!(UsageLog::new(path.clone()).counts(None).is_empty(), "壊れている");
        std::fs::write(&path, r#"{"version":99,"days":{"2026-12-01":{"/a":3}}}"#).unwrap();
        assert!(UsageLog::new(path).counts(None).is_empty(), "形式が違う");
    }

    #[test]
    fn drops_days_older_than_730_days_when_saving() {
        let dir = tempfile::tempdir().unwrap();
        let log = UsageLog::new(file(&dir));
        log.record_move(Path::new("/src/1.jpg"), Path::new("/a"), day(2024, 1, 1));
        log.record_move(Path::new("/src/2.jpg"), Path::new("/a"), day(2026, 12, 1));
        log.save(day(2026, 12, 13)).unwrap();
        let again = UsageLog::new(file(&dir));
        assert_eq!(count(&again, "/a", None), Some(TargetUsage { count: 1, last_day: Some(day(2026, 12, 1)) }));
        assert_eq!(KEEP_DAYS, 730);
    }

    #[test]
    fn saves_only_when_changed_and_counts_unsaved() {
        let dir = tempfile::tempdir().unwrap();
        let path = file(&dir);
        let log = UsageLog::new(path.clone());
        for i in 0..3 {
            log.record_move(Path::new(&format!("/src/{i}.jpg")), Path::new("/a"), day(2026, 12, 1));
        }
        assert_eq!(log.unsaved(), 3);
        log.save(day(2026, 12, 13)).unwrap();
        assert_eq!(log.unsaved(), 0);
        std::fs::remove_file(&path).unwrap();
        log.save(day(2026, 12, 13)).unwrap();
        assert!(!path.exists(), "変わっていなければ書かない");
        assert_eq!(SAVE_EVERY, 20);
    }

    #[test]
    fn save_fails_quietly_when_the_folder_is_unwritable() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, "").unwrap();
        let log = UsageLog::new(blocker.join("usage.json"));
        log.record_move(Path::new("/src/1.jpg"), Path::new("/a"), day(2026, 12, 1));
        assert!(log.save(day(2026, 12, 13)).is_err());
        assert_eq!(count(&log, "/a", None).unwrap().count, 1, "記録は使える");
    }
}
