//! AI（MCP）から設定の最適化を任せるためのモード（`lumiwake --mcp`）。
//! 設定ファイル（振り分け先とキー）を読み書きし、振り分けた回数を読む。画像ファイルは扱わない。

pub mod paths;
mod server;
pub mod tools;

use rmcp::ServiceExt;

/// 標準入出力の MCP サーバーとして、クライアントが標準入力を閉じるまで動く
pub fn run_stdio() -> Result<(), String> {
    let paths = paths::default_paths().ok_or("設定フォルダの場所が決まりません")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("MCP のモードを起動できません: {e}"))?;
    runtime.block_on(async {
        let service = server::LumiwakeServer::new(paths)
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| format!("MCP のクライアントとつなげません: {e}"))?;
        service.waiting().await.map_err(|e| e.to_string())?;
        Ok(())
    })
}
