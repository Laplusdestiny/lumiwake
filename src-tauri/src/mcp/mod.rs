//! AI（MCP）から設定の最適化を任せるためのモード（`lumiwake --mcp`）。
//! 設定ファイル（振り分け先とキー）を読み書きし、振り分けた回数を読む。画像ファイルは扱わない。

pub mod paths;
pub mod tools;
