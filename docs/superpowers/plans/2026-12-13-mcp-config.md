# AI（MCP）から設定の最適化を任せる（Issue #30）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 振り分けた回数を記録し、`lumiwake --mcp`（stdio の MCP サーバー）から AI が設定（振り分け先・キー）を読み、検証を通した変更を書けるようにする。起動中のアプリは設定ファイルの変更に気づいて読み直し、画面の保存で AI の変更を消さない。

**Architecture:** 回数は `src-tauri/src/usage.rs` の `UsageLog`（振り分け先のパス × 日の件数、`app_data_dir()/usage.json`）に記録し、`commands.rs` の移動・同名ファイルの確認・取り消しで増減する。MCP は `src-tauri/src/mcp/`（`tools.rs` に Tauri 抜きで動くツール本体、`server.rs` に `rmcp` の stdio サーバー）に置き、`main.rs` で `--mcp` を見て分岐する。アプリは設定ファイルの更新日時を覚えておき、外部の変更を検出して画面へ知らせ、変更後の保存を断る。

**Tech Stack:** Rust（Tauri 2、`rmcp` 3 系・`schemars`・`tokio`・`chrono`・`dirs` を追加）、TypeScript + vitest、Astro Starlight

**Spec:** `docs/superpowers/specs/2026-12-13-mcp-config-design.md`

## Global Constraints

- AI（MCP）には画像ファイルの移動・削除・仕分け元の読み込みをさせない。MCP のツールが書くのは設定ファイルと `config.toml.bak` だけ。回数の記録は読むだけ
- 設定ファイルへの書き込みは、画面から保存するときと同じ `config::save`（正規化と検証）を通す。エラーがあれば書かずに理由を返す。警告は書いたうえで返す
- 書く前に、変更前の設定ファイルの中身を同じフォルダの `config.toml.bak` に残す（ファイルがまだなければ作らない）
- 識別子 `io.github.laplusdestiny.lumiwake`。設定は `<config_dir>/<識別子>/config.toml`、回数は `<data_dir>/<識別子>/usage.json`（Tauri の `app_config_dir()` / `app_data_dir()` と同じ場所）
- 回数: 振り分け先のパス × ローカル日付（`YYYY-MM-DD`）。書き出しは 20 件ごと（`SAVE_EVERY = 20`）・仕分け元の切り替え時・終了時・更新を入れる前。730 日（`KEEP_DAYS = 730`）より前の日は書き出すときに捨てる。一時ファイル経由で置き換え、失敗しても仕分けは止めない
- 文言（そのまま使う）:
  - 外部の変更を読み直したとき: `設定ファイルが変更されたので読み直しました`
  - 設定画面で編集中に検出したとき: `設定ファイルが外部で変更されました。保存する前に「ファイルから再読み込み」で読み直してください`
  - 変更後に画面から保存しようとしたとき（Rust のエラー）: `設定ファイルが外部で変更されています。ファイルから再読み込みしてから保存してください`
- 依存は `rmcp`（`server`・`transport-io`・`macros`）、`schemars`（`rmcp` が使う版）、`tokio`（`rt`・`io-std`・`macros`）、`chrono`（`clock`）、`dirs`（Tauri が使っているのと同じメジャー版。`cargo tree -i dirs` で確かめる）。版は実装時に公式ドキュメント・docs.rs で確かめる
- テストの設定ファイル・記録・画像は一時ディレクトリだけ
- コミットごとに `cargo fmt --check`・`cargo clippy --all-targets -- -D warnings`・`cargo test`、フロントを変えたら `npm run typecheck`・`npm test`
- コミットメッセージは既存の形式、末尾に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`
- 節目（タスク 2・4・6・8 の後）に Issue #30 の本文のチェックリストとコメントを更新する

## Review Focus

1. 同名ファイルの確認で「上書き」→ 取り消し → もう一度振り分け → 回数は 1（二重にも負にもならない）。Task 2 のテストで確かめる
2. 日付をまたいで、前日に振り分けた画像を今日取り消す → 前日の件数が 1 減る（今日の件数は減らない・負にならない）。Task 1 のテストで確かめる
3. AI が今ある 2 つの振り分け先のキーを入れ替える（`1`⇔`2`）→ 途中の重複で失敗せず書ける。`update_target` を 1 つずつ使うと重複エラーになる。Task 4 のテストで確かめる
4. 設定ファイルがまだない状態で MCP から `add_target` → 既定の設定に足して作る（`.bak` は作らない）。Task 4 のテストで確かめる
5. アプリが自分で書いた設定（画面の保存・前回の仕分け元の自動保存）を「外部の変更」と誤検出しない。Task 3 のテストで確かめる

---

## File Structure

| ファイル | 役割 |
| --- | --- |
| `src-tauri/src/usage.rs`（新規） | `UsageLog`: 振り分けた回数の記録・取り消し・集計・読み書き |
| `src-tauri/src/state.rs`（変更） | `usage: Arc<UsageLog>`、設定ファイルの更新日時の記録と比較 |
| `src-tauri/src/commands.rs`（変更） | 移動・同名ファイルの確認・取り消しで回数を増減、書き出し、保存時の外部変更の確認、外部変更の確認コマンド |
| `src-tauri/src/lib.rs`（変更） | 回数の保存先、設定ファイルの見張り（数秒ごと）とイベント |
| `src-tauri/src/config/keys.rs`（変更） | 予約キーの一覧を外から取れるようにする |
| `src-tauri/src/mcp/mod.rs`・`paths.rs`・`tools.rs`・`server.rs`（新規） | MCP のモード |
| `src-tauri/src/main.rs`（変更） | `--mcp` の分岐 |
| `src-tauri/tests/mcp_stdio.rs`（新規） | 実行ファイルを `--mcp` で起動する結合テスト（unix のみ） |
| `src/main.ts`・`src/views/settings.ts`・`src/api.ts`（変更） | 外部変更のイベントを受けて読み直す・知らせる |
| `site/src/content/docs/guides/mcp.md`・`en/guides/mcp.md`（新規）、`site/astro.config.mjs`、要件定義書、引き継ぎメモ（変更） | ドキュメント |

---

### Task 1: 振り分けた回数の記録 `UsageLog`

**Files:** Create `src-tauri/src/usage.rs`（`lib.rs` に `pub mod usage;`）、`Cargo.toml` に `chrono`

**Interfaces:**
- Produces:
```rust
pub const SAVE_EVERY: usize = 20;
pub const KEEP_DAYS: i64 = 730;
pub fn today() -> chrono::NaiveDate;            // ローカル日付
pub struct UsageLog { /* file, Mutex<Inner>, saving: Mutex<()> */ }
impl UsageLog {
    pub fn new(file: PathBuf) -> Self;          // まだ読まない
    /// 画像 `item`（元の場所）を振り分け先 `target` へ振り分けた。同じ `item` がすでに数えてあれば何もしない
    pub fn record_move(&self, item: &Path, target: &Path, day: NaiveDate);
    /// `item` の振り分けを取り消した。数えた日の件数から 1 引く（数えていなければ何もしない）
    pub fn undo_move(&self, item: &Path);
    pub fn unsaved(&self) -> usize;
    pub fn save(&self, today: NaiveDate) -> std::io::Result<()>;   // 730 日より前を捨てて書き出す。変更がなければ書かない
    /// 振り分け先ごとの件数と最後に振り分けた日。`since` 以降（含む）の日だけ数える。None は全期間
    pub fn counts(&self, since: Option<NaiveDate>) -> HashMap<PathBuf, TargetUsage>;
}
#[derive(Debug, Clone, PartialEq, Eq)] pub struct TargetUsage { pub count: u32, pub last_day: Option<NaiveDate> }
```
- 「数えた画像」（`item` → (target, day)）はこの起動中だけメモリに持つ（取り消しのため）。保存するのは日ごとの件数だけ
- 読み込みは最初に必要になったときに 1 回だけ。ない・壊れている・形式違いは空。JSON は `{"version":1,"days":{"YYYY-MM-DD":{"<path>":<count>}}}`

- [ ] **Step 1: 失敗するテスト（`usage.rs` の tests。日付は `NaiveDate::from_ymd_opt` で固定）**
```rust
#[test] fn counts_moves_per_target_and_day() { /* a へ 2 件（12/1・12/2）、b へ 1 件 → counts(None) で a=2（last 12/2）、b=1。counts(Some(12/2)) で a=1、b なし */ }
#[test] fn undo_takes_the_count_back_from_the_day_it_was_counted() { /* 12/1 に記録 → undo_move → a は 0（項目ごと消える）。12/1 の記録を 12/2 に取り消しても 12/2 は増減しない */ }
#[test] fn recording_the_same_item_twice_counts_once_and_unknown_undo_is_ignored() { /* record 2 回 → 1。数えていない item の undo → 変化なし・負にならない */ }
#[test] fn saves_and_loads_counts() { /* save → 同じファイルで new → counts が同じ。保存しても「数えた画像」は持ち越さない（新しい log で undo しても減らない） */ }
#[test] fn broken_or_missing_files_start_empty() { /* なし・"壊れた"・version 違い → 空、パニックしない */ }
#[test] fn drops_days_older_than_730_days_when_saving() { /* 2024-01-01 と 2026-12-01 を記録 → save(today=2026-12-13) → 読み直すと 2024-01-01 の分だけない */ }
#[test] fn saves_only_when_changed_and_counts_unsaved() { /* unsaved: record 3 → 3、save → 0、save 2 回目はファイルを消しておいても作られない */ }
#[test] fn save_fails_quietly_when_the_folder_is_unwritable() { /* 親がファイル → Err、counts は使える */ }
```
- [ ] **Step 2: RED** — `cd src-tauri && cargo test usage::`（コンパイルエラー）
- [ ] **Step 3: 実装**（#21 の `similar/store.rs` と同じ作り: 初回読み込み・一時ファイル経由・書き出しの直列化）
- [ ] **Step 4: GREEN** — `cargo test`
- [ ] **Step 5: コミット** — `Feat: 振り分けた回数を記録する UsageLog を用意する`

---

### Task 2: 振り分け・取り消しで回数を増減し、書き出す

**Files:** `src-tauri/src/state.rs`、`src-tauri/src/commands.rs`、`src-tauri/src/lib.rs`、`src-tauri/src/protocol.rs`（テストの `AppState::new`）

**Interfaces:**
- Consumes: Task 1 の `UsageLog`
- Produces: `AppState::new(config_path, cache_path, usage_path)`、`pub usage: Arc<UsageLog>`、`AppState::save_usage(&self)`（失敗は `eprintln!`）
- 増やす: `perform` の `Move` で結果が `Outcome::Done` かつ画像の状態が `Moved { .. }` になったとき（`target` は設定の振り分け先のパス）。`resolve_conflict` で、確認していた振り分け先（`pending_conflict().dir` を解決前に控える）への移動になったとき（「上書き」「両方残す」）
- 減らす: `undo` の前に `recent_history(1)` を見て、それが `HistoryKind::Move` で、取り消し後にその画像が `Moved` でなくなっていたら `undo_move(画像の元の場所)`
- 書き出す: `unsaved() >= SAVE_EVERY` のとき（増やした直後）、`start_session`（切り替え時）、`exit_app`、`save_similar_cache`（更新を入れる前）

- [ ] **Step 1: 失敗するテスト（commands.rs の tests。Fixture に usage の保存先を足し、`f.state().usage.counts(None)` で確かめる）**
```rust
#[test] fn moves_are_counted_per_target() { /* Move 0 を 2 回、Move 1 を 1 回 → a=2, b=1。Skip・Delete は数えない */ }
#[test] fn undoing_a_move_takes_the_count_back() { /* Move 0 → undo → a なし。Delete → undo は回数に影響しない */ }
#[test] fn conflict_moves_are_counted_once_even_after_undo_and_retry() { /* a に同名を置く → Move 0 で確認待ち（まだ 0）→ Overwrite で 1 → undo で 0 → もう一度 Move 0 → KeepBoth で 1 */ }
#[test] fn keep_existing_and_skip_in_a_conflict_are_not_counted() { /* KeepExisting・Skip → 0 */ }
#[test] fn usage_is_saved_on_exit_and_switch() { /* Move 1 件 → save_similar_cache（終了前と同じ書き出し）→ 作り直したアプリで counts に残る。start_session の切り替えでも書かれる */ }
```
- [ ] **Step 2: RED** — `cargo test`（コンパイルエラー）
- [ ] **Step 3: 実装**（`lib.rs`: `app.path().app_data_dir()?.join("usage.json")`）
- [ ] **Step 4: GREEN** — `cargo test`、clippy
- [ ] **Step 5: コミット** — `Feat: 振り分けと取り消しで振り分けた回数を記録する`。Issue #30 にコメント（回数の記録まで）

---

### Task 3: 設定ファイルの外部変更を検出する

**Files:** `src-tauri/src/state.rs`、`src-tauri/src/commands.rs`、`src-tauri/src/lib.rs`、`src/api.ts`、`src/main.ts`、`src/views/settings.ts`、テスト各所

**Interfaces:**
- Produces (Rust):
  - `AppState` に設定ファイルの更新日時（アプリが最後に読んだ／書いた時点）を持つ。`fn remember_config_stamp(&self)`（今のファイルの更新日時を記録）、`pub fn config_changed_externally(&self) -> bool`（今の更新日時が記録と違うか。ファイルがない場合は変わっていない扱い）
  - アプリが書く・読むところ（`AppState::new`・`save_config`・`reload_config`・`remember`・`update_file` を使う自動保存）の後で `remember_config_stamp`
  - `save_config`: 書く前に `config_changed_externally()` なら書かずにエラー（Global Constraints の文言）
  - `#[tauri::command] pub fn config_changed(state) -> bool`（画面が尋ねる用）
  - `lib.rs` の `setup`: 2 秒ごとに `config_changed_externally()` を確かめ、true なら `lumiwake://config-changed` を送る（同じ変更で何度も送らないよう、送ったときの更新日時を覚える）
- Produces (TS): `api.configChanged()`、`settings.ts` に `export function hasUnsavedChanges(): boolean`
- 画面（`main.ts`）: `lumiwake://config-changed` を受けたら、設定画面で未保存の変更があれば警告のトースト（文言）だけ。なければ `api.reloadConfig()` で読み直し、`store.config` を差し替えてトースト（文言）

- [ ] **Step 1: 失敗するテスト**
  - Rust: `external_edits_are_detected_and_block_saving`（外から書き換えて更新日時を進める → `config_changed_externally()` が true、`save_config` がエラーで、ファイルは外の内容のまま → `reload_config` 後は false で保存できる）、`the_apps_own_writes_are_not_external`（`save_config`・`set_view_mode` などの自動保存・`reload_config` の後は false）
  - TS（`main.test.ts`）: 「設定ファイルの変更を受けたら読み直して知らせる」「設定画面で編集中なら読み直さずに知らせる」（`settings.test.ts` で `hasUnsavedChanges` が編集で true、保存・元に戻すで false）
- [ ] **Step 2: RED** — `cargo test`、`npx vitest run src/main.test.ts src/views/settings.test.ts`
- [ ] **Step 3: 実装**
- [ ] **Step 4: GREEN** — `cargo test`、clippy、`npm run typecheck && npm test`
- [ ] **Step 5: コミット** — `Feat: 設定ファイルの外部での変更に気づいて読み直し、上書きしない`

---

### Task 4: MCP のツール本体（Tauri なしで動く）

**Files:** Create `src-tauri/src/mcp/mod.rs`・`paths.rs`・`tools.rs`（`lib.rs` に `pub mod mcp;`）、`src-tauri/src/config/keys.rs`（予約キーの一覧）、`Cargo.toml` に `dirs`

**Interfaces:**
- Consumes: Task 1 の `UsageLog::counts`・`today`、`config::{parse, save, Config, Target}`、`config::keys`
- Produces:
```rust
// config/keys.rs
pub fn reserved_keys() -> Vec<(String, &'static str)>;   // (キー, 理由)。reserved_reason と同じ表から作る（表を 1 か所にする）
// mcp/paths.rs
pub const IDENTIFIER: &str = "io.github.laplusdestiny.lumiwake";
pub struct Paths { pub config: PathBuf, pub usage: PathBuf }
pub fn default_paths() -> Option<Paths>;                  // dirs::config_dir()/ID/config.toml、dirs::data_dir()/ID/usage.json
// mcp/tools.rs（すべて serde で JSON にできる型を返す。エラーは利用者向けの日本語の String）
pub struct TargetRef { pub path: Option<String>, pub key: Option<String> }   // どちらか一方で振り分け先を指す（キーは正規化して比べる）
pub fn get_config(p: &Paths) -> Result<ConfigView, String>;
pub fn get_usage(p: &Paths, days: Option<u32>, today: NaiveDate) -> Result<UsageView, String>;
pub fn list_keys(p: &Paths) -> Result<KeysView, String>;
pub fn add_target(p: &Paths, path: String, key: String, name: Option<String>, position: Option<usize>) -> Result<Change, String>;
pub fn remove_target(p: &Paths, target: TargetRef) -> Result<Change, String>;
pub fn reorder_targets(p: &Paths, order: Vec<TargetRef>) -> Result<Change, String>;  // すべての振り分け先をちょうど 1 回ずつ
pub fn update_target(p: &Paths, target: TargetRef, key: Option<String>, name: Option<String>, similar: Option<bool>) -> Result<Change, String>;
pub fn set_action_key(p: &Paths, action: String, key: String) -> Result<Change, String>;  // action は [keys] のキー名（skip など）
pub fn apply_keymap(p: &Paths, assignments: Vec<(TargetRef, String)>) -> Result<Change, String>;
pub struct Change { pub config: ConfigView, pub warnings: Vec<String> }
```
- `ConfigView`: 振り分け先（順番・キー・表示名・パス・`similar`）、操作キー（名前と説明とキー）、削除フォルダ、検証の結果（エラーと警告）
- `UsageView`: 期間（開始日〜今日、全期間なら null）、今の振り分け先ごとの件数・最後に振り分けた日（順番・キー・表示名付き。回数 0 も出す）、設定にない振り分け先の件数（パスと件数）
- `KeysView`: キーの書き方の説明（`Ctrl+Shift+Alt+キー`、使えるキー名の一覧）、予約キー（`reserved_keys`）、今使われているキー（誰が使っているか）
- 変更系の共通の流れ: 設定ファイルを読む（なければ既定の設定）→ 変更 → 正規化・検証（エラーなら書かずに `Err(エラーの文言をまとめたもの)`）→ ファイルがあれば中身を `config.toml.bak` に写す → `config::save` → 書いた設定と警告を返す
- `add_target` は存在しないフォルダを断る（`振り分け先のフォルダが見つかりません: <path>`）。`remove_target` はフォルダや画像に触れない

- [ ] **Step 1: 失敗するテスト（`tools.rs` の tests。`Paths` は一時ディレクトリ）**
```rust
#[test] fn get_config_lists_targets_keys_and_issues() {}
#[test] fn get_usage_reports_counts_for_each_target_within_the_period() { /* UsageLog で記録・保存した usage.json を読む。0 件の振り分け先も出る。設定にないパスは別に出る */ }
#[test] fn list_keys_includes_reserved_and_used_keys() {}
#[test] fn add_target_appends_or_inserts_and_rejects_missing_folders() {}
#[test] fn add_target_creates_the_config_when_missing_without_a_backup() {}
#[test] fn changes_rejected_by_validation_are_not_written() { /* キーの重複 → Err、ファイルも .bak も変わらない */ }
#[test] fn warnings_are_written_and_returned() { /* 予約キー F5 → 書かれて warnings に出る */ }
#[test] fn every_write_keeps_the_previous_file_as_bak() {}
#[test] fn remove_target_does_not_touch_files() { /* フォルダと中の画像が残る */ }
#[test] fn reorder_requires_every_target_exactly_once() {}
#[test] fn update_target_and_set_action_key_change_one_thing() {}
#[test] fn apply_keymap_can_swap_keys_that_one_by_one_updates_cannot() {}
#[test] fn targets_can_be_referred_to_by_path_or_key() { /* 正規化したキー（shift+ctrl+1 → Ctrl+Shift+1）でも当たる。見つからなければ Err */ }
#[test] fn default_paths_follow_the_tauri_layout() { /* 末尾が IDENTIFIER/config.toml と IDENTIFIER/usage.json */ }
```
`keys.rs` に `reserved_keys_match_reserved_reason`（一覧のどれも `reserved_reason` が Some、件数が表と同じ）
- [ ] **Step 2: RED** — `cargo test mcp::`
- [ ] **Step 3: 実装**
- [ ] **Step 4: GREEN** — `cargo test`、clippy
- [ ] **Step 5: コミット** — `Feat: AI から設定を読み書きする MCP のツール本体を用意する`。Issue #30 にコメント

---

### Task 5: `rmcp` の stdio サーバーと `--mcp`

**Files:** Create `src-tauri/src/mcp/server.rs`、`src-tauri/tests/mcp_stdio.rs`、Modify `src-tauri/src/main.rs`・`Cargo.toml`

**Interfaces:**
- Consumes: Task 4 のツールと `default_paths`
- Produces: `pub fn run_stdio() -> Result<(), String>`（`mcp/mod.rs`。tokio のランタイムを作り、`rmcp` の stdio サーバーを最後まで動かす）
- `main.rs`: `std::env::args().skip(1).any(|a| a == "--mcp")` なら `lumiwake_lib::mcp::run_stdio()` を呼び、エラーは標準エラーに出して終了コード 1。Tauri の画面は作らない
- サーバー: 名前 `lumiwake`、版は `CARGO_PKG_VERSION`。`instructions` に「振り分け先とキーの設定を読み書きできる。画像ファイルは扱わない。変更は検証を通ったものだけ書かれ、変更前の設定は config.toml.bak に残る」を入れる。Task 4 の 9 ツールを、それぞれ日本語の説明・JSON Schema 付きの引数で公開する。ツールの `Err` は MCP のツールエラー（`isError: true` の結果）として返す
- 標準出力には MCP のメッセージ以外を書かない（ログは標準エラー）

- [ ] **Step 1: 失敗するテスト（`tests/mcp_stdio.rs`、`#![cfg(unix)]`）** — `env!("CARGO_BIN_EXE_lumiwake")` を `--mcp` で起動し、`XDG_CONFIG_HOME`・`XDG_DATA_HOME` を一時ディレクトリにする。標準入力に `initialize` → `notifications/initialized` → `tools/list` → `tools/call`（`get_config`）→ `tools/call`（`add_target`、存在するフォルダ）を 1 行ずつ JSON-RPC で送り、
  - `tools/list` に 9 個のツール名がある
  - `get_config` の結果が JSON として読める
  - `add_target` の後、`XDG_CONFIG_HOME/io.github.laplusdestiny.lumiwake/config.toml` に振り分け先が書かれている
  - 存在しないフォルダの `add_target` は `isError: true`
  - 標準入力を閉じるとプロセスが 0 で終わる（10 秒以内）
- [ ] **Step 2: RED** — `cargo test --test mcp_stdio`
- [ ] **Step 3: 実装**（`rmcp` の版と API は docs.rs で確かめる）
- [ ] **Step 4: GREEN** — `cargo test`、clippy
- [ ] **Step 5: 配布物の大きさを測る** — `cargo build --release` の実行ファイルの大きさを、このタスクの前（`git stash` か BASE のビルド）と後で比べ、Issue #30 に書く
- [ ] **Step 6: コミット** — `Feat: lumiwake --mcp で AI と MCP でつなげるようにする`。Issue #30 のチェックリスト（実装）を更新し、Windows の確認が残っていることを書く

---

### Task 6: ドキュメント

- [ ] **Step 1:** 説明ページ（日英）に `guides/mcp.md`（「AI と連携する（MCP）」/ "Use with AI (MCP)"）を足し、`astro.config.mjs` のガイドに並べる。内容:
  - できること（設定・回数の読み取り、振り分け先とキーの変更）とできないこと（画像の移動・削除）
  - つなぎ方: Claude Code（`claude mcp add lumiwake -- <実行ファイル> --mcp`）、Claude Desktop（`claude_desktop_config.json` の `mcpServers` に `{"command": "<実行ファイル>", "args": ["--mcp"]}`）。OS ごとの実行ファイルの場所（Linux の .deb は `/usr/bin/lumiwake`、AppImage はそのファイル、Windows は既定のインストール先 `C:\Program Files\Lumiwake\lumiwake.exe`。実際のパスはビルドの設定で確かめる）
  - 頼み方の例（「よく使う振り分け先に 1〜5 のキーを割り当て直して」など）
  - 変更は検証を通ったものだけ書かれること、`config.toml.bak` から戻す方法、起動中のアプリは自動で読み直すこと
  - 振り分けた回数の記録（何を数えるか、保存場所、消してよいこと）
- [ ] **Step 2:** 要件定義書に「AI 連携（MCP）（Issue #30）」の節、引き継ぎメモに実装の要点
- [ ] **Step 3:** `cd site && npm run build` が成功
- [ ] **Step 4: コミット** — `Docs: AI（MCP）との連携の説明を書く`

---

### Task 7: 全体の確認

- [ ] `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`（負荷をかけた状態でも 1 回）
- [ ] `npm run typecheck && npm test`
- [ ] リリースビルドの実行ファイルで、`--mcp` を手で起動して `initialize` と `tools/list` が返ることを確かめる
- [ ] Issue #30 に結果と、Windows のリリースビルドでの確認が残っていることをコメントする
