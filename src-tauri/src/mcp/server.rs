//! `rmcp` の標準入出力サーバー。ツールの本体は `tools.rs` にあり、ここは引数の受け渡しと結果の JSON 化だけを行う。

use super::paths::Paths;
use super::tools::{self, TargetRef};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{schemars, tool, tool_handler, tool_router, ServerHandler};
use serde::{Deserialize, Serialize};

const INSTRUCTIONS: &str = "Lumiwake（キーボードで画像をフォルダへ振り分けるアプリ）の設定を読み書きする。\
振り分け先（フォルダ）とキー割り当ての確認・追加・削除・並べ替え・変更ができ、get_usage で振り分け先ごとの振り分けた回数を読める。\
画像ファイルは扱わない（移動・削除はしない）。変更はアプリの画面から保存するときと同じ検証を通ったものだけが書かれ、\
変更前の設定は同じフォルダの config.toml.bak に残る。起動中のアプリは変更を自動で読み直す。\
キーの書き方は list_keys で確かめる。キーを入れ替えるときは apply_keymap でまとめて変える。";

/// 振り分け先の指定
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct TargetParam {
    /// 振り分け先のフォルダのパス（get_config の path と同じ書き方）
    path: Option<String>,
    /// 振り分け先の今のキー（path がなければこちらで指す）
    key: Option<String>,
}

impl From<TargetParam> for TargetRef {
    fn from(t: TargetParam) -> Self {
        TargetRef { path: t.path, key: t.key }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct UsageParams {
    /// 今日を含めた直近の日数（例: 30）。省略すると全期間
    days: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AddTargetParams {
    /// 振り分け先にするフォルダのパス（存在するフォルダ）
    path: String,
    /// 割り当てるキー（例: 1、Shift+1）
    key: String,
    /// 表示名（省略するとフォルダ名）
    name: Option<String>,
    /// 挿入する位置（0 から。省略すると末尾）
    position: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct TargetOnlyParams {
    target: TargetParam,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ReorderParams {
    /// 新しい並び順。すべての振り分け先をちょうど 1 回ずつ
    order: Vec<TargetParam>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct UpdateTargetParams {
    target: TargetParam,
    /// 新しいキー
    key: Option<String>,
    /// 新しい表示名（空文字ならフォルダ名に戻す）
    name: Option<String>,
    /// 類似画像の確認で、この振り分け先の画像とも比べるか
    similar: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ActionKeyParams {
    /// 操作キーの名前（get_config の action_keys[].action。skip・delete・undo など）
    action: String,
    /// 新しいキー
    key: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct Assignment {
    target: TargetParam,
    /// 新しいキー
    key: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct KeymapParams {
    /// 振り分け先とキーの組
    assignments: Vec<Assignment>,
}

/// ツールの結果を JSON の文字列にする。エラーは MCP のツールエラー（isError）として返る
fn json<T: Serialize>(result: Result<T, String>) -> Result<String, String> {
    result.and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string()))
}

#[derive(Clone)]
pub struct LumiwakeServer {
    paths: Paths,
}

impl LumiwakeServer {
    pub fn new(paths: Paths) -> Self {
        LumiwakeServer { paths }
    }
}

#[tool_router]
impl LumiwakeServer {
    #[tool(description = "今の設定（振り分け先の並び・キー・表示名・パス、操作キー、削除フォルダ）と検証の結果を返す")]
    async fn get_config(&self) -> Result<String, String> {
        json(tools::get_config(&self.paths))
    }

    #[tool(
        description = "振り分け先ごとの振り分けた回数と最後に振り分けた日を返す。days で直近の日数に絞れる。キー割り当ての見直しに使う"
    )]
    async fn get_usage(&self, Parameters(p): Parameters<UsageParams>) -> Result<String, String> {
        json(tools::get_usage(&self.paths, p.days, crate::usage::today()))
    }

    #[tool(description = "キーの書き方、予約キー（効かないことがあるキー）、今使われているキーを返す")]
    async fn list_keys(&self) -> Result<String, String> {
        json(tools::list_keys(&self.paths))
    }

    #[tool(description = "振り分け先を追加する（存在するフォルダだけ）")]
    async fn add_target(&self, Parameters(p): Parameters<AddTargetParams>) -> Result<String, String> {
        json(tools::add_target(&self.paths, p.path, p.key, p.name, p.position))
    }

    #[tool(description = "振り分け先を設定から外す（フォルダや画像には触れない）")]
    async fn remove_target(&self, Parameters(p): Parameters<TargetOnlyParams>) -> Result<String, String> {
        json(tools::remove_target(&self.paths, p.target.into()))
    }

    #[tool(description = "振り分け先の並び順を変える（すべての振り分け先を新しい順に 1 回ずつ渡す）")]
    async fn reorder_targets(&self, Parameters(p): Parameters<ReorderParams>) -> Result<String, String> {
        json(tools::reorder_targets(&self.paths, p.order.into_iter().map(Into::into).collect()))
    }

    #[tool(description = "振り分け先のキー・表示名・類似画像の比較を変える（指定した項目だけ）")]
    async fn update_target(&self, Parameters(p): Parameters<UpdateTargetParams>) -> Result<String, String> {
        json(tools::update_target(&self.paths, p.target.into(), p.key, p.name, p.similar))
    }

    #[tool(description = "操作キー（スキップ・削除・取り消しなど）を変える")]
    async fn set_action_key(&self, Parameters(p): Parameters<ActionKeyParams>) -> Result<String, String> {
        json(tools::set_action_key(&self.paths, p.action, p.key))
    }

    #[tool(description = "複数の振り分け先のキーをまとめて変える（キーの入れ替えもできる）")]
    async fn apply_keymap(&self, Parameters(p): Parameters<KeymapParams>) -> Result<String, String> {
        let assignments = p.assignments.into_iter().map(|a| (a.target.into(), a.key)).collect();
        json(tools::apply_keymap(&self.paths, assignments))
    }
}

#[tool_handler]
impl ServerHandler for LumiwakeServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("lumiwake", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn params<T: serde::de::DeserializeOwned>(v: Value) -> Parameters<T> {
        Parameters(serde_json::from_value(v).unwrap())
    }

    fn parse(result: Result<String, String>) -> Value {
        serde_json::from_str(&result.unwrap()).unwrap()
    }

    /// 各ツールが引数を本体へ渡し、結果を JSON で返す（本体の細かい動きは tools.rs のテストで確かめる）
    #[tokio::test]
    async fn tools_pass_arguments_through_and_return_json() {
        let dir = tempfile::tempdir().unwrap();
        let folder = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            path.to_string_lossy().into_owned()
        };
        let (a, b) = (folder("a"), folder("b"));
        let server = LumiwakeServer::new(Paths {
            config: dir.path().join("conf").join("config.toml"),
            usage: dir.path().join("usage.json"),
        });
        server.add_target(params(json!({ "path": a, "key": "1" }))).await.unwrap();
        server.add_target(params(json!({ "path": b, "key": "2", "name": "人物" }))).await.unwrap();

        let usage = parse(server.get_usage(params(json!({ "days": 7 }))).await);
        assert_eq!(usage["targets"].as_array().unwrap().len(), 2);
        assert_eq!(usage["targets"][0]["count"], 0);
        let keys = parse(server.list_keys().await);
        assert!(keys["used"].as_array().unwrap().iter().any(|k| k["key"] == "1"));

        server.reorder_targets(params(json!({ "order": [{ "path": b }, { "path": a }] }))).await.unwrap();
        server.update_target(params(json!({ "target": { "key": "1" }, "name": "風景" }))).await.unwrap();
        server.set_action_key(params(json!({ "action": "skip", "key": "Shift+9" }))).await.unwrap();
        server
            .apply_keymap(params(json!({ "assignments": [
                { "target": { "path": a }, "key": "2" },
                { "target": { "path": b }, "key": "1" }
            ] })))
            .await
            .unwrap();
        server.remove_target(params(json!({ "target": { "path": a } }))).await.unwrap();

        let config = parse(server.get_config().await);
        let targets = config["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 1);
        assert_eq!(
            (&targets[0]["path"], &targets[0]["key"], &targets[0]["name"]),
            (&json!(b), &json!("1"), &json!("人物"))
        );
        let skip = config["action_keys"].as_array().unwrap().iter().find(|k| k["action"] == "skip").unwrap();
        assert_eq!(skip["key"], "Shift+9");

        let err = server.remove_target(params(json!({ "target": { "key": "9" } }))).await.unwrap_err();
        assert!(!err.is_empty(), "見つからなければツールのエラーとして返す");
    }
}
