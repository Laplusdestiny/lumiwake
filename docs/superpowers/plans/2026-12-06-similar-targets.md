# 類似画像: 振り分け先の画像とも比べる（Issue #19）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `similar = true` にした振り分け先の画像（サブフォルダを含む）も類似判定にかけ、仕分け元の画像と同じグループに「〇〇 にある」の印付きで並べる。振り分け先の画像は削除しない。

**Architecture:** 振り分け先の画像（参照画像）を `similar/references.rs` で集め、世代（`generation`）ごとに `AppState` に持つ。判定は既存の `SimilarScan` に参照画像のジョブを足すだけ（#21 の保存がそのまま効く）。グループ分けは `Candidate` の番号を「仕分け元／参照画像」の列挙型にし、参照画像どうしの組を比べず、仕分け元のないグループを捨てる。画面は参照画像に負の内部番号を振って既存の選択処理に乗せ、削除・開くを断り、「これだけ残す」は新コマンド `keep_reference` で仕分け元だけを削除予定にする。

**Tech Stack:** Rust（Tauri 2、追加の依存なし）、TypeScript + vitest

**Spec:** `docs/superpowers/specs/2026-12-06-similar-targets-design.md`

## Global Constraints

- 依存クレートは増やさない
- 振り分け先の画像（参照画像）のファイルには、読む以外のことをしない。Rust 側で削除の対象にできないことを保証する（画面から削除に渡せるのは仕分け元の番号だけ）
- WebView には任意のパスを渡さない（参照画像は「世代＋参照番号」で指す）
- TOML のキーは `similar`（`[[targets]]` の中）。既定 `false`、`false` は書き出さない
- 参照画像はサブフォルダまで集め、削除フォルダは除く。セッションの画像と同じもの・入れ子の振り分け先の重複・このセッションで移動した画像（`Moved` / `Trashed` の移動先）は除く。見つからない振り分け先は飛ばす
- グループ分けは、少なくとも片方が仕分け元の画像である組だけを比べる。仕分け元のないグループは出さない
- UI 文言（そのまま使う）:
  - 印: `{表示名} にある`（サブフォルダなら `{表示名}／{サブフォルダの相対パス} にある`。区切りは `／`）
  - 削除を断る: `振り分け先の画像は削除できません（比べるために表示しています）`
  - 開くを断る: `振り分け先の画像は仕分け画面では開けません`
  - これだけ残すで消す相手がない: `残す画像のほかに、仕分け元の画像がありません`
  - 設定のチェックボックス: `類似画像の比較に含める`、ツールチップ `この振り分け先にある画像（サブフォルダを含む）とも比べます。振り分け先の画像は削除しません`
  - 絞り込み: `振り分け先にあり`
- テストの画像は一時ディレクトリのダミーだけ
- コミットごとに `cargo fmt --check`・`cargo clippy --all-targets -- -D warnings`・`cargo test`（`src-tauri/`）、フロントを変えたら `npm run typecheck`・`npm test` が通ること
- コミットメッセージは既存の形式（`Feat: …` / `Docs: …` ＋日本語）、末尾に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`

## Review Focus

1. 「振り分け先フォルダの画像も含める」で読み込み、その振り分け先も `similar = true` → 同じ画像が仕分け元と参照画像の 2 回出ない。Task 2 のテストで確かめる
2. 振り分けた直後に確認画面を開く → 今振り分けた画像が「振り分け先にある」として出ない。Task 2 のテストで確かめる
3. 設定で `similar` を外してから確認画面を開き直す → その振り分け先の画像は出ない（集め直す）。Task 4 のテストで確かめる
4. 参照画像だけのグループで「これだけ残す」を押す、または仕分け元 1 枚＋参照画像のグループで仕分け元を残す → 何も削除せず案内を出す。Task 6 のテストで確かめる
5. 古い世代の参照番号（並び順を変えたあと）で「これだけ残す」・画像の要求 → 拒否する。Task 4・Task 5 のテストで確かめる

---

## File Structure

| ファイル | 役割 |
| --- | --- |
| `src-tauri/src/config/mod.rs`（変更） | `Target.similar` |
| `src/api.ts`・`src/views/settings.ts`（変更） | `Target.similar`、チェックボックス |
| `src-tauri/src/similar/references.rs`（新規） | 参照画像を集める `collect` と `Reference` |
| `src-tauri/src/similar/group.rs`（変更） | `MemberId`、参照画像どうしを比べない、仕分け元のないグループを捨てる |
| `src-tauri/src/state.rs`（変更） | `references: Mutex<ReferenceSet>` |
| `src-tauri/src/commands.rs`（変更） | `start_similar_scan`（非同期化・参照画像の収集とジョブ）、`similar_groups`（参照画像を含める）、`keep_reference` |
| `src-tauri/src/protocol.rs`（変更） | `ref` / `refpreview` ルート |
| `src-tauri/src/lib.rs`（変更） | `keep_reference` の登録 |
| `src/views/similar.ts`・`src/styles.css`（変更） | 参照画像のタイル・操作・絞り込み |
| ドキュメント（変更） | 要件定義書、説明ページ（日英）の使い方と設定リファレンス、引き継ぎメモ |

---

### Task 1: 設定 `similar`

**Files:** `src-tauri/src/config/mod.rs`、`src/api.ts`、`src/views/settings.ts`、`src/test/fixtures.ts`、テストは同ファイルの tests と `src/views/settings.test.ts`

**Interfaces:**
- Produces: Rust `Target { key, name, path, similar: bool }`（`#[serde(default, skip_serializing_if = "std::ops::Not::not")]`）。TS `Target.similar?: boolean`（Rust は常に出すので TS では `similar: boolean` にし、fixtures に `similar: false` を足す）

- [ ] **Step 1: 失敗するテスト（Rust）**
```rust
#[test] fn target_similar_defaults_to_false_and_is_written_only_when_true() {
    // [[targets]] に similar がない TOML → false
    // similar = true の TOML → true。to_toml すると "similar = true" を含む
    // similar = false の Target を to_toml すると "similar" を含まない
}
```
- [ ] **Step 2: フロントのテスト** — `settings.test.ts`「振り分け先ごとに類似画像の比較に含めるかを切り替えられる」: キー割り当てタブの 1 行目のチェックボックス（`data-field="target-similar"`、`title` が Global Constraints のツールチップ）を checked にして input → 下書きの `targets[0].similar === true`、保存ボタンが有効
- [ ] **Step 3: RED を確認** — `cd src-tauri && cargo test target_similar`（コンパイルエラー）、`npx vitest run src/views/settings.test.ts`（FAIL）
- [ ] **Step 4: 実装** — `settings.ts` の振り分け先の行（`target-name` の入力欄の後ろ）に `<label class="target-similar" title="…"><input type="checkbox" data-field="target-similar" data-index="${i}" ${t.similar ? "checked" : ""}> 類似画像の比較に含める</label>`。`handleSettingsInput` に `target-similar` を足す
- [ ] **Step 5: GREEN** — `cargo test`、`npm run typecheck && npm test`
- [ ] **Step 6: コミット** — `Feat: 振り分け先ごとに類似画像の比較に含めるかを設定できるようにする`

---

### Task 2: 参照画像を集める

**Files:** Create `src-tauri/src/similar/references.rs`（`similar/mod.rs` に `pub mod references;`）

**Interfaces:**
- Produces:
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference { pub path: PathBuf, /// 印に出す文字（「風景」「風景／2025」）
    pub label: String }
/// `similar = true` の振り分け先から参照画像を集める（パスの順）。
/// `skip` に含まれる実体のパス（セッションの画像・このセッションで移動した画像）は除く
pub fn collect(targets: &[Target], delete_folder: Option<&Path>, skip: &HashSet<PathBuf>,
               is_supported: impl Fn(Format) -> bool + Copy) -> Vec<Reference>;
```
- 各振り分け先は `scanner::scan(&ScanOptions { root: target.path, include_subdirs: true, exclude: delete_folder だけ, order: SortOrder::NameAsc }, is_supported)`。`Err` は飛ばす。同じパスは最初の 1 回だけ（入れ子の振り分け先）。`label` は表示名＋（振り分け先の実体のパスから見た親フォルダの相対パスを `／` でつないだもの。直下なら表示名だけ）

- [ ] **Step 1: 失敗するテスト（`references.rs` の tests。`write_dummy` で一時ディレクトリに作る）**
```rust
#[test] fn collects_only_targets_marked_similar_including_subfolders() {
    // a（similar=true）に 1.png と sub/2.png、b（similar=false）に 3.png
    // → paths == [a/1.png, a/sub/2.png]、labels == ["a", "a／sub"]（表示名を "風景" にすると "風景", "風景／sub"）
}
#[test] fn skips_session_images_moved_images_and_the_delete_folder() {
    // skip に a/1.png（実体のパス）を入れる → 出ない。削除フォルダ a/trash の中の画像 → 出ない
}
#[test] fn nested_targets_do_not_list_an_image_twice() {
    // a（similar）と a/inner（similar）→ a/inner/x.png は 1 回だけ
}
#[test] fn missing_target_folders_are_skipped() {
    // 存在しないパスの振り分け先（similar）＋ a → a の画像だけ、パニックしない
}
#[test] fn unsupported_formats_are_left_out() {
    // is_supported が PNG を false → 何も出ない
}
```
- [ ] **Step 2: RED** — `cargo test similar::references`（コンパイルエラー）
- [ ] **Step 3: 実装**（上の Interfaces どおり）
- [ ] **Step 4: GREEN** — `cargo test`
- [ ] **Step 5: コミット** — `Feat: 類似画像で比べる振り分け先の画像を集める`

---

### Task 3: グループ分けに参照画像を加える

**Files:** `src-tauri/src/similar/group.rs`（と呼び出し側 `commands.rs` のコンパイルを通す最小限の変更）

**Interfaces:**
- Produces:
```rust
/// グループの中の画像。仕分け元が先、それぞれ番号順に並ぶ（derive の順序）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemberId { Source(usize), Reference(usize) }
pub struct Candidate { pub id: MemberId, pub path: PathBuf, pub print: Fingerprint }   // index → id
pub struct Member { pub id: MemberId, … }                                              // index → id
```
- `group()`: `id` の順に並べる。両方が `Reference` の組は比べない（距離も「最も近い相手」も更新しない）。`members` に `Source` が 1 つもないグループは捨てる。根拠と目印は今までどおりグループ全体で求める

- [ ] **Step 1: 失敗するテスト（group.rs の tests）**
```rust
#[test] fn references_join_groups_with_source_images() {
    // Source(0) と Reference(0) が近い → 1 グループ [Source(0), Reference(0)]
}
#[test] fn references_alone_never_form_a_group() {
    // Reference(0) と Reference(1) が同じハッシュ、仕分け元は離れている → グループなし
}
#[test] fn references_are_not_compared_with_each_other() {
    // Source(0)–Reference(0) が近い、Reference(0)–Reference(1) が同じハッシュ、Source(0)–Reference(1) は遠い
    // → グループは [Source(0), Reference(0)] だけ（Reference(1) はつながらない）
}
#[test] fn evidence_and_marks_include_references() {
    // 参照画像だけが解像度最大 → その Member の largest_resolution が true
}
```
既存のテストは `index: n` を `id: MemberId::Source(n)` に読み替える（期待値は変えない）

- [ ] **Step 2: RED** — `cargo test similar::group`（コンパイルエラー）
- [ ] **Step 3: 実装** — 呼び出し側（`similar_groups`）は Task 4 で書き換えるので、ここでは `MemberId::Source(index)` を渡し、`Member.id` から `Source` の番号を取り出すだけにする
- [ ] **Step 4: GREEN** — `cargo test`（既存の類似画像のテストも通る）
- [ ] **Step 5: コミット** — `Feat: 類似画像のグループ分けに振り分け先の画像を加えられるようにする`

---

### Task 4: 判定・グループのコマンドに参照画像を通す

**Files:** `src-tauri/src/state.rs`、`src-tauri/src/commands.rs`、`src-tauri/src/lib.rs`、`src/api.ts`

**Interfaces:**
- Consumes: Task 2 の `collect` / `Reference`、Task 3 の `MemberId`
- Produces:
```rust
// state.rs
#[derive(Default)] pub struct ReferenceSet { pub generation: u64, pub items: Vec<Reference> }
pub references: Mutex<ReferenceSet>    // AppState のフィールド。アクセサ `references()`
// commands.rs
#[tauri::command] pub async fn start_similar_scan(state) -> CmdResult<ScanStatus>   // 非同期にする
#[derive(Serialize)] #[serde(rename_all = "camelCase")]
pub struct ReferenceView { id: usize, label: String }
pub struct SimilarMember { index: Option<usize>, reference: Option<ReferenceView>, … }  // index は仕分け元のときだけ
#[tauri::command] pub fn keep_reference(state, generation: u64, reference: usize, others: Vec<usize>) -> CmdResult<KeepOnlyResult>
```
- `start_similar_scan`: セッションから（世代・仕分け元のジョブ・`skip` 集合＝セッションの全画像の実体のパスと `Moved`/`Trashed` の移動先の実体のパス）を写し、ロックを外してから `collect`。結果を `ReferenceSet { generation, items }` に入れ、仕分け元のジョブに参照画像のジョブ（`key` も `path` も参照画像のパス）を足して `similar.start`
- `similar_groups`: 世代が `ReferenceSet.generation` と同じときだけ参照画像を候補に入れる（`state.similar.get(&path)` があるもの）。`SimilarMember.current` は仕分け元だけ
- `keep_reference`: 世代が今の世代と `ReferenceSet.generation` の両方と一致し、`reference` が範囲内、`others` が空でなく重複のない未処理の仕分け元の番号であることを確かめ（どれかが違えば `INVALID_SELECTION`、世代違いは `STALE_SIMILAR`）、`others` を `delete_at(…, DeletionReason::Similar)` で順に削除予定にする（途中で失敗したら `keep_only` と同じく止める）
- TS: `SimilarMember.index: number | null`、`reference: { id: number; label: string } | null`、`api.keepReference(generation, reference, others)`

- [ ] **Step 1: 失敗するテスト（commands.rs の tests。Fixture の振り分け先 a を `similar = true` にし、a に仕分け元 dup-a と同じ画像を置く）**
```rust
#[test] fn similar_groups_include_images_in_targets_marked_similar() {
    // scan → グループの members に reference.label == "a" の Member があり、その index は None
}
#[test] fn turning_similar_off_drops_the_target_on_the_next_scan() {
    // similar=true で scan → 参照あり。設定で false にして保存 → start_similar_scan → similar_groups に参照なし
}
#[test] fn keep_reference_deletes_the_source_copies_only() {
    // keep_reference(gen, 参照の id, [仕分け元の番号]) → 仕分け元は削除予定、参照画像のファイルはそのまま存在
}
#[test] fn keep_reference_rejects_stale_or_invalid_requests() {
    // 世代違い → STALE_SIMILAR、範囲外の参照番号・空の others・処理済みの番号 → INVALID_SELECTION、何も削除しない
}
#[test] fn moved_images_are_not_listed_as_references() {
    // 1.png を a へ振り分けた直後に scan → a/1.png は参照画像に出ない
}
#[test] fn images_loaded_with_include_targets_are_not_listed_twice() {
    // 仕分け元の中に振り分け先 a（similar）を置き、「振り分け先フォルダの画像も含める」で読み込む → a の画像は仕分け元としてだけ出る
}
```
`api.test.ts` に `["keepReference", [1, 0, [2]], "keep_reference", { generation: 1, reference: 0, others: [2] }]`

- [ ] **Step 2: RED** — `cargo test`（コンパイルエラー）、`npx vitest run src/api.test.ts`
- [ ] **Step 3: 実装** — 上の Interfaces どおり。`generate_handler!` に `commands::keep_reference`
- [ ] **Step 4: GREEN** — `cargo test`、clippy、`npm run typecheck && npm test`（`similar.ts` の型エラーは `m.index` が `null` になりうる箇所を `m.index!` ではなく Task 6 の `memberId` で直すので、このタスクでは `similar.ts` 側は「`index ?? -1`」の一時的な読み替えで型だけ通してよい。Task 6 で置き換える）
- [ ] **Step 5: コミット** — `Feat: 類似画像の判定とグループに振り分け先の画像を含める`

---

### Task 5: 参照画像を返すプロトコル

**Files:** `src-tauri/src/protocol.rs`

**Interfaces:**
- Produces: `lumi://localhost/ref/{generation}/{id}`（一覧用サムネイル。`grid_cache` と `grid_limit` を `Route::Grid` と同じように使う。キーは参照画像のパス）、`lumi://localhost/refpreview/{generation}/{id}`（比較用。`state.cache`（先読みのキャッシュ）を参照画像のパスをキーに使う）
- 世代は `ReferenceSet.generation` と比べ、違えば `"古い画面からの要求です"`、範囲外は `"画像が見つかりません"`

- [ ] **Step 1: 失敗するテスト**
```rust
#[test] fn serves_reference_images_by_id() {
    // state.references() に generation 1 で 300×200 の画像 1 枚 → /ref/1/0 が (300,200)、/refpreview/1/0 も (300,200)
    // /ref/2/0 → "古い画面"、/ref/1/5 → "見つかりません"
}
```
`parses_urls` に `ref` と `refpreview` を足す
- [ ] **Step 2: RED** — `cargo test protocol`
- [ ] **Step 3: 実装**
- [ ] **Step 4: GREEN** — `cargo test`、clippy
- [ ] **Step 5: コミット** — `Feat: 振り分け先の画像を画面に返すルートを追加する`

---

### Task 6: 確認画面で参照画像を見せる

**Files:** `src/views/similar.ts`、`src/styles.css`、`src/views/similar.test.ts`、`src/test/fixtures.ts`（参照画像を含むグループのデータ）

**Interfaces:**
- Consumes: Task 4 の `SimilarMember.reference` と `api.keepReference`、Task 5 のルート
- 画面の中だけの約束: `memberId(m: SimilarMember): number` = `m.index ?? -(m.reference!.id + 1)`。タイル・比較・選択（`data-index`、`selected`）はこの番号で扱う（負なら参照画像）

**決まりごと:**
- タイル: 参照画像は `class="similar-tile is-reference"`、サムネイルは `lumiUrl(\`ref/${generation}/${id}\`)`、ラベル `{label} にある`。「削除」ボタンは出さず、「これだけ残す」ボタンは出す
- 比較表示: 参照画像は `lumiUrl(\`refpreview/${generation}/${id}\`)`、同じラベル
- 削除（キー・ボタン）: 参照画像なら API を呼ばず `toast("振り分け先の画像は削除できません（比べるために表示しています）")`
- これだけ残す: 参照画像を選んでいれば `api.keepReference(generation, id, そのグループの仕分け元の番号すべて)`。仕分け元を選んでいれば `api.keepOnly(generation, keep, ほかの仕分け元の番号)`。どちらも相手が 0 件なら API を呼ばず `toast("残す画像のほかに、仕分け元の画像がありません")`
- 開く（Enter・ダブルクリック）: 参照画像なら `toast("振り分け先の画像は仕分け画面では開けません")`
- 絞り込み: `Filter` に `"targets"`（ラベル `振り分け先にあり`、`g.members.some((m) => m.reference)`）を足す

- [ ] **Step 1: 失敗するテスト（similar.test.ts）**
  - 「振り分け先の画像に印を付け、削除ボタンを出さない」（ラベル `風景 にある`、サムネイルの `src` に `ref/1/0`、削除ボタンなし、これだけ残すボタンあり）
  - 「振り分け先の画像は削除せずに知らせる」（Delete キー → `deleteSimilar` を呼ばない、toast の文言）
  - 「振り分け先の画像を残すと、仕分け元の画像をすべて削除予定にする」（`keepReference(1, 0, [3, 4])`）
  - 「仕分け元の画像を残しても、振り分け先の画像には触れない」（`keepOnly(1, 3, [4])`、参照画像の番号を含まない）
  - 「残す相手がなければ何もしない」（仕分け元 1 枚＋参照画像のグループで仕分け元を残す → API なし、toast の文言）
  - 「振り分け先の画像は開けない」（Enter → `jumpTo` を呼ばない、toast の文言）
  - 「振り分け先にありで絞り込む」
  - 「比較表示で振り分け先の画像も並べる」（`refpreview/1/0`）
- [ ] **Step 2: RED** — `npx vitest run src/views/similar.test.ts`
- [ ] **Step 3: 実装** — Task 4 の一時的な読み替えを `memberId` に置き換える。`.is-reference` は枠を点線にし、ラベルを目立たせる（既存の変数を使う）
- [ ] **Step 4: GREEN** — `npm run typecheck && npm test`
- [ ] **Step 5: コミット** — `Feat: 類似画像の確認画面で振り分け先の画像を見せる`

---

### Task 7: ドキュメント

- [ ] **Step 1:** 要件定義書の「類似画像の確認と削除」: 対象外から「振り分け先フォルダ内の画像との比較」を外し、「振り分け先ごとに比較に含めるかを設定でき、含めた振り分け先の画像（サブフォルダを含む）とも比べる。振り分け先の画像は根拠として見せるだけで削除しない」を対象に足す
- [ ] **Step 2:** 説明ページ（日英）`guides/usage.md` の類似画像の節に、振り分け先の画像の印・削除しないこと・「これだけ残す」で振り分け先の画像を選んだときの動き・絞り込みを書く。`reference/config.md`（日英）の `[[targets]]` の例に `similar = true  # 類似画像の比較に含める` / `# include this folder in similar-image checks`
- [ ] **Step 3:** `docs/handoff-notes.md` の類似画像の項に要点を足し、残課題から #19 を外す
- [ ] **Step 4:** `cd site && npm run build` が成功
- [ ] **Step 5: コミット** — `Docs: 振り分け先の画像との比較を説明ページと要件定義書に書く`

---

### Task 8: 全体の確認

- [ ] `cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`（CPU に負荷をかけた状態でも 2 回）
- [ ] `npm run typecheck && npm test`
- [ ] 可能ならブラウザ（Vite＋Playwright、`invoke` と `lumi://` を差し替え）で確認画面に参照画像入りのグループを出し、印・ボタン・絞り込みの見た目を確かめる
