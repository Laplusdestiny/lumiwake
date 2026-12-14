//! MCP のツール本体。Tauri を起動せずに、設定ファイルと回数の記録だけを扱う。
//! 変更は画面から保存するときと同じ検証を通ったものだけを書き、書く前に変更前の内容を `config.toml.bak` に残す。

pub use super::paths::Paths;
use crate::config::keys::{named_keys, reserved_keys, KeyCombo};
use crate::config::{self, ActionKeys, Config, Issue, Severity, Target};
use crate::usage::UsageLog;
use jiff::civil::Date;
use jiff::Span;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 振り分け先の指定。`path`（設定に書かれたパス）か `key`（今のキー）のどちらかで指す
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TargetRef {
    pub path: Option<String>,
    pub key: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TargetView {
    /// 並び順（0 から）
    pub index: usize,
    pub key: String,
    /// 表示名（設定になければフォルダ名）
    pub name: String,
    pub path: String,
    /// 類似画像の確認で、この振り分け先の画像とも比べる
    pub similar: bool,
}

#[derive(Debug, Serialize)]
pub struct ActionKeyView {
    /// 設定ファイルの [keys] のキー名（set_action_key で使う）
    pub action: &'static str,
    pub label: &'static str,
    pub key: String,
}

#[derive(Debug, Serialize)]
pub struct ConfigView {
    pub config_file: String,
    pub targets: Vec<TargetView>,
    pub action_keys: Vec<ActionKeyView>,
    pub delete_folder: Option<String>,
    /// 検証のエラー（この状態のままでは保存できない）
    pub errors: Vec<String>,
    /// 検証の警告（保存はできるが、効かないことがある）
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct UsageTargetView {
    pub index: usize,
    pub key: String,
    pub name: String,
    pub path: String,
    pub count: u32,
    /// 最後に振り分けた日（YYYY-MM-DD）
    pub last_day: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OtherUsage {
    pub path: String,
    pub count: u32,
    pub last_day: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UsageView {
    /// 集計の最初の日（全期間なら null）
    pub since: Option<String>,
    /// 集計の最後の日（今日）
    pub until: String,
    /// 今の振り分け先ごとの件数（並び順のまま。0 件も出す）
    pub targets: Vec<UsageTargetView>,
    /// 今の設定にないフォルダの件数（外した振り分け先など）
    pub other_folders: Vec<OtherUsage>,
}

#[derive(Debug, Serialize)]
pub struct ReservedKeyView {
    pub key: String,
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
pub struct UsedKeyView {
    pub key: String,
    /// 使っているもの（振り分け先「風景」、操作キー skip など）
    pub by: String,
}

#[derive(Debug, Serialize)]
pub struct KeysView {
    pub syntax: &'static str,
    pub named_keys: Vec<&'static str>,
    pub reserved: Vec<ReservedKeyView>,
    pub used: Vec<UsedKeyView>,
}

#[derive(Debug, Serialize)]
pub struct Change {
    /// 書いたあとの設定
    pub config: ConfigView,
    /// 書いたが注意が要る点（予約キーなど）
    pub warnings: Vec<String>,
}

const KEY_SYNTAX: &str = "修飾キーは Ctrl+Shift+Alt の順に + でつなぎ、最後にキー名を書く（例: 1、Shift+1、Ctrl+Alt+A）。キー名は英字 A〜Z、数字 0〜9、テンキーの Num0〜Num9、F1〜F24、または named_keys の名前。大文字小文字と修飾キーの順は問わない（正規形にそろえて保存する）";

/// 設定ファイルを読む。なければ既定の設定（その場合は false）
fn load(p: &Paths) -> Result<(Config, bool), String> {
    match std::fs::read_to_string(&p.config) {
        Ok(text) => {
            config::parse(&text, &p.config).map(|c| (c, true)).map_err(|e| format!("設定ファイルを読めません: {e}"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((Config::default(), false)),
        Err(e) => Err(format!("設定ファイルを読めません: {e}")),
    }
}

fn messages(issues: &[Issue], severity: Severity) -> Vec<String> {
    issues.iter().filter(|i| i.severity == severity).map(|i| i.message.clone()).collect()
}

fn lossy(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn view(p: &Paths, c: &Config, issues: &[Issue]) -> ConfigView {
    ConfigView {
        config_file: lossy(&p.config),
        targets: c
            .targets
            .iter()
            .enumerate()
            .map(|(index, t)| TargetView {
                index,
                key: t.key.clone(),
                name: t.display_name(),
                path: lossy(&t.path),
                similar: t.similar,
            })
            .collect(),
        action_keys: c
            .keys
            .named()
            .into_iter()
            .map(|(action, label, key)| ActionKeyView { action, label, key })
            .collect(),
        delete_folder: c.general.delete_folder.as_deref().map(lossy),
        errors: messages(issues, Severity::Error),
        warnings: messages(issues, Severity::Warning),
    }
}

/// 今の設定と検証の結果
pub fn get_config(p: &Paths) -> Result<ConfigView, String> {
    let (c, _) = load(p)?;
    Ok(view(p, &c, &c.validate()))
}

/// 振り分け先ごとの振り分けた回数。`days` は今日を含めた直近の日数（None は全期間）
pub fn get_usage(p: &Paths, days: Option<u32>, today: Date) -> Result<UsageView, String> {
    let (c, _) = load(p)?;
    let since = days.map(|d| today.checked_sub(Span::new().days(i64::from(d.max(1) - 1))).unwrap_or(Date::MIN));
    let mut counts = UsageLog::new(p.usage.clone()).counts(since);
    let fmt = |d: Option<Date>| d.map(|d| d.to_string());
    let targets = c
        .targets
        .iter()
        .enumerate()
        .map(|(index, t)| {
            let u = counts.remove(&t.path);
            UsageTargetView {
                index,
                key: t.key.clone(),
                name: t.display_name(),
                path: lossy(&t.path),
                count: u.as_ref().map_or(0, |u| u.count),
                last_day: fmt(u.and_then(|u| u.last_day)),
            }
        })
        .collect();
    let mut other_folders: Vec<OtherUsage> = counts
        .into_iter()
        .map(|(path, u)| OtherUsage { path: lossy(&path), count: u.count, last_day: fmt(u.last_day) })
        .collect();
    other_folders.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.path.cmp(&b.path)));
    Ok(UsageView { since: fmt(since), until: today.to_string(), targets, other_folders })
}

/// 割り当てに使えるキーの書き方・予約キー・今使われているキー
pub fn list_keys(p: &Paths) -> Result<KeysView, String> {
    let (c, _) = load(p)?;
    let mut used: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let norm = |k: &str| KeyCombo::parse(k).map_or_else(|| k.to_string(), |c| c.to_string());
    for (action, label, key) in c.keys.named() {
        used.entry(norm(&key)).or_default().push(format!("操作キー {action}（{label}）"));
    }
    for t in &c.targets {
        used.entry(norm(&t.key)).or_default().push(format!("振り分け先「{}」", t.display_name()));
    }
    Ok(KeysView {
        syntax: KEY_SYNTAX,
        named_keys: named_keys().to_vec(),
        reserved: reserved_keys().into_iter().map(|(key, reason)| ReservedKeyView { key, reason }).collect(),
        used: used.into_iter().map(|(key, by)| UsedKeyView { key, by: by.join("、") }).collect(),
    })
}

/// 設定を変えて書く。検証でエラーがあれば書かない。書く前に変更前のファイルを config.toml.bak に残す
fn change(p: &Paths, edit: impl FnOnce(&mut Config) -> Result<(), String>) -> Result<Change, String> {
    let (mut c, existed) = load(p)?;
    edit(&mut c)?;
    let mut check = c.clone();
    check.normalize();
    let issues = check.validate();
    if Config::has_errors(&issues) {
        return Err(messages(&issues, Severity::Error).join(" / "));
    }
    if existed {
        std::fs::copy(&p.config, p.config.with_file_name("config.toml.bak"))
            .map_err(|e| format!("変更前の設定を残せませんでした: {e}"))?;
    }
    let (saved, issues) = config::save(&p.config, &c).map_err(|e| e.to_string())?;
    Ok(Change { config: view(p, &saved, &issues), warnings: messages(&issues, Severity::Warning) })
}

/// 振り分け先の位置
fn find(c: &Config, target: &TargetRef) -> Result<usize, String> {
    let found = match (&target.path, &target.key) {
        (Some(path), _) => {
            let want = PathBuf::from(path.trim_end_matches(['/', '\\']));
            c.targets.iter().position(|t| t.path == want || t.path == Path::new(path))
        }
        (None, Some(key)) => {
            let want = KeyCombo::parse(key).map(|k| k.to_string());
            c.targets.iter().position(|t| want.is_some() && KeyCombo::parse(&t.key).map(|k| k.to_string()) == want)
        }
        (None, None) => return Err("path か key のどちらかで振り分け先を指定してください".into()),
    };
    found.ok_or_else(|| {
        let which = target.path.as_deref().or(target.key.as_deref()).unwrap_or_default();
        format!("振り分け先が見つかりません: {which}")
    })
}

/// 振り分け先を追加する。`position` を指定するとその位置に挿入する（0 から。省略すると末尾）
pub fn add_target(
    p: &Paths,
    path: String,
    key: String,
    name: Option<String>,
    position: Option<usize>,
) -> Result<Change, String> {
    if !Path::new(&path).is_absolute() {
        return Err(format!("振り分け先のフォルダはフルパスで指定してください: {path}"));
    }
    if !Path::new(&path).is_dir() {
        return Err(format!("振り分け先のフォルダが見つかりません: {path}"));
    }
    change(p, |c| {
        if find(c, &TargetRef { path: Some(path.clone()), key: None }).is_ok() {
            return Err(format!("この振り分け先はすでに登録されています: {path}"));
        }
        let target = Target { key, name: name.unwrap_or_default(), path: PathBuf::from(&path), similar: false };
        let at = position.unwrap_or(c.targets.len()).min(c.targets.len());
        c.targets.insert(at, target);
        Ok(())
    })
}

/// 振り分け先を設定から外す（フォルダや画像には触れない）
pub fn remove_target(p: &Paths, target: TargetRef) -> Result<Change, String> {
    change(p, |c| {
        let at = find(c, &target)?;
        c.targets.remove(at);
        Ok(())
    })
}

/// 振り分け先の並び順を変える。すべての振り分け先をちょうど 1 回ずつ、新しい順に渡す
pub fn reorder_targets(p: &Paths, order: Vec<TargetRef>) -> Result<Change, String> {
    change(p, |c| {
        let positions = order.iter().map(|t| find(c, t)).collect::<Result<Vec<_>, _>>()?;
        let mut seen = positions.clone();
        seen.sort_unstable();
        seen.dedup();
        if positions.len() != c.targets.len() || seen.len() != c.targets.len() {
            return Err("並び順には、すべての振り分け先をちょうど 1 回ずつ指定してください".into());
        }
        c.targets = positions.into_iter().map(|i| c.targets[i].clone()).collect();
        Ok(())
    })
}

/// 振り分け先のキー・表示名・類似画像の比較を変える（指定した項目だけ）
pub fn update_target(
    p: &Paths,
    target: TargetRef,
    key: Option<String>,
    name: Option<String>,
    similar: Option<bool>,
) -> Result<Change, String> {
    if key.is_none() && name.is_none() && similar.is_none() {
        return Err("変更する項目（key・name・similar）を指定してください".into());
    }
    change(p, |c| {
        let at = find(c, &target)?;
        let t = &mut c.targets[at];
        if let Some(key) = key {
            t.key = key;
        }
        if let Some(name) = name {
            t.name = name;
        }
        if let Some(similar) = similar {
            t.similar = similar;
        }
        Ok(())
    })
}

/// 操作キー（スキップ・削除など）を変える。`action` は設定ファイルの [keys] のキー名
pub fn set_action_key(p: &Paths, action: String, key: String) -> Result<Change, String> {
    change(p, |c| {
        if c.keys.set(&action, key) {
            Ok(())
        } else {
            Err(format!("操作キーの名前が違います: {action}（使える名前: {}）", ActionKeys::names().join(", ")))
        }
    })
}

/// 複数の振り分け先のキーをまとめて変える（入れ替えの途中で重複して断られないよう、まとめて検証する）
pub fn apply_keymap(p: &Paths, assignments: Vec<(TargetRef, String)>) -> Result<Change, String> {
    change(p, |c| {
        let positions = assignments.iter().map(|(t, _)| find(c, t)).collect::<Result<Vec<_>, _>>()?;
        for (at, (_, key)) in positions.into_iter().zip(assignments) {
            c.targets[at].key = key;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::UsageLog;
    use jiff::civil::Date;
    use tempfile::TempDir;

    /// 一時ディレクトリに設定ファイルと振り分け先のフォルダ a・b・c を用意する
    struct Env {
        dir: TempDir,
        paths: Paths,
    }

    impl Env {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            for d in ["a", "b", "c"] {
                std::fs::create_dir_all(dir.path().join(d)).unwrap();
            }
            let paths =
                Paths { config: dir.path().join("conf").join("config.toml"), usage: dir.path().join("usage.json") };
            Env { dir, paths }
        }

        /// 振り分け先 a（キー 1）・b（キー 2）を登録した設定ファイルを書く
        fn with_targets() -> Self {
            let env = Env::new();
            add_target(&env.paths, env.folder("a"), "1".into(), None, None).unwrap();
            add_target(&env.paths, env.folder("b"), "2".into(), Some("人物".into()), None).unwrap();
            env
        }

        fn folder(&self, name: &str) -> String {
            self.dir.path().join(name).to_string_lossy().into_owned()
        }

        fn by_path(&self, name: &str) -> TargetRef {
            TargetRef { path: Some(self.folder(name)), key: None }
        }

        fn file(&self) -> String {
            std::fs::read_to_string(&self.paths.config).unwrap()
        }

        fn bak(&self) -> PathBuf {
            self.paths.config.with_file_name("config.toml.bak")
        }

        fn keys(&self) -> Vec<(String, String)> {
            get_config(&self.paths).unwrap().targets.into_iter().map(|t| (t.name, t.key)).collect()
        }
    }

    fn day(y: i32, m: u32, d: u32) -> Date {
        Date::new(y as i16, m as i8, d as i8).unwrap()
    }

    #[test]
    fn get_config_lists_targets_keys_and_issues() {
        let env = Env::with_targets();
        let view = get_config(&env.paths).unwrap();
        assert_eq!(view.targets.len(), 2);
        assert_eq!(
            (view.targets[1].index, view.targets[1].key.as_str(), view.targets[1].name.as_str()),
            (1, "2", "人物")
        );
        assert_eq!(view.targets[0].name, "a", "表示名がなければフォルダ名");
        assert_eq!(view.targets[0].path, env.folder("a"));
        let skip = view.action_keys.iter().find(|k| k.action == "skip").unwrap();
        assert_eq!((skip.label, skip.key.as_str()), ("スキップ", "Space"));
        assert!(view.errors.is_empty());
    }

    #[test]
    fn get_usage_reports_counts_for_each_target_within_the_period() {
        let env = Env::with_targets();
        let log = UsageLog::new(env.paths.usage.clone());
        let a = Path::new(&env.folder("a")).to_path_buf();
        log.record_move(Path::new("/src/1.jpg"), &a, day(2026, 12, 1));
        log.record_move(Path::new("/src/2.jpg"), &a, day(2026, 12, 12));
        log.record_move(Path::new("/src/3.jpg"), Path::new("/old/folder"), day(2026, 12, 10));
        log.save(day(2026, 12, 13)).unwrap();

        let all = get_usage(&env.paths, None, day(2026, 12, 13)).unwrap();
        assert_eq!(all.since, None);
        let counts: Vec<_> = all.targets.iter().map(|t| (t.name.as_str(), t.count)).collect();
        assert_eq!(counts, [("a", 2), ("人物", 0)], "振り分けていない振り分け先も 0 件で出す");
        assert_eq!(all.targets[0].last_day.as_deref(), Some("2026-12-12"));
        assert_eq!(all.other_folders.len(), 1, "設定にないフォルダの記録は別に出す");
        assert_eq!(all.other_folders[0].count, 1);

        let recent = get_usage(&env.paths, Some(7), day(2026, 12, 13)).unwrap();
        assert_eq!(recent.since.as_deref(), Some("2026-12-07"), "今日を含めて 7 日");
        assert_eq!(recent.targets[0].count, 1);
    }

    #[test]
    fn list_keys_includes_reserved_and_used_keys() {
        let env = Env::with_targets();
        let keys = list_keys(&env.paths).unwrap();
        assert!(keys.syntax.contains("Ctrl+Shift+Alt"));
        assert!(keys.named_keys.contains(&"Space"));
        assert!(keys.reserved.iter().any(|r| r.key == "F5"));
        let one = keys.used.iter().find(|u| u.key == "1").unwrap();
        assert!(one.by.contains("a"));
        assert!(keys.used.iter().any(|u| u.key == "Space"), "操作キーも出す");
    }

    #[test]
    fn add_target_appends_or_inserts_and_rejects_missing_folders() {
        let env = Env::with_targets();
        let change = add_target(&env.paths, env.folder("c"), "3".into(), Some("旅行".into()), Some(0)).unwrap();
        assert_eq!(change.config.targets[0].name, "旅行", "位置を指定すると挿入する");
        let missing = env.dir.path().join("missing").to_string_lossy().into_owned();
        let err = add_target(&env.paths, missing.clone(), "4".into(), None, None).unwrap_err();
        assert_eq!(err, format!("振り分け先のフォルダが見つかりません: {missing}"));
        let err = add_target(&env.paths, env.folder("a"), "5".into(), None, None).unwrap_err();
        assert!(err.contains("すでに登録されています"), "{err}");
    }

    #[test]
    fn unreadable_config_is_an_error() {
        let env = Env::new();
        std::fs::create_dir_all(&env.paths.config).unwrap(); // 設定ファイルの場所がフォルダで読めない
        let err = get_config(&env.paths).err().unwrap();
        assert!(err.starts_with("設定ファイルを読めません: "), "{err}");
        assert!(add_target(&env.paths, env.folder("a"), "1".into(), None, None).is_err());
    }

    #[test]
    fn change_is_refused_when_the_backup_cannot_be_written() {
        let env = Env::with_targets();
        let before = env.file();
        std::fs::remove_file(env.bak()).unwrap();
        std::fs::create_dir_all(env.bak()).unwrap(); // config.toml.bak がフォルダで、写せない
        let err = remove_target(&env.paths, env.by_path("a")).err().unwrap();
        assert!(err.starts_with("変更前の設定を残せませんでした: "), "{err}");
        assert_eq!(env.file(), before, "残せなければ書き換えない");
    }

    #[test]
    fn add_target_requires_a_full_path() {
        // MCP の作業フォルダからの相対パスは、アプリから見ると別の場所を指してしまう
        let env = Env::new();
        let err = add_target(&env.paths, "a".into(), "1".into(), None, None).unwrap_err();
        assert_eq!(err, "振り分け先のフォルダはフルパスで指定してください: a");
        assert!(!env.paths.config.exists());
    }

    #[test]
    fn add_target_creates_the_config_when_missing_without_a_backup() {
        let env = Env::new();
        assert!(!env.paths.config.exists());
        add_target(&env.paths, env.folder("a"), "1".into(), None, None).unwrap();
        assert!(env.file().contains("[[targets]]"));
        assert!(!env.bak().exists(), "元のファイルがなければ .bak は作らない");
    }

    #[test]
    fn changes_rejected_by_validation_are_not_written() {
        let env = Env::with_targets();
        let before = env.file();
        let err = update_target(&env.paths, env.by_path("b"), Some("1".into()), None, None).unwrap_err();
        assert!(err.contains("重複"), "{err}");
        assert_eq!(env.file(), before, "書かない");
        let bak_before = std::fs::read_to_string(env.bak()).unwrap();
        update_target(&env.paths, env.by_path("b"), Some("Space".into()), None, None).unwrap_err();
        assert_eq!(std::fs::read_to_string(env.bak()).unwrap(), bak_before, "断ったときは .bak も変えない");
    }

    #[test]
    fn warnings_are_written_and_returned() {
        let env = Env::with_targets();
        let change = update_target(&env.paths, env.by_path("a"), Some("F5".into()), None, None).unwrap();
        assert!(change.warnings.iter().any(|w| w.contains("F5")), "{:?}", change.warnings);
        assert!(env.file().contains("key = \"F5\""));
    }

    #[test]
    fn every_write_keeps_the_previous_file_as_bak() {
        let env = Env::with_targets();
        let before = env.file();
        update_target(&env.paths, env.by_path("a"), None, Some("風景".into()), None).unwrap();
        assert_eq!(std::fs::read_to_string(env.bak()).unwrap(), before);
        assert_ne!(env.file(), before);
    }

    #[test]
    fn remove_target_does_not_touch_files() {
        let env = Env::with_targets();
        std::fs::write(env.dir.path().join("a").join("photo.jpg"), "画像").unwrap();
        let change = remove_target(&env.paths, env.by_path("a")).unwrap();
        assert_eq!(change.config.targets.len(), 1);
        assert!(env.dir.path().join("a").join("photo.jpg").exists(), "フォルダの中身はそのまま");
    }

    #[test]
    fn reorder_requires_every_target_exactly_once() {
        let env = Env::with_targets();
        let change = reorder_targets(&env.paths, vec![env.by_path("b"), env.by_path("a")]).unwrap();
        let names: Vec<_> = change.config.targets.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["人物", "a"]);
        for bad in [vec![env.by_path("a")], vec![env.by_path("a"), env.by_path("a")]] {
            let err = reorder_targets(&env.paths, bad).unwrap_err();
            assert_eq!(err, "並び順には、すべての振り分け先をちょうど 1 回ずつ指定してください");
        }
    }

    #[test]
    fn update_target_and_set_action_key_change_one_thing() {
        let env = Env::with_targets();
        update_target(&env.paths, env.by_path("a"), None, None, Some(true)).unwrap();
        let view = get_config(&env.paths).unwrap();
        assert!(view.targets[0].similar && view.targets[0].key == "1");
        assert!(update_target(&env.paths, env.by_path("a"), None, None, None).is_err(), "変える項目がない");
        let change = set_action_key(&env.paths, "skip".into(), "Ctrl+Space".into()).unwrap();
        let skip = change.config.action_keys.iter().find(|k| k.action == "skip").unwrap();
        assert_eq!(skip.key, "Ctrl+Space");
        let err = set_action_key(&env.paths, "jump".into(), "J".into()).unwrap_err();
        assert!(err.contains("skip"), "使える名前を示す: {err}");
    }

    #[test]
    fn apply_keymap_can_swap_keys_that_one_by_one_updates_cannot() {
        let env = Env::with_targets();
        assert!(update_target(&env.paths, env.by_path("a"), Some("2".into()), None, None).is_err());
        apply_keymap(&env.paths, vec![(env.by_path("a"), "2".into()), (env.by_path("b"), "1".into())]).unwrap();
        assert_eq!(env.keys(), [("a".to_string(), "2".to_string()), ("人物".to_string(), "1".to_string())]);
    }

    #[test]
    fn targets_can_be_referred_to_by_path_or_key() {
        let env = Env::new();
        add_target(&env.paths, env.folder("a"), "Ctrl+Shift+1".into(), None, None).unwrap();
        let by_key = TargetRef { path: None, key: Some("shift+ctrl+1".into()) };
        update_target(&env.paths, by_key, None, Some("風景".into()), None).unwrap();
        assert_eq!(get_config(&env.paths).unwrap().targets[0].name, "風景");
        let unknown = TargetRef { path: None, key: Some("9".into()) };
        assert!(remove_target(&env.paths, unknown).unwrap_err().contains("見つかりません"));
        let neither = TargetRef { path: None, key: None };
        assert!(remove_target(&env.paths, neither).is_err());
    }
}
