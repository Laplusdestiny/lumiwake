---
title: AI と連携する（MCP）
description: Claude などの AI に、振り分け先とキー割り当ての見直しを任せる
---

Lumiwake は [MCP（Model Context Protocol）](https://modelcontextprotocol.io/) に対応しています。Claude Desktop や Claude Code などの AI から Lumiwake の設定を読み書きできるので、振り分け先の登録・並べ替えや、よく使う振り分け先に押しやすいキーを割り当て直す作業を AI に任せられます。

## できること・できないこと

できること:

- 今の設定（振り分け先の並び・キー・表示名・フォルダ、操作キー）を読む
- 振り分け先ごとの **振り分けた回数** を読む（期間を指定できる）
- 振り分け先の追加・設定から外す・並べ替え、キーと表示名の変更、操作キーの変更

できないこと:

- 画像ファイルの移動・削除、仕分け元の読み込み（AI は画像を扱いません）
- 一般の設定（削除フォルダ・終了時の動作など）の変更

## つなぎ方

AI のアプリに「`Lumiwake の実行ファイル --mcp` を起動する」と一度登録するだけです。あとは AI が必要なときに自動で起動します。Lumiwake を起動しておく必要はありません。

### 実行ファイルの場所

- **Windows**: スタートメニューの Lumiwake を右クリック →「ファイルの場所を開く」→ ショートカットを右クリック →「プロパティ」の「リンク先」。既定では `C:\Program Files\Lumiwake\` の中にあります
- **Linux（.deb）**: `dpkg -L lumiwake | grep /bin/` で確かめられます
- **Linux（AppImage）**: AppImage のファイルそのもの（例: `/home/me/Apps/Lumiwake_x.y.z_amd64.AppImage`）

### Claude Code

```sh
claude mcp add lumiwake -- "<実行ファイルの場所>" --mcp
```

### Claude Desktop

設定ファイル `claude_desktop_config.json`（Claude Desktop の「設定 → 開発者 → 設定を編集」から開けます）の `mcpServers` に足して、Claude Desktop を再起動します。

```json
{
  "mcpServers": {
    "lumiwake": {
      "command": "C:\\Program Files\\Lumiwake\\Lumiwake.exe",
      "args": ["--mcp"]
    }
  }
}
```

`command` は実際の実行ファイルの場所に置き換えてください（Windows ではパスの `\` を `\\` と書きます）。

## 頼み方の例

- 「Lumiwake の振り分け先を一覧にして」
- 「直近 30 日によく振り分けたフォルダほど押しやすいキー（1、2、3…）になるように、キー割り当てを見直して」
- 「`D:\Pictures\整理済み\旅行` を振り分け先に追加して、キーは 6 にして」
- 「振り分け先を、よく使う順に並べ替えて」

## 変更の安全のために

- 変更は、設定画面から保存するときと同じ検証（キーの重複など）を通ったものだけが書かれます。通らなければ何も書かず、理由が AI に返ります
- 書く前に、変更前の設定が同じフォルダの `config.toml.bak` に残ります。元に戻したいときは、Lumiwake を閉じてから `config.toml.bak` を `config.toml` にコピーしてください（設定ファイルの場所は設定画面の「設定ファイル」で確かめられます）
- Lumiwake を起動していれば、数秒以内に変更を読み直して画面に反映します。設定画面で編集中のときは読み直さずに知らせるので、「ファイルから再読み込み」で読み直してください（そのまま保存すると AI の変更を上書きするため、保存は断られます）

## 振り分けた回数の記録

キー割り当ての見直しのために、Lumiwake は振り分け先ごと・日ごとの振り分けた回数を記録しています。

- 振り分けキー（またはクリック）で移動した画像を数えます。同名ファイルの確認で「上書き」「両方残す」を選んだ場合も数えます。削除・スキップは数えません。取り消すと数も戻ります
- 振り分け先は、設定に書かれたフォルダのパスで区別します。キーや表示名を変えても記録は続きます
- 保存場所は、Linux では `~/.local/share/io.github.laplusdestiny.lumiwake/usage.json`、Windows では `%APPDATA%\io.github.laplusdestiny.lumiwake\usage.json` です。この PC の外には送りません。消しても問題ありません（数え直しになるだけです）。2 年より前の記録は自動で消えます
