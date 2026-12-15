// Lumiwake の画面。表示とキー入力の受け渡しだけを行い、ファイル操作はすべて Rust コアに任せる。
import { getVersion } from "@tauri-apps/api/app";
import { homeDir } from "@tauri-apps/api/path";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type Config } from "./api";
import * as actions from "./actions";
import { eventToCombo, isBrowserKey } from "./keys";
import { notify, onChange, store } from "./store";
import { toast } from "./toast";
import {
  handleGridAction,
  handleGridFilterKey,
  handleGridInput,
  handleGridKey,
  handleGridWheel,
  openGrid,
  renderGrid,
} from "./views/grid";
import {
  handleSimilarAction,
  handleSimilarDblClick,
  handleSimilarInput,
  handleSimilarKey,
  handleSimilarWheel,
  openSimilar,
  renderSimilar,
} from "./views/similar";
import { handleConflictKey, handleExitAction, handleExitKey, renderOverlay, requestQuit } from "./views/dialogs";
import {
  handleCaptureKey,
  handleSettingsAction,
  handleSettingsInput,
  isCapturing,
  openSettings,
  renderSettings,
  handleExternalConfigChange,
} from "./views/settings";
import { handleSorterKey, initSidebarResize, onModeChange, renderSorter, setMode, togglePaths } from "./views/sorter";
import { chooseSource, forgetSource, moveRecentSource, pickSource, renderStart, startFromForm } from "./views/start";
import { checkForUpdates } from "./updater";

const root = document.querySelector<HTMLDivElement>("#app")!;

function render(): void {
  if (!store.config) return;
  if (store.screen !== "settings") document.documentElement.dataset.accent = store.config.config.general.accent;
  switch (store.screen) {
    case "start":
      renderStart(root);
      break;
    case "sort":
      if (store.session) renderSorter(root);
      else renderStart(root);
      break;
    case "settings":
      renderSettings(root);
      break;
    case "grid":
      // 一覧を出せなければ（セッションや一覧の写しがない）仕分け画面へ戻す
      renderGrid(root);
      break;
    case "similar":
      // 出せなければ（セッションやグループの写しがない）仕分け画面へ戻す
      renderSimilar(root);
      break;
  }
  renderOverlay();
}

onChange(render);
initSidebarResize();

// 表示モードの切り替えは、その場で反映してから設定にも保存する（次回起動時も同じモード）
onModeChange(async (mode: Config["general"]["view_mode"]) => {
  if (!store.config || store.config.config.general.view_mode === mode) return;
  store.config.config.general.view_mode = mode;
  notify();
  try {
    store.config = await api.setViewMode(mode);
  } catch (e) {
    toast(errorText(e), "error");
  }
});

// ---- キー入力 ----

function isTextInput(el: EventTarget | null): boolean {
  return el instanceof HTMLInputElement
    ? !["checkbox", "radio", "button"].includes(el.type)
    : el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement;
}

window.addEventListener("keydown", (e) => {
  if (e.isComposing) return;
  const combo = eventToCombo(e);
  if (!combo) return;
  const handled = (() => {
    if (isCapturing()) return handleCaptureKey(combo), true;
    if (handleExitKey(combo)) return true;
    if (isTextInput(e.target)) {
      // 一覧の絞り込み欄: Enter / ↓ で一覧に戻る
      if (store.screen === "grid" && handleGridFilterKey(combo)) return true;
      if (combo === "Escape") (e.target as HTMLElement).blur();
      return combo === "Escape";
    }
    if (combo === "Ctrl+Comma" && store.screen !== "settings") return openSettings(), true;
    if (combo === "Ctrl+Q") return void requestQuit(), true;
    switch (store.screen) {
      case "sort":
        if (store.session?.conflict) return handleConflictKey(combo);
        return handleSorterKey(combo, e);
      case "start":
        if (combo === "Enter") return void startFromForm(), true;
        if (combo === "Up" || combo === "Down") return moveRecentSource(combo === "Down" ? 1 : -1), true;
        if (combo === "Escape" && store.session) return ((store.screen = "sort"), notify()), true;
        return false;
      case "settings":
        if (combo === "Escape") return void handleSettingsAction("close-settings", root), true;
        return false;
      case "grid":
        return handleGridKey(combo);
      case "similar":
        return handleSimilarKey(combo, e);
    }
  })();
  // 仕分けのキーと WebView の既定動作（再読み込み・印刷・検索など）が重ならないようにする
  if (handled || isBrowserKey(combo)) e.preventDefault();
});

// ---- クリック ----

document.addEventListener("click", async (e) => {
  const el = (e.target as HTMLElement).closest<HTMLElement>("[data-action]");
  if (!el || (el as HTMLButtonElement).disabled) return;
  const action = el.dataset.action!;
  try {
    if (await handleExitAction(action, el)) return;
    if (store.screen === "settings" && (await handleSettingsAction(action, el))) return;
    if (store.screen === "grid" && handleGridAction(action, el)) return;
    if (store.screen === "similar" && handleSimilarAction(action, el)) return;
    switch (action) {
      case "move":
        return void actions.perform({ kind: "move", target: Number(el.dataset.target) });
      case "delete":
        return void actions.perform({ kind: "delete" });
      case "undo":
        return void actions.undo();
      case "jump":
        return void actions.jumpTo(Number(el.dataset.index));
      case "conflict":
        return void actions.resolveConflict(el.dataset.choice as never);
      case "mode":
        return setMode(el.dataset.mode as Config["general"]["view_mode"]);
      case "toggle-paths":
        return await togglePaths();
      case "settings":
        return openSettings();
      case "grid":
        return await openGrid();
      case "similar":
        return await openSimilar();
      case "change-source":
        store.screen = "start";
        return notify();
      case "back-to-sort":
        store.screen = "sort";
        return notify();
      case "pick-source":
        return await pickSource();
      case "choose-source":
        return chooseSource(el.dataset.path!);
      case "forget-source":
        return await forgetSource(el.dataset.path!);
      case "start":
        return await startFromForm();
      case "quit":
        return await requestQuit();
    }
  } catch (err) {
    toast(errorText(err), "error");
  }
});

document.addEventListener("input", (e) => {
  if (store.screen === "settings" && (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement))
    handleSettingsInput(e.target);
  if (store.screen === "grid" && e.target instanceof HTMLInputElement) handleGridInput(e.target);
  if (store.screen === "similar" && (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement))
    handleSimilarInput(e.target);
});

// 類似画像: タイルのダブルクリックで 1 枚表示を開く
document.addEventListener("dblclick", (e) => {
  if (store.screen === "similar") handleSimilarDblClick(e.target as HTMLElement);
});

// 一覧: Ctrl+ホイールでサムネイルの大きさを変える（WebView の拡大にはしない）
window.addEventListener(
  "wheel",
  (e) => {
    if (store.screen === "grid" && handleGridWheel(e)) e.preventDefault();
    // 類似画像の比較表示: ホイールで拡大・縮小する
    if (store.screen === "similar" && handleSimilarWheel(e)) e.preventDefault();
  },
  { passive: false },
);

// 右クリックメニュー（再読み込みなど）は出さない
document.addEventListener("contextmenu", (e) => {
  if (!isTextInput(e.target)) e.preventDefault();
});

// ---- 起動 ----

async function boot(): Promise<void> {
  try {
    store.home = (await homeDir()).replace(/[\\/]+$/, "");
  } catch {
    store.home = null;
  }
  store.version = await getVersion().catch(() => null);
  store.config = await api.getConfig();
  const session = await api.getSession();
  if (session) {
    store.screen = "sort";
    actions.setSession(session);
  } else {
    store.screen = "start";
    notify();
  }
  // ウィンドウの閉じるボタン: 削除予定があれば確認してから終了する
  await listen("lumiwake://close-requested", () => void requestQuit());
  // AI（MCP）などが設定ファイルを書き換えたら読み直す
  await listen("lumiwake://config-changed", () => void handleExternalConfigChange());
  if (store.config.config.general.check_updates) void checkForUpdates();
}

boot().catch((e) => {
  root.innerHTML = `<div class="fatal">起動できませんでした: ${String(errorText(e)).replace(/</g, "&lt;")}</div>`;
});
