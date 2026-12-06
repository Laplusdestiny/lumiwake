// Rust コア（src-tauri/src/commands.rs）とのやり取り。画面はここ以外から invoke しない。
import { invoke } from "@tauri-apps/api/core";

export type OnExit = "confirm" | "delete";
export type ViewMode = "sidebar" | "focus";
export type Accent = "amber" | "blue" | "green";
export type SortOrder =
  | "name_asc"
  | "name_desc"
  | "modified_asc"
  | "modified_desc"
  | "taken_asc"
  | "taken_desc"
  | "size_asc"
  | "size_desc";

export interface Target {
  key: string;
  name: string;
  path: string;
  /** 類似画像の確認で、この振り分け先の画像（サブフォルダを含む）とも比べる */
  similar: boolean;
}

/** TOML の設定そのもの（キー名は TOML と同じ snake_case） */
export interface Config {
  /** 設定ファイルの形式のバージョン */
  version: number;
  general: {
    source_dir?: string;
    /** 最近使った仕分け元フォルダ（新しい順） */
    recent_sources?: string[];
    include_subdirs: boolean;
    /** サブフォルダを読み込むとき、振り分け先フォルダの中の画像も読み込むか */
    include_targets: boolean;
    sort_order: SortOrder;
    delete_folder?: string;
    on_exit: OnExit;
    view_mode: ViewMode;
    accent: Accent;
    prefetch: number;
    check_updates: boolean;
    show_paths: boolean;
  };
  keys: {
    skip: string;
    delete: string;
    undo: string;
    prev: string;
    next: string;
    toggle_view: string;
    toggle_paths: string;
    toggle_grid: string;
    toggle_similar: string;
    keep_only: string;
  };
  targets: Target[];
}

export interface Issue {
  severity: "error" | "warning";
  message: string;
  key?: string;
}

export interface FormatSupport {
  format: string;
  label: string;
  supported: boolean;
  decoder: string | null;
}

export interface ConfigPayload {
  config: Config;
  path: string;
  issues: Issue[];
  loadError: string | null;
  formats: FormatSupport[];
}

export interface FileView {
  name: string;
  path: string;
  size: number | null;
  modified: number | null;
}

export interface ImageInfo extends FileView {
  width: number;
  height: number;
  taken: string | null;
}

export interface ConflictView {
  item: number;
  label: string;
  dir: string;
  incoming: FileView;
  existing: FileView;
}

export interface HistoryEntry {
  item: number;
  label: string;
  kind: "move" | "skip" | "delete";
  /** 保留中で、クリックして戻れる */
  open: boolean;
}

export interface SessionView {
  generation: number;
  source: string;
  total: number;
  current: { index: number; name: string; path: string } | null;
  remaining: number;
  skipped: number;
  upcoming: number[];
  history: HistoryEntry[];
  /** 次に見る保留中の画像（現在の画像を除く） */
  nextSkipped: number | null;
  canUndo: boolean;
  pendingDeletions: number;
  movedCounts: number[];
  unsupported: string[];
  /** 読み込み時に読み飛ばした振り分け先フォルダ */
  excludedTargets: string[];
  conflict: ConflictView | null;
}

export type GridState = "pending" | "skipped" | "moved" | "deleted";

export interface GridItem {
  index: number;
  name: string;
  state: GridState;
  /** 移動先の振り分け先の名前、または「削除予定」 */
  label: string | null;
}

/** 一覧表示用の、読み込んだすべての画像 */
export interface GridList {
  generation: number;
  current: number | null;
  items: GridItem[];
}

/** 類似判定の走査の進み具合 */
export interface SimilarStatus {
  generation: number;
  /** 判定を終えた枚数（読めなかったものを含む） */
  done: number;
  total: number;
  running: boolean;
  /** 読めなかった枚数 */
  failed: number;
}

/** 振り分け先の画像（比べるために見せるだけで、削除しない） */
export interface SimilarReference {
  /** 参照番号（画像の要求と「これだけ残す」に使う） */
  id: number;
  /** 印に出す文字（「風景」「風景／2025」） */
  label: string;
}

export interface SimilarMember {
  /** 仕分け元の画像の番号。振り分け先の画像は null */
  index: number | null;
  reference: SimilarReference | null;
  name: string;
  width: number;
  height: number;
  size: number;
  /** グループ内で最も近い画像との類似度（%） */
  similarity: number;
  largestResolution: boolean;
  largestSize: boolean;
  current: boolean;
}

/** 中身の似た画像のまとまりと、その根拠 */
export interface SimilarGroup {
  members: SimilarMember[];
  /** 全員のファイルの中身が完全に同じ */
  exact: boolean;
  sameSize: boolean;
  sameResolution: boolean;
  similarNames: boolean;
}

export interface SimilarGroups {
  generation: number;
  /** 振り分け先の画像を集め直した回の番号。振り分け先の画像の URL に付けて、古い画像を表示しないようにする */
  referenceEpoch: number;
  groups: SimilarGroup[];
}

export interface KeepOnlyResult {
  view: SessionView;
  /** 削除予定にした枚数 */
  deleted: number;
  /** 途中で失敗したときの理由 */
  error: string | null;
}

export interface ActionResult {
  view: SessionView;
  message: string | null;
}

export type ConflictChoice = "keepExisting" | "overwrite" | "keepBoth" | "skip";

export type DeletionReason = "deleteKey" | "keepExisting" | "overwritten" | "similar";

export interface PendingDeletion {
  path: string;
  original: string;
  reason: DeletionReason;
  inTrash: boolean;
}

export interface DeletionSummary {
  items: PendingDeletion[];
  trashDir: string | null;
  onExit: OnExit;
}

export interface FinalizeReport {
  deleted: string[];
  failed: [string, string][];
}

export type SortAction = { kind: "move"; target: number } | { kind: "skip" } | { kind: "delete" };

export const api = {
  getConfig: () => invoke<ConfigPayload>("get_config"),
  validateConfig: (config: Config) => invoke<Issue[]>("validate_config", { config }),
  saveConfig: (config: Config) => invoke<ConfigPayload>("save_config", { config }),
  reloadConfig: () => invoke<ConfigPayload>("reload_config"),
  forgetSource: (path: string) => invoke<ConfigPayload>("forget_source", { path }),
  setViewMode: (mode: ViewMode) => invoke<ConfigPayload>("set_view_mode", { mode }),
  setShowPaths: (show: boolean) => invoke<ConfigPayload>("set_show_paths", { show }),
  openConfigFile: () => invoke<void>("open_config_file"),
  openLocation: (path: string) => invoke<void>("open_location", { path }),
  listSubfolders: (path: string) => invoke<string[]>("list_subfolders", { path }),
  startSession: (source: string, includeSubdirs: boolean, includeTargets: boolean) =>
    invoke<SessionView>("start_session", { source, includeSubdirs, includeTargets }),
  getSession: () => invoke<SessionView | null>("get_session"),
  perform: (action: SortAction) => invoke<ActionResult>("perform", { action }),
  resolveConflict: (choice: ConflictChoice) => invoke<ActionResult>("resolve_conflict", { choice }),
  cancelConflict: () => invoke<SessionView>("cancel_conflict"),
  undo: () => invoke<ActionResult>("undo"),
  navigate: (forward: boolean) => invoke<SessionView>("navigate", { forward }),
  jumpTo: (index: number) => invoke<SessionView>("jump_to", { index }),
  listItems: () => invoke<GridList>("list_items"),
  startSimilarScan: () => invoke<SimilarStatus>("start_similar_scan"),
  similarStatus: () => invoke<SimilarStatus>("similar_status"),
  similarGroups: (maxDistance: number) => invoke<SimilarGroups>("similar_groups", { maxDistance }),
  deleteSimilar: (generation: number, index: number) => invoke<ActionResult>("delete_similar", { generation, index }),
  keepReference: (generation: number, reference: number, others: number[]) =>
    invoke<KeepOnlyResult>("keep_reference", { generation, reference, others }),
  keepOnly: (generation: number, keep: number, others: number[]) =>
    invoke<KeepOnlyResult>("keep_only", { generation, keep, others }),
  imageInfo: (generation: number, index: number) => invoke<ImageInfo>("image_info", { generation, index }),
  pendingDeletions: () => invoke<DeletionSummary>("pending_deletions"),
  finalizeAndExit: (del: boolean) => invoke<FinalizeReport>("finalize_and_exit", { delete: del }),
  exitApp: () => invoke<void>("exit_app"),
  saveSimilarCache: () => invoke<void>("save_similar_cache"),
};

const isWindows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");

/** Rust 側のカスタムプロトコル（lumi://）の URL。Windows の WebView2 では http://lumi.localhost になる */
export function lumiUrl(path: string): string {
  return isWindows ? `http://lumi.localhost/${path}` : `lumi://localhost/${path}`;
}

/** invoke のエラーを表示用の文字列にする */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
