//! アプリと同じ設定ファイル・回数の記録の場所（Tauri の `app_config_dir()` / `app_data_dir()` と同じ規則）。

use std::path::PathBuf;

/// アプリの識別子（`tauri.conf.json` の `identifier`）
pub const IDENTIFIER: &str = "io.github.laplusdestiny.lumiwake";

/// MCP のモードが読み書きするファイル
#[derive(Debug, Clone)]
pub struct Paths {
    /// 設定ファイル（config.toml）
    pub config: PathBuf,
    /// 振り分けた回数の記録（usage.json。読むだけ）
    pub usage: PathBuf,
}

/// アプリと同じ場所。OS の設定フォルダが決まらなければ None
pub fn default_paths() -> Option<Paths> {
    Some(Paths {
        config: dirs::config_dir()?.join(IDENTIFIER).join("config.toml"),
        usage: dirs::data_dir()?.join(IDENTIFIER).join("usage.json"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn default_paths_follow_the_tauri_layout() {
        let p = default_paths().expect("このテスト環境では設定フォルダが決まる");
        assert!(p.config.ends_with(Path::new(IDENTIFIER).join("config.toml")));
        assert!(p.usage.ends_with(Path::new(IDENTIFIER).join("usage.json")));
        assert_eq!(IDENTIFIER, "io.github.laplusdestiny.lumiwake");
    }
}
