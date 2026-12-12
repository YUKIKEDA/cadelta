# リファレンス

CLI コマンド、出力ファイルスキーマ、ワークスペース構成・ライセンス一覧の正確な仕様です。Rust クレート内部の全公開型・関数・トレイトの API リファレンスは `cargo doc --workspace --no-deps --open` で生成される Rustdoc を参照してください。

| ページ | 内容 |
| --- | --- |
| {doc}`cli` | `cadelta` CLI（`inspect`・`diff`・`gen-samples`）の引数・オプション・終了コード |
| {doc}`output-formats` | `diff_manifest.json`・`diff_result.glb`・`edges.bin`・`edges.json` の厳密なフォーマット仕様 |
| {doc}`crates-and-licenses` | ワークスペース構成・Rustdoc モジュール一覧・依存クレートおよびライセンス一覧 |

```{toctree}
:maxdepth: 2

cli
output-formats
crates-and-licenses
```
