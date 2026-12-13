//! 画像を WebView に渡すカスタムプロトコル `lumi://`。
//!
//! WebView には任意のファイルパスではなく「セッション番号＋画像番号」だけを渡し、
//! Rust 側でデコード・縮小した画像を返す。
//!
//! - `/preview/{generation}/{index}` 表示用（最大 2560px）
//! - `/thumb/{generation}/{index}` フィルムストリップ用
//! - `/grid/{generation}/{index}` 一覧用（最大 480px。先読みとは別のキャッシュ）
//! - `/ref/{generation}/{id}`・`/refpreview/{generation}/{id}` 類似画像の確認で比べる振り分け先の画像
//!   （一覧用・比較用。`id` は参照番号）
//! - `/conflict/{generation}/{incoming|existing}` 同名ファイルの比較用

use crate::decoder::{self, Encoded};
use crate::state::{location, AppState};
use std::path::{Path, PathBuf};
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

pub const SCHEME: &str = "lumi";

pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = ctx.app_handle().clone();
    // デコードは重いので別スレッドで行い、WebView のスレッドを止めない
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let response = match serve(&state, request.uri().path()) {
            Ok(enc) => Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, enc.mime)
                .header(header::CACHE_CONTROL, "no-store")
                .body(enc.bytes),
            Err(message) => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
                .body(message.into_bytes()),
        };
        responder.respond(response.expect("レスポンスを組み立てられません"));
    });
}

enum Route {
    Preview(usize),
    Thumb(usize),
    Grid(usize),
    /// 振り分け先の画像の一覧用サムネイル
    Ref(usize),
    /// 振り分け先の画像の比較用（表示用の大きさ）
    RefPreview(usize),
    Conflict {
        incoming: bool,
    },
}

fn parse(path: &str) -> Option<(u64, Route)> {
    let mut parts = path.trim_matches('/').split('/');
    let kind = parts.next()?;
    let generation = parts.next()?.parse().ok()?;
    let arg = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let req = match kind {
        "preview" => Route::Preview(arg.parse().ok()?),
        "thumb" => Route::Thumb(arg.parse().ok()?),
        "grid" => Route::Grid(arg.parse().ok()?),
        "ref" => Route::Ref(arg.parse().ok()?),
        "refpreview" => Route::RefPreview(arg.parse().ok()?),
        "conflict" => Route::Conflict {
            incoming: match arg {
                "incoming" => true,
                "existing" => false,
                _ => return None,
            },
        },
        _ => return None,
    };
    Some((generation, req))
}

fn serve(state: &AppState, path: &str) -> Result<Encoded, String> {
    let (generation, req) = parse(path).ok_or("不正な URL です")?;
    if let Route::Ref(id) | Route::RefPreview(id) = req {
        return serve_reference(state, generation, id, matches!(req, Route::Ref(_)));
    }
    let (key, file): (Option<PathBuf>, PathBuf) = {
        let guard = state.session();
        let s = guard.as_ref().filter(|s| s.generation == generation).ok_or("古い画面からの要求です")?;
        match req {
            Route::Preview(i) | Route::Thumb(i) | Route::Grid(i) => {
                let item = s.session.items().get(i).ok_or("画像が見つかりません")?;
                (Some(item.path.clone()), location(&item.path, &item.status).to_path_buf())
            }
            Route::Conflict { incoming } => {
                let c = s.session.pending_conflict().ok_or("同名ファイルの確認中ではありません")?;
                (None, if incoming { c.incoming.clone() } else { c.existing.clone() })
            }
            Route::Ref(_) | Route::RefPreview(_) => unreachable!("振り分け先の画像は serve_reference で返す"),
        }
    };
    match key {
        // 一覧のサムネイルは専用のキャッシュに入れ、先読みした画像を押し出さない。
        // 同時に大量に要求されるので、デコードの数を制限する（同じ画像の重複要求はキャッシュ側で待つ）
        // 順番を待つ間に振り分けられることがあるので、デコードの直前に今ある場所を引き直す
        Some(key) if matches!(req, Route::Grid(_)) => {
            let thumb = state.grid_cache.get_or_load(&key, || {
                state.grid_limit.run(|| {
                    let file = current_location(state, &key).unwrap_or(file);
                    decoder::make_grid_thumb(&state.registry, &file)
                })
            })?;
            Ok((*thumb).clone())
        }
        // 仕分け対象の画像はキャッシュ（先読み）を使う
        Some(key) => {
            let preview = state.cache.get_or_load(&key, || decoder::make_preview(&state.registry, &file))?;
            Ok(if matches!(req, Route::Thumb(_)) { preview.thumb.clone() } else { preview.full.clone() })
        }
        // 比較用の画像は内容が入れ替わりうるのでキャッシュしない
        None => Ok(decoder::make_preview(&state.registry, &file)?.full),
    }
}

/// 振り分け先の画像。読むだけで、ファイルには何もしない
fn serve_reference(state: &AppState, generation: u64, id: usize, thumbnail: bool) -> Result<Encoded, String> {
    let path = {
        let refs = state.references();
        if refs.generation != generation {
            return Err("古い画面からの要求です".into());
        }
        refs.items.get(id).ok_or("画像が見つかりません")?.path.clone()
    };
    if thumbnail {
        // 一覧のサムネイルと同じキャッシュと、同時デコード数の制限を使う
        let thumb = state
            .grid_cache
            .get_or_load(&path, || state.grid_limit.run(|| decoder::make_grid_thumb(&state.registry, &path)))?;
        Ok((*thumb).clone())
    } else {
        let preview = state.cache.get_or_load(&path, || decoder::make_preview(&state.registry, &path))?;
        Ok(preview.full.clone())
    }
}

/// 元の場所が `original` の画像が今ある場所（仕分け元を読み直していたら `None`）
fn current_location(state: &AppState, original: &Path) -> Option<PathBuf> {
    let guard = state.session();
    let item = guard.as_ref()?.session.items().iter().find(|i| i.path == original)?;
    Some(location(&item.path, &item.status).to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_urls() {
        assert!(matches!(parse("/preview/3/12"), Some((3, Route::Preview(12)))));
        assert!(matches!(parse("/grid/1/4"), Some((1, Route::Grid(4)))));
        assert!(matches!(parse("/ref/2/0"), Some((2, Route::Ref(0)))));
        assert!(matches!(parse("/refpreview/2/3"), Some((2, Route::RefPreview(3)))));
        assert!(matches!(parse("/thumb/1/0"), Some((1, Route::Thumb(0)))));
        assert!(matches!(parse("/conflict/2/existing"), Some((2, Route::Conflict { incoming: false }))));
        assert!(parse("/preview/x/1").is_none());
        assert!(parse("/preview/1/1/extra").is_none());
        assert!(parse("/../../etc/passwd").is_none());
        assert!(parse("/conflict/1/other").is_none());
        assert!(parse("/unknown/1/1").is_none());
        assert!(parse("/preview/1").is_none());
    }

    use crate::decoder::tests::write_dummy;
    use crate::fileops::{self, Action, Session};
    use crate::state::SessionState;
    use std::sync::Arc;

    /// 2 枚の画像で仕分けを始めた状態（番号 1）を作る
    fn state_with_session(dir: &std::path::Path) -> AppState {
        let images: Vec<PathBuf> = ["a.png", "b.png"].iter().map(|n| dir.join(n)).collect();
        for p in &images {
            write_dummy(p, 300, 200);
        }
        let state = AppState::new(dir.join("config.toml"), dir.join("similar-cache.json"), dir.join("usage.json"));
        let session = Session::new(Arc::new(fileops::RealFs), images, None);
        *state.session() = Some(SessionState {
            session,
            generation: 1,
            source: dir.to_path_buf(),
            unsupported: Vec::new(),
            excluded_targets: Vec::new(),
        });
        state
    }

    fn size(enc: &Encoded) -> (u32, u32) {
        let img = image::load_from_memory(&enc.bytes).unwrap();
        (img.width(), img.height())
    }

    #[test]
    fn serves_preview_and_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let state = state_with_session(dir.path());
        let full = serve(&state, "/preview/1/0").unwrap();
        assert_eq!(full.mime, "image/jpeg");
        assert_eq!(size(&full), (300, 200));
        assert_eq!(size(&serve(&state, "/thumb/1/1").unwrap()), (240, 160));
    }

    #[test]
    fn serves_grid_thumbnail_from_its_own_cache() {
        let dir = tempfile::tempdir().unwrap();
        let state = state_with_session(dir.path());
        assert_eq!(size(&serve(&state, "/grid/1/0").unwrap()), (300, 200), "480px より小さい画像はそのまま");
        assert!(state.grid_cache.contains(&dir.path().join("a.png")));
        assert!(!state.cache.contains(&dir.path().join("a.png")), "先読み用のキャッシュは押し出さない");
        assert!(serve(&state, "/grid/2/0").unwrap_err().contains("古い画面"));
        assert!(serve(&state, "/grid/1/9").unwrap_err().contains("見つかりません"));
    }

    #[test]
    fn grid_thumbnail_reads_where_the_image_is_when_its_turn_comes() {
        use std::sync::mpsc;
        let dir = tempfile::tempdir().unwrap();
        let state = Arc::new(state_with_session(dir.path()));
        let target = dir.path().join("t");
        std::fs::create_dir(&target).unwrap();
        // デコードの枠をすべて埋め、一覧の要求を待たせる
        let (release, wait) = mpsc::channel::<()>();
        let wait = Arc::new(std::sync::Mutex::new(wait));
        let (started_tx, started) = mpsc::channel();
        let blockers: Vec<_> = (0..3)
            .map(|_| {
                let (state, wait, started_tx) = (state.clone(), wait.clone(), started_tx.clone());
                std::thread::spawn(move || {
                    state.grid_limit.run(|| {
                        started_tx.send(()).unwrap();
                        wait.lock().unwrap().recv().unwrap();
                    })
                })
            })
            .collect();
        for _ in 0..3 {
            started.recv().unwrap();
        }
        let s = state.clone();
        let request = std::thread::spawn(move || serve(&s, "/grid/1/0").map(|e| size(&e)));
        std::thread::sleep(std::time::Duration::from_millis(100));
        // 待っている間に画像を振り分ける
        state.session().as_mut().unwrap().session.apply(Action::MoveTo { dir: target, label: "t".into() }).unwrap();
        for _ in 0..3 {
            release.send(()).unwrap();
        }
        for b in blockers {
            b.join().unwrap();
        }
        assert_eq!(request.join().unwrap(), Ok((300, 200)), "移動先から読む");
    }

    #[test]
    fn serves_reference_images_by_id() {
        let dir = tempfile::tempdir().unwrap();
        let state = state_with_session(dir.path());
        let kept = dir.path().join("kept.png");
        write_dummy(&kept, 300, 200);
        *state.references() = crate::state::ReferenceSet {
            generation: 1,
            epoch: 1,
            items: vec![crate::similar::references::Reference { path: kept, label: "風景".into() }],
        };
        assert_eq!(size(&serve(&state, "/ref/1/0").unwrap()), (300, 200));
        assert_eq!(size(&serve(&state, "/refpreview/1/0").unwrap()), (300, 200));
        assert!(serve(&state, "/ref/2/0").unwrap_err().contains("古い画面"));
        assert!(serve(&state, "/refpreview/2/0").unwrap_err().contains("古い画面"));
        assert!(serve(&state, "/ref/1/5").unwrap_err().contains("見つかりません"));
    }

    #[test]
    fn rejects_stale_or_unknown_requests() {
        let dir = tempfile::tempdir().unwrap();
        let state = state_with_session(dir.path());
        assert!(serve(&state, "/preview/2/0").unwrap_err().contains("古い画面"));
        assert!(serve(&state, "/preview/1/5").unwrap_err().contains("見つかりません"));
        assert!(serve(&state, "/nope").unwrap_err().contains("不正"));
        assert!(serve(&state, "/conflict/1/incoming").unwrap_err().contains("確認中ではありません"));
    }

    #[test]
    fn serves_moved_image_and_both_sides_of_a_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let state = state_with_session(dir.path());
        let target = dir.path().join("t");
        std::fs::create_dir(&target).unwrap();
        // 移動した後も、移動先から表示できる
        state
            .session()
            .as_mut()
            .unwrap()
            .session
            .apply(Action::MoveTo { dir: target.clone(), label: "t".into() })
            .unwrap();
        assert!(!dir.path().join("a.png").exists());
        assert_eq!(size(&serve(&state, "/preview/1/0").unwrap()), (300, 200));
        assert_eq!(size(&serve(&state, "/grid/1/0").unwrap()), (300, 200));

        write_dummy(&target.join("b.png"), 50, 40);
        state.session().as_mut().unwrap().session.apply(Action::MoveTo { dir: target, label: "t".into() }).unwrap();
        assert_eq!(size(&serve(&state, "/conflict/1/incoming").unwrap()), (300, 200));
        assert_eq!(size(&serve(&state, "/conflict/1/existing").unwrap()), (50, 40));
    }
}
