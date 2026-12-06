//! 類似画像の確認で比べる、振り分け先フォルダの画像（参照画像）を集める。
//! 参照画像は比べるために見せるだけで、削除・移動はしない。

use crate::config::{SortOrder, Target};
use crate::format::Format;
use crate::scanner::{self, ScanOptions};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// 振り分け先にある画像 1 枚
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// 実体のパス（判定結果のキーにもなる）
    pub path: PathBuf,
    /// 印に出す文字（「風景」「風景／2025」）
    pub label: String,
}

/// `similar = true` の振り分け先から、サブフォルダまで含めて参照画像を集める（振り分け先の順、その中はパスの順）。
/// `skip` に含まれる実体のパス（セッションの画像・このセッションで移動した画像）と削除フォルダの中は除く。
/// 見つからない・読めない振り分け先は飛ばす。入れ子の振り分け先の画像は 1 回だけ
pub fn collect(
    targets: &[Target],
    delete_folder: Option<&Path>,
    skip: &HashSet<PathBuf>,
    is_supported: impl Fn(Format) -> bool + Copy,
) -> Vec<Reference> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut refs = Vec::new();
    for target in targets.iter().filter(|t| t.similar) {
        let opts = ScanOptions {
            root: target.path.clone(),
            include_subdirs: true,
            exclude: delete_folder.map(Path::to_path_buf).into_iter().collect(),
            order: SortOrder::NameAsc,
        };
        let Ok(found) = scanner::scan(&opts, is_supported) else { continue };
        let root = dunce::canonicalize(&target.path).unwrap_or_else(|_| target.path.clone());
        let name = target.display_name();
        let links: HashSet<&PathBuf> = found.links.iter().collect();
        for place in &found.images {
            // リンクは実体のパスで扱う（仕分け元の画像を指すリンクを別の画像として出すと、
            // 「これだけ残す」で実体のファイルを削除予定にしてしまう）
            let path = if links.contains(place) {
                dunce::canonicalize(place).unwrap_or_else(|_| place.clone())
            } else {
                place.clone()
            };
            if skip.contains(&path) || !seen.insert(path.clone()) {
                continue;
            }
            refs.push(Reference { label: label(&name, &root, place), path });
        }
    }
    refs
}

/// 振り分け先の表示名に、画像のあるサブフォルダの相対パスを「／」でつなぐ（直下なら表示名だけ）
fn label(name: &str, root: &Path, path: &Path) -> String {
    let sub: Vec<String> = path
        .parent()
        .and_then(|dir| dir.strip_prefix(root).ok())
        .map(|rel| rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    std::iter::once(name.to_owned()).chain(sub).collect::<Vec<_>>().join("／")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::tests::write_dummy;

    fn target(name: &str, path: &Path, similar: bool) -> Target {
        Target { key: "1".into(), name: name.into(), path: path.to_path_buf(), similar }
    }

    fn real(p: &Path) -> PathBuf {
        dunce::canonicalize(p).unwrap()
    }

    fn png(_: Format) -> bool {
        true
    }

    #[test]
    fn collects_only_targets_marked_similar_including_subfolders() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(a.join("sub")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        write_dummy(&a.join("1.png"), 8, 6);
        write_dummy(&a.join("sub").join("2.png"), 8, 6);
        write_dummy(&b.join("3.png"), 8, 6);
        let refs = collect(&[target("風景", &a, true), target("", &b, false)], None, &HashSet::new(), png);
        let paths: Vec<_> = refs.iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, [real(&a.join("1.png")), real(&a.join("sub").join("2.png"))]);
        let labels: Vec<_> = refs.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["風景", "風景／sub"]);
        // 表示名がなければフォルダ名
        let refs = collect(&[target("", &a, true)], None, &HashSet::new(), png);
        assert_eq!(refs[1].label, "a／sub");
    }

    #[test]
    fn skips_session_images_moved_images_and_the_delete_folder() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::create_dir_all(a.join("trash")).unwrap();
        write_dummy(&a.join("1.png"), 8, 6);
        write_dummy(&a.join("2.png"), 8, 6);
        write_dummy(&a.join("trash").join("3.png"), 8, 6);
        let skip: HashSet<PathBuf> = [real(&a.join("1.png"))].into_iter().collect();
        let refs = collect(&[target("", &a, true)], Some(&a.join("trash")), &skip, png);
        let paths: Vec<_> = refs.iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, [real(&a.join("2.png"))]);
    }

    #[test]
    fn nested_targets_do_not_list_an_image_twice() {
        let dir = tempfile::tempdir().unwrap();
        let (a, inner) = (dir.path().join("a"), dir.path().join("a").join("inner"));
        std::fs::create_dir_all(&inner).unwrap();
        write_dummy(&inner.join("x.png"), 8, 6);
        let refs = collect(&[target("", &a, true), target("", &inner, true)], None, &HashSet::new(), png);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].path, real(&inner.join("x.png")));
    }

    #[cfg(unix)]
    #[test]
    fn links_to_session_images_are_not_listed() {
        // 振り分け先の中のリンクが仕分け元の画像を指していたら、同じファイルなので出さない
        // （出すと「これだけ残す」で実体のファイルを削除予定にしてしまう）
        let dir = tempfile::tempdir().unwrap();
        let (src, a) = (dir.path().join("src"), dir.path().join("a"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&a).unwrap();
        write_dummy(&src.join("1.png"), 8, 6);
        write_dummy(&dir.path().join("elsewhere.png"), 8, 6);
        std::os::unix::fs::symlink(src.join("1.png"), a.join("link.png")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("elsewhere.png"), a.join("other.png")).unwrap();
        let skip: HashSet<PathBuf> = [real(&src.join("1.png"))].into_iter().collect();
        let refs = collect(&[target("", &a, true)], None, &skip, png);
        let paths: Vec<_> = refs.iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, [real(&dir.path().join("elsewhere.png"))], "ほかを指すリンクは実体のパスで出す");
        assert_eq!(refs[0].label, "a");
    }

    #[test]
    fn missing_target_folders_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        write_dummy(&a.join("1.png"), 8, 6);
        let targets = [target("", &dir.path().join("missing"), true), target("", &a, true)];
        let refs = collect(&targets, None, &HashSet::new(), png);
        assert_eq!(refs.len(), 1);
    }

    #[test]
    fn unsupported_formats_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        write_dummy(&a.join("1.png"), 8, 6);
        let refs = collect(&[target("", &a, true)], None, &HashSet::new(), |f| f != Format::Png);
        assert!(refs.is_empty());
    }
}
