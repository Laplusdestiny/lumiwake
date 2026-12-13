// リリースビルドの Windows で余計なコンソールウィンドウを出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // AI（Claude など）から MCP でつなぐときは、画面を作らずに標準入出力のサーバーとして動く
    if std::env::args().skip(1).any(|a| a == "--mcp") {
        if let Err(e) = lumiwake_lib::mcp::run_stdio() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    lumiwake_lib::run()
}
