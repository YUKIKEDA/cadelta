# CLI リファレンス (`cadelta`)

`cadelta` は `crates/cadelta-cli` からビルドされる単体バイナリです。

## サブコマンド一覧

```text
cadelta inspect <step> [--deflection <mm>] [-o <file.json>]
cadelta diff <old_step> <new_step> [-o <output_dir>] [options]
cadelta gen-samples <output_dir>
```

## `cadelta inspect`

| オプション | 既定値 | 説明 |
| --- | --- | --- |
| `<step>` | （必須） | 検査対象の STEP ファイルパス |
| `--deflection <mm>` | `0.05` | テッセレーション許容弦誤差（mm） |
| `-o`, `--out <file.json>` | 標準出力 | 検査レポート JSON の出力先ファイルパス |

## `cadelta diff`

| オプション | 既定値 | 説明 |
| --- | --- | --- |
| `<old_step>` | （必須） | 基準（旧）STEP ファイルパス |
| `<new_step>` | （必須） | 比較対象（新）STEP ファイルパス |
| `-o`, `--out <output_dir>` | `cadelta_out` | 成果物一式の出力ディレクトリ |
| `--linear-tol <mm>` | `0.01` | 距離許容誤差（mm） |
| `--angular-tol <deg>` | `0.5` | 角度許容誤差（deg） |
| `--area-tol <ratio>` | `0.001` | 相対面積許容比率 |
| `--max-match-dist <mm>` | `5.0` | `Modified` 最大探索距離（mm） |
| `--deflection <mm>` | `0.05` | テッセレーション許容弦誤差（mm） |
| `--align <mode>` | `auto` | 位置合わせモード（`auto` / `none` / `inertia` / `icp`） |
| `--no-glb` | 無効 | `diff_result.glb` 出力を省略 |
| `--no-edges` | 無効 | `edges.bin` / `edges.json` 出力を省略 |

## `cadelta gen-samples`

4 組（8 ファイル）の ISO-10303-21 STEP サンプルペアを指定ディレクトリへ生成します。

- `block_old.step` / `block_new.step`（高さ 20 mm → 22 mm）
- `aligned_old.step` / `aligned_new.step`（並進 `(+145, -82, +40) mm` ＋ Z 軸周り `37°` 回転）
- `cylinder_old.step` / `cylinder_new.step`（回転スイープ円筒ソリッド）
- `multishell_old.step` / `multishell_new.step`（ベース＋同一柱 4 本 vs 追加リブ、5 シェル vs 6 シェル）
