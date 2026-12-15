//! 設定管理: キー割り当てと各種設定を TOML で読み書きする。
//!
//! GUI の設定画面と TOML ファイルの両方から編集でき、GUI での変更は TOML に書き戻す。

pub mod keys;

use keys::{reserved_reason, KeyCombo};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// 終了時に削除予定のファイルをどう扱うか
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OnExit {
    /// 完全削除するか確認する（既定）
    #[default]
    Confirm,
    /// 確認せずにそのまま完全削除する
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    /// 中央プレビュー＋右に振り分け先リスト（既定）
    #[default]
    Sidebar,
    /// 全画面集中型
    Focus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Amber,
    Blue,
    Green,
}

/// 振り分ける画像の並び順
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    /// ファイル名（自然順）の昇順（既定）
    #[default]
    NameAsc,
    NameDesc,
    /// 更新日時の古い順
    ModifiedAsc,
    ModifiedDesc,
    /// EXIF の撮影日時の古い順。撮影日時のない画像は後ろに更新日時順で並べる
    TakenAsc,
    TakenDesc,
    /// ファイルサイズの小さい順
    SizeAsc,
    SizeDesc,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// 前回使った仕分け元フォルダ
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_dir: Option<PathBuf>,
    /// 最近使った仕分け元フォルダ（新しい順、最大 [`RECENT_SOURCES_LIMIT`] 件）
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent_sources: Vec<PathBuf>,
    /// サブフォルダも読み込むか（読み込み時に毎回変更できる）
    pub include_subdirs: bool,
    /// サブフォルダを読み込むとき、振り分け先フォルダの中の画像も読み込むか（振り分け直しなどに使う）。
    /// 既定では読み込まない（仕分け元の中に振り分け先があっても、振り分け済みの画像が出てこないように）
    pub include_targets: bool,
    /// 振り分ける画像の並び順（仕分け中に変えると未処理の画像を並べ直す）
    pub sort_order: SortOrder,
    /// 削除フォルダ。未指定なら削除キーでファイルを動かさず、削除予定として記録する
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_folder: Option<PathBuf>,
    pub on_exit: OnExit,
    pub view_mode: ViewMode,
    pub accent: Accent,
    /// 先読みする枚数
    pub prefetch: usize,
    /// 起動時に更新を確認する
    pub check_updates: bool,
    /// 振り分け先リストにフォルダのパスを表示する（同名フォルダは非表示でもパスを出す）
    pub show_paths: bool,
}

impl Default for General {
    fn default() -> Self {
        General {
            source_dir: None,
            recent_sources: Vec::new(),
            include_subdirs: false,
            include_targets: false,
            sort_order: SortOrder::NameAsc,
            delete_folder: None,
            on_exit: OnExit::Confirm,
            view_mode: ViewMode::Sidebar,
            accent: Accent::Amber,
            prefetch: 4,
            check_updates: true,
            show_paths: true,
        }
    }
}

/// 振り分け以外の操作キー
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionKeys {
    pub skip: String,
    pub delete: String,
    pub undo: String,
    pub prev: String,
    pub next: String,
    /// 表示モード（サイドバー／全画面）の切り替え
    pub toggle_view: String,
    /// 振り分け先リストのパス表示の切り替え
    pub toggle_paths: String,
    /// 一覧表示の切り替え
    pub toggle_grid: String,
    /// 類似画像の確認画面の切り替え
    pub toggle_similar: String,
    /// 類似画像の確認画面で、選んだ画像だけを残す
    pub keep_only: String,
}

impl Default for ActionKeys {
    fn default() -> Self {
        ActionKeys {
            skip: "Space".into(),
            delete: "Delete".into(),
            undo: "Ctrl+Z".into(),
            prev: "Left".into(),
            next: "Right".into(),
            // 単独キーは振り分けに使えるよう空けておき、表示の切り替えは組み合わせキーにする
            toggle_view: "Ctrl+Shift+F".into(),
            toggle_paths: "Ctrl+Shift+P".into(),
            // Ctrl+Shift+G は WebView の検索と重なるので避ける
            toggle_grid: "Ctrl+Shift+L".into(),
            toggle_similar: "Ctrl+Shift+D".into(),
            // グループの残りをまとめて削除予定にするので、押し間違えにくい組み合わせキーにする
            keep_only: "Ctrl+Shift+K".into(),
        }
    }
}

/// 操作キーの名前（設定ファイルの [keys] のキー名）。`entries` と同じ順
const ACTION_NAMES: [&str; 10] = [
    "skip",
    "delete",
    "undo",
    "prev",
    "next",
    "toggle_view",
    "toggle_paths",
    "toggle_grid",
    "toggle_similar",
    "keep_only",
];

impl ActionKeys {
    /// 操作キーの一覧（名前、説明、キー）
    pub fn named(&self) -> Vec<(&'static str, &'static str, String)> {
        ACTION_NAMES.iter().zip(self.entries()).map(|(name, (label, key))| (*name, label, key.to_string())).collect()
    }

    /// 名前で操作キーを変える。名前が違えば false
    pub fn set(&mut self, name: &str, key: String) -> bool {
        match ACTION_NAMES.iter().zip(self.entries_mut()).find(|(n, _)| **n == name) {
            Some((_, slot)) => {
                *slot = key;
                true
            }
            None => false,
        }
    }

    pub fn names() -> &'static [&'static str] {
        &ACTION_NAMES
    }

    fn entries(&self) -> [(&'static str, &str); 10] {
        [
            ("スキップ", &self.skip),
            ("削除", &self.delete),
            ("取り消し", &self.undo),
            ("前の画像", &self.prev),
            ("次の画像", &self.next),
            ("表示モード切り替え", &self.toggle_view),
            ("パス表示の切り替え", &self.toggle_paths),
            ("一覧表示の切り替え", &self.toggle_grid),
            ("類似画像の確認", &self.toggle_similar),
            ("これだけ残す", &self.keep_only),
        ]
    }

    fn entries_mut(&mut self) -> [&mut String; 10] {
        [
            &mut self.skip,
            &mut self.delete,
            &mut self.undo,
            &mut self.prev,
            &mut self.next,
            &mut self.toggle_view,
            &mut self.toggle_paths,
            &mut self.toggle_grid,
            &mut self.toggle_similar,
            &mut self.keep_only,
        ]
    }
}

/// 振り分け先フォルダ
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub key: String,
    /// 表示名。省略時はフォルダ名
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub path: PathBuf,
    /// 類似画像の確認で、この振り分け先の画像（サブフォルダを含む）とも比べる。比べるだけで削除はしない
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub similar: bool,
}

impl Target {
    pub fn display_name(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned())
    }
}

/// 設定ファイルの形式のバージョン。既定値を変えたときの移行に使う
pub const CONFIG_VERSION: u32 = 2;

/// 仕分け元フォルダの履歴に残す件数
pub const RECENT_SOURCES_LIMIT: usize = 10;

fn legacy_version() -> u32 {
    0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 書いていない古いファイルは 0 として読み、[`Config::migrate`] で最新にそろえる
    #[serde(default = "legacy_version")]
    pub version: u32,
    pub general: General,
    pub keys: ActionKeys,
    pub targets: Vec<Target>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: CONFIG_VERSION,
            general: General::default(),
            keys: ActionKeys::default(),
            targets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// 保存できない
    Error,
    /// 保存はできるが注意が必要
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub severity: Severity,
    pub message: String,
    /// 問題のあるキー（正規形）。画面で該当行を強調するのに使う
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl Issue {
    fn error(message: String, key: Option<String>) -> Self {
        Issue { severity: Severity::Error, message, key }
    }
    fn warning(message: String, key: Option<String>) -> Self {
        Issue { severity: Severity::Warning, message, key }
    }
}

impl Config {
    /// キー表記を正規形にそろえ、空のパスを「未指定」に直す
    pub fn normalize(&mut self) {
        for k in self.keys.entries_mut() {
            if let Some(c) = KeyCombo::parse(k) {
                *k = c.to_string();
            }
        }
        for t in &mut self.targets {
            if let Some(c) = KeyCombo::parse(&t.key) {
                t.key = c.to_string();
            }
            t.name = t.name.trim().to_string();
        }
        let empty = |p: &Option<PathBuf>| p.as_ref().is_some_and(|p| p.as_os_str().is_empty());
        if empty(&self.general.delete_folder) {
            self.general.delete_folder = None;
        }
        if empty(&self.general.source_dir) {
            self.general.source_dir = None;
        }
        let mut recent: Vec<PathBuf> = Vec::new();
        for p in std::mem::take(&mut self.general.recent_sources) {
            if !p.as_os_str().is_empty() && !recent.contains(&p) {
                recent.push(p);
            }
        }
        recent.truncate(RECENT_SOURCES_LIMIT);
        self.general.recent_sources = recent;
        self.general.prefetch = self.general.prefetch.clamp(0, 16);
    }

    /// キーの重複・予約キーとの衝突・パスの問題を調べる
    pub fn validate(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        // 正規形のキー → 使っている場所
        let mut used: HashMap<String, Vec<String>> = HashMap::new();
        let mut check_key = |raw: &str, owner: String, issues: &mut Vec<Issue>| match KeyCombo::parse(raw) {
            None => issues.push(Issue::error(format!("{owner}のキー「{raw}」を解釈できません"), None)),
            Some(c) => {
                let s = c.to_string();
                if let Some(reason) = reserved_reason(&c) {
                    issues.push(Issue::warning(
                        format!("{owner}のキー {s} は予約されています（{reason}）。効かない場合があります"),
                        Some(s.clone()),
                    ));
                }
                used.entry(s).or_default().push(owner);
            }
        };
        for (label, key) in self.keys.entries() {
            check_key(key, format!("「{label}」"), &mut issues);
        }
        for t in &self.targets {
            check_key(&t.key, format!("振り分け先「{}」", t.display_name()), &mut issues);
        }
        let mut dups: Vec<_> = used.into_iter().filter(|(_, owners)| owners.len() > 1).collect();
        dups.sort();
        for (key, owners) in dups {
            issues.push(Issue::error(format!("キー {key} が重複しています: {}", owners.join("、")), Some(key)));
        }

        let delete_folder = self.general.delete_folder.as_deref();
        for t in &self.targets {
            let name = t.display_name();
            if t.path.as_os_str().is_empty() {
                issues.push(Issue::error(format!("振り分け先「{name}」のフォルダが指定されていません"), None));
                continue;
            }
            if !t.path.is_dir() {
                issues.push(Issue::warning(
                    format!("振り分け先「{name}」のフォルダが見つかりません: {}", t.path.display()),
                    None,
                ));
            }
            if delete_folder.is_some_and(|d| same_path(d, &t.path)) {
                issues.push(Issue::error(format!("振り分け先「{name}」が削除フォルダと同じです"), None));
            }
        }
        if let Some(d) = delete_folder {
            if !d.is_dir() {
                issues.push(Issue::warning(format!("削除フォルダが見つかりません: {}", d.display()), None));
            }
        }
        issues
    }

    /// 仕分け元として使ったフォルダを前回の仕分け元にし、履歴の先頭に置く
    pub fn remember_source(&mut self, dir: &Path) {
        self.general.source_dir = Some(dir.to_path_buf());
        self.general.recent_sources.retain(|p| p != dir);
        self.general.recent_sources.insert(0, dir.to_path_buf());
        self.general.recent_sources.truncate(RECENT_SOURCES_LIMIT);
    }

    /// 履歴から外す。前回の仕分け元だった場合は、残った履歴の先頭を前回の仕分け元にする
    pub fn forget_source(&mut self, dir: &Path) {
        self.general.recent_sources.retain(|p| p != dir);
        if self.general.source_dir.as_deref() == Some(dir) {
            self.general.source_dir = self.general.recent_sources.first().cloned();
        }
    }

    pub fn has_errors(issues: &[Issue]) -> bool {
        issues.iter().any(|i| i.severity == Severity::Error)
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (dunce::canonicalize(a), dunce::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

const HEADER: &str = "\
# Lumiwake の設定ファイル
# アプリの設定画面から変更すると、このファイルは上書きされます（コメントは保持されません）。
# 手で編集した場合は、設定画面の「ファイルから再読み込み」かアプリの再起動で反映されます。
#
# キーの書き方: \"1\"、\"A\"、\"Ctrl+1\"、\"Shift+Alt+F2\"、\"Space\"、\"Delete\"、\"Left\"、\"Num1\"（テンキー）など
# sort_order: \"name_asc\" / \"name_desc\"（ファイル名）、\"modified_asc\" / \"modified_desc\"（更新日時）、
#   \"taken_asc\" / \"taken_desc\"（撮影日時）、\"size_asc\" / \"size_desc\"（ファイルサイズ）。asc は昇順、desc は降順
# on_exit: \"confirm\"（終了時に完全削除するか確認）/ \"delete\"（確認せずに完全削除）
# delete_folder を書かない場合、削除キーではファイルを動かさず「削除予定」として記録します。
# recent_sources: 最近使った仕分け元フォルダ（新しい順、10 件まで）。開始画面で選べます。
#
# 振り分け先の例:
# [[targets]]
# key = \"1\"
# name = \"風景\"
# path = \"/home/me/Pictures/風景\"

";

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("設定ファイルを読み込めません（{path}）: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("設定ファイルの書式に誤りがあります（{path}）: {message}")]
    Parse { path: PathBuf, message: String },
    #[error("設定ファイルに書き込めません（{path}）: {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error("設定に誤りがあるため保存できません: {0}")]
    Invalid(String),
}

pub fn parse(text: &str, path: &Path) -> Result<Config, ConfigError> {
    let mut config: Config =
        toml::from_str(text).map_err(|e| ConfigError::Parse { path: path.to_path_buf(), message: e.to_string() })?;
    config.normalize();
    config.migrate();
    Ok(config)
}

impl Config {
    /// 古い形式の設定を最新にそろえる（次に保存したときにファイルへ反映される）
    pub fn migrate(&mut self) {
        if self.version < 2 {
            // 履歴ができる前の設定では、前回の仕分け元を履歴の 1 件目にする
            if self.general.recent_sources.is_empty() {
                self.general.recent_sources.extend(self.general.source_dir.clone());
            }
        }
        if self.version < 1 {
            // v0 の既定だった単独キー F は振り分けに使いたいので、組み合わせキーへ移す。
            // 自分で別のキーに変えていた場合はそのまま
            if self.keys.toggle_view == "F" {
                self.keys.toggle_view = ActionKeys::default().toggle_view;
            }
        }
        self.version = CONFIG_VERSION;
    }
}

pub fn to_toml(config: &Config) -> String {
    let body = toml::to_string_pretty(config).expect("設定は常に TOML に変換できる");
    format!("{HEADER}{body}")
}

/// 設定ファイルを読み込む。ファイルがなければ既定値で作成する。
pub fn load_or_create(path: &Path) -> Result<Config, ConfigError> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text, path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let config = Config::default();
            write_file(path, &config)?;
            Ok(config)
        }
        Err(source) => Err(ConfigError::Read { path: path.to_path_buf(), source }),
    }
}

/// 正規化・検証してから書き込む。エラーがあれば書き込まない。
pub fn save(path: &Path, config: &Config) -> Result<(Config, Vec<Issue>), ConfigError> {
    let mut config = config.clone();
    config.normalize();
    let issues = config.validate();
    if Config::has_errors(&issues) {
        let messages: Vec<_> =
            issues.iter().filter(|i| i.severity == Severity::Error).map(|i| i.message.clone()).collect();
        return Err(ConfigError::Invalid(messages.join(" / ")));
    }
    write_file(path, &config)?;
    Ok((config, issues))
}

/// ファイルを読み直して一部の項目だけを書き換える（前回の仕分け元・表示モードなど）。
/// 手で編集した内容をメモリ上の古い設定で上書きしないよう、必ずファイルの内容を土台にする。
/// ファイルに誤りがある場合は何も書き込まない。
pub fn update_file(path: &Path, patch: impl FnOnce(&mut Config)) -> Result<Config, ConfigError> {
    let mut config = load_or_create(path)?;
    patch(&mut config);
    save(path, &config).map(|(c, _)| c)
}

/// 一時ファイルに書いてから置き換え、書き込み途中で壊れないようにする
fn write_file(path: &Path, config: &Config) -> Result<(), ConfigError> {
    let err = |source| ConfigError::Write { path: path.to_path_buf(), source };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(err)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, to_toml(config)).map_err(err)?;
    std::fs::rename(&tmp, path).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(key: &str, name: &str, path: &Path) -> Target {
        Target { key: key.into(), name: name.into(), path: path.to_path_buf(), similar: false }
    }

    #[test]
    fn default_config_roundtrips_through_toml() {
        let c = Config::default();
        let text = to_toml(&c);
        assert!(text.starts_with("# Lumiwake"));
        assert_eq!(parse(&text, Path::new("x")).unwrap(), c);
    }

    #[test]
    fn parses_hand_written_toml_and_normalizes_keys() {
        let text = r#"
            [general]
            delete_folder = ""
            on_exit = "delete"

            [keys]
            undo = "z+ctrl"

            [[targets]]
            key = "shift+ctrl+1"
            path = "/photos/風景"
        "#;
        let c = parse(text, Path::new("x")).unwrap();
        assert_eq!(c.general.delete_folder, None, "空文字は未指定");
        assert_eq!(c.general.on_exit, OnExit::Delete);
        assert_eq!(c.general.sort_order, SortOrder::NameAsc, "書いていなければファイル名順");
        assert_eq!(c.keys.skip, "Space", "書いていない項目は既定値");
        assert_eq!(c.keys.undo, "Ctrl+Z");
        assert_eq!(c.targets[0].key, "Ctrl+Shift+1");
        assert_eq!(c.targets[0].display_name(), "風景");
    }

    #[test]
    fn old_files_are_migrated_to_the_new_toggle_key() {
        // v0（version なし）で既定のまま F になっている
        let c = parse("[keys]\ntoggle_view = \"F\"\n", Path::new("x")).unwrap();
        assert_eq!(c.version, CONFIG_VERSION);
        assert_eq!(c.keys.toggle_view, "Ctrl+Shift+F");
        assert_eq!(c.keys.toggle_paths, "Ctrl+Shift+P", "新しい項目は既定値");
        assert!(c.general.show_paths);

        // 自分で変えていたキーはそのまま
        let c = parse("[keys]\ntoggle_view = \"Alt+V\"\n", Path::new("x")).unwrap();
        assert_eq!(c.keys.toggle_view, "Alt+V");

        // 最新の形式で F を選んでいる場合は変えない
        let c = parse("version = 1\n[keys]\ntoggle_view = \"F\"\n", Path::new("x")).unwrap();
        assert_eq!(c.keys.toggle_view, "F");
    }

    #[test]
    fn old_files_seed_recent_sources_from_the_last_source() {
        let c = parse("version = 1\n[general]\nsource_dir = \"/photos/inbox\"\n", Path::new("x")).unwrap();
        assert_eq!(c.general.recent_sources, vec![PathBuf::from("/photos/inbox")]);

        // 最新の形式で履歴を空にしていれば、そのまま
        let c = parse("version = 2\n[general]\nsource_dir = \"/photos/inbox\"\n", Path::new("x")).unwrap();
        assert!(c.general.recent_sources.is_empty());
    }

    #[test]
    fn recent_sources_keep_newest_first_without_duplicates() {
        let mut c = Config::default();
        for i in 0..RECENT_SOURCES_LIMIT + 2 {
            c.remember_source(&PathBuf::from(format!("/photos/{i}")));
        }
        let last = RECENT_SOURCES_LIMIT + 1;
        assert_eq!(c.general.recent_sources.len(), RECENT_SOURCES_LIMIT, "古いものから押し出される");
        assert_eq!(c.general.recent_sources[0], PathBuf::from(format!("/photos/{last}")));
        assert_eq!(c.general.source_dir, Some(PathBuf::from(format!("/photos/{last}"))));

        // もう一度使ったフォルダは先頭へ移り、重複しない
        c.remember_source(Path::new("/photos/5"));
        assert_eq!(c.general.recent_sources[0], PathBuf::from("/photos/5"));
        assert_eq!(c.general.recent_sources.iter().filter(|p| p.ends_with("5")).count(), 1);
        assert_eq!(c.general.recent_sources.len(), RECENT_SOURCES_LIMIT);
    }

    #[test]
    fn forgetting_the_last_source_falls_back_to_the_next_one() {
        let mut c = Config::default();
        c.remember_source(Path::new("/a"));
        c.remember_source(Path::new("/b"));
        c.forget_source(Path::new("/a"));
        assert_eq!(c.general.recent_sources, vec![PathBuf::from("/b")]);
        assert_eq!(c.general.source_dir, Some(PathBuf::from("/b")), "前回の仕分け元は変わらない");

        c.forget_source(Path::new("/b"));
        assert!(c.general.recent_sources.is_empty());
        assert_eq!(c.general.source_dir, None);
    }

    #[test]
    fn hand_written_recent_sources_are_cleaned_up() {
        let mut list: Vec<String> = (0..RECENT_SOURCES_LIMIT + 3).map(|i| format!("\"/p/{i}\"")).collect();
        list.insert(1, "\"\"".into());
        list.insert(2, "\"/p/0\"".into());
        let text = format!("version = 2\n[general]\nrecent_sources = [{}]\n", list.join(", "));
        let c = parse(&text, Path::new("x")).unwrap();
        assert_eq!(c.general.recent_sources.len(), RECENT_SOURCES_LIMIT);
        assert_eq!(c.general.recent_sources[..2], [PathBuf::from("/p/0"), PathBuf::from("/p/1")], "空と重複は除く");
    }

    #[test]
    fn parses_sort_order() {
        let c = parse("[general]\nsort_order = \"taken_desc\"\n", Path::new("x")).unwrap();
        assert_eq!(c.general.sort_order, SortOrder::TakenDesc);
        assert!(to_toml(&c).contains("sort_order = \"taken_desc\""));
        assert!(matches!(parse("[general]\nsort_order = \"random\"", Path::new("x")), Err(ConfigError::Parse { .. })));
    }

    #[test]
    fn syntax_errors_are_reported() {
        assert!(matches!(parse("[general\n", Path::new("x")), Err(ConfigError::Parse { .. })));
        assert!(matches!(parse("[general]\non_exit = \"never\"", Path::new("x")), Err(ConfigError::Parse { .. })));
    }

    #[test]
    fn action_names_match_the_toml_keys() {
        // 名前は設定ファイルの [keys] のキー名と同じ（MCP からはこの名前で指定する）
        let table = toml::Value::try_from(ActionKeys::default()).unwrap();
        let mut in_toml: Vec<&str> = table.as_table().unwrap().keys().map(String::as_str).collect();
        let mut names = ActionKeys::names().to_vec();
        in_toml.sort();
        names.sort();
        assert_eq!(names, in_toml);
        let mut keys = ActionKeys::default();
        assert!(keys.set("skip", "Ctrl+Space".into()));
        assert_eq!(keys.skip, "Ctrl+Space");
        assert!(!keys.set("jump", "J".into()));
        assert_eq!(keys.named()[0], ("skip", "スキップ", "Ctrl+Space".to_string()));
    }

    #[test]
    fn target_similar_defaults_to_false_and_is_written_only_when_true() {
        let c = parse("[[targets]]\nkey = \"1\"\npath = \"/a\"\n", Path::new("x")).unwrap();
        assert!(!c.targets[0].similar, "書いていなければ含めない");
        assert!(!to_toml(&c).contains("\nsimilar ="), "false は書き出さない");
        let c = parse("[[targets]]\nkey = \"1\"\npath = \"/a\"\nsimilar = true\n", Path::new("x")).unwrap();
        assert!(c.targets[0].similar);
        assert!(to_toml(&c).contains("\nsimilar = true"));
    }

    #[test]
    fn toggle_grid_defaults_and_is_checked_for_duplicates() {
        // 項目のない既存の設定ファイルは既定値で補う
        let c = parse("[keys]\ntoggle_view = \"Alt+V\"\n", Path::new("x")).unwrap();
        assert_eq!(c.keys.toggle_grid, "Ctrl+Shift+L");
        // 振り分けキーとの重複を検出する
        let dir = tempfile::tempdir().unwrap();
        let mut c = Config { targets: vec![target("1", "風景", dir.path())], ..Default::default() };
        c.keys.toggle_grid = "1".into();
        let issues = c.validate();
        assert!(issues.iter().any(|i| i.key.as_deref() == Some("1") && i.message.contains("一覧表示の切り替え")));
    }

    #[test]
    fn include_targets_defaults_to_off_and_round_trips() {
        // 項目のない既存の設定ファイルでは、今までどおり振り分け先を読み込まない
        let c = parse("[general]\ninclude_subdirs = true\n", Path::new("x")).unwrap();
        assert!(!c.general.include_targets);
        assert!(!Config::default().general.include_targets);
        let mut c = Config::default();
        c.general.include_targets = true;
        let text = toml::to_string(&c).unwrap();
        assert!(text.contains("include_targets = true"), "{text}");
        assert!(parse(&text, Path::new("x")).unwrap().general.include_targets);
    }

    #[test]
    fn toggle_similar_and_keep_only_default_and_are_checked_for_duplicates() {
        // 項目のない既存の設定ファイルは既定値で補う
        let c = parse("[keys]\ntoggle_view = \"Alt+V\"\n", Path::new("x")).unwrap();
        assert_eq!((c.keys.toggle_similar.as_str(), c.keys.keep_only.as_str()), ("Ctrl+Shift+D", "Ctrl+Shift+K"));
        assert!(Config::default().validate().is_empty(), "既定のキーどうしは重ならず、予約キーでもない");
        // ほかのキーとの重複を検出する
        let dir = tempfile::tempdir().unwrap();
        let mut c = Config { targets: vec![target("1", "風景", dir.path())], ..Default::default() };
        c.keys.toggle_similar = "1".into();
        c.keys.keep_only = c.keys.undo.clone();
        let issues = c.validate();
        assert!(issues.iter().any(|i| i.key.as_deref() == Some("1") && i.message.contains("類似画像の確認")));
        assert!(issues.iter().any(|i| i.key.as_deref() == Some("Ctrl+Z") && i.message.contains("これだけ残す")));
        // TOML に書き出して読み直しても同じ
        let text = toml::to_string(&Config::default()).unwrap();
        assert!(text.contains("toggle_similar = \"Ctrl+Shift+D\"") && text.contains("keep_only = \"Ctrl+Shift+K\""));
    }

    #[test]
    fn detects_duplicate_and_reserved_keys() {
        let dir = tempfile::tempdir().unwrap();
        let c = Config {
            targets: vec![
                target("1", "風景", dir.path()),
                target("1", "人物", dir.path()),
                target("Space", "後で", dir.path()),
                target("F5", "再読込", dir.path()),
                target("Ctrl+?", "変", dir.path()),
            ],
            ..Default::default()
        };
        let issues = c.validate();
        let errors: Vec<_> = issues.iter().filter(|i| i.severity == Severity::Error).collect();
        assert!(errors.iter().any(|i| i.key.as_deref() == Some("1")));
        assert!(errors.iter().any(|i| i.key.as_deref() == Some("Space")), "操作キーとの重複も検出");
        assert!(errors.iter().any(|i| i.message.contains("Ctrl+?")));
        assert!(issues.iter().any(|i| i.severity == Severity::Warning && i.key.as_deref() == Some("F5")));
    }

    #[test]
    fn detects_path_problems() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Config::default();
        c.general.delete_folder = Some(dir.path().to_path_buf());
        c.targets = vec![
            target("1", "削除と同じ", dir.path()),
            target("2", "ない", &dir.path().join("missing")),
            target("3", "空", Path::new("")),
        ];
        let issues = c.validate();
        assert!(issues.iter().any(|i| i.severity == Severity::Error && i.message.contains("削除フォルダと同じ")));
        assert!(issues.iter().any(|i| i.severity == Severity::Warning && i.message.contains("見つかりません")));
        assert!(issues.iter().any(|i| i.severity == Severity::Error && i.message.contains("指定されていません")));
    }

    #[test]
    fn load_creates_default_file_and_save_writes_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/config.toml");
        let mut c = load_or_create(&path).unwrap();
        assert_eq!(c, Config::default());
        assert!(path.exists());

        c.targets.push(target("ctrl+2", "人物", dir.path()));
        let (saved, _) = save(&path, &c).unwrap();
        assert_eq!(saved.targets[0].key, "Ctrl+2");
        assert_eq!(load_or_create(&path).unwrap(), saved);
    }

    #[test]
    fn update_file_keeps_hand_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let in_memory = load_or_create(&path).unwrap();
        // アプリの起動中に手で編集された
        let mut edited = in_memory.clone();
        edited.targets.push(target("5", "手で追加", dir.path()));
        std::fs::write(&path, to_toml(&edited)).unwrap();

        let updated = update_file(&path, |c| c.general.view_mode = ViewMode::Focus).unwrap();
        assert_eq!(updated.general.view_mode, ViewMode::Focus);
        assert_eq!(updated.targets.len(), 1, "手で追加した振り分け先が残る");
        assert_eq!(load_or_create(&path).unwrap(), updated);
    }

    #[test]
    fn update_file_does_not_touch_broken_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[general\n").unwrap();
        assert!(update_file(&path, |c| c.general.view_mode = ViewMode::Focus).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[general\n");
    }

    #[test]
    fn save_refuses_invalid_config_and_keeps_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let before = load_or_create(&path).unwrap();
        let mut c = before.clone();
        c.keys.skip = "Delete".into(); // 削除キーと重複
        assert!(matches!(save(&path, &c), Err(ConfigError::Invalid(_))));
        assert_eq!(load_or_create(&path).unwrap(), before);
    }
}
