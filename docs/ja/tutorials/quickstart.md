# クイックスタート：STEP 部品の差分比較

リポジトリ同梱の `fixtures/block_old.step`（`100 × 60 × 20 mm`）と `fixtures/block_new.step`（`100 × 60 × 22 mm`）を比較し、`Unchanged` / `TrimModified` / `Modified` の分離と成果物出力までを体験します。

**到達目標**

1. `cadelta inspect` と `cadelta diff` で同梱 STEP フィクスチャを検査・比較する。
2. Rust API（`cadelta_core::DiffEngine`）から比較を実行し、面ごとの面積差・最大偏差を読み取る。
3. 出力された `diff_manifest.json`・`diff_result.glb`・`edges.bin` を Web ビューアで確認する。

## パイプライン全体像

```mermaid
flowchart LR
  S["STEP (old / new)"] --> L["1. step_loader\ntruck-stepio + meshalgo\n面・エッジ抽出"]
  L --> A["2. aligner\n主軸 24 姿勢探索\n+ Point-to-Plane ICP"]
  A --> M["3. matcher\n2 段階面マッチング\n形状ハッシュキャッシュ"]
  M --> E["4. exporter\n純 Rust GLB 2.0\nedges.bin / manifest.json"]
```

## ステップ 1：テストとフィクスチャの確認

リポジトリ直下で `cargo test --workspace` を実行すると、`fixtures/*.step` に対する統合テスト 4 件と Rustdoc の doctest 2 件がすべて実行されます。

```bash
$ cargo test --workspace
```

`fixtures/` にはあらかじめ 4 組（8 ファイル）の ISO-10303-21 STEP ファイルが同梱されています（再生成したい場合は `cargo run -p cadelta-cli -- gen-samples fixtures` を実行します）。

## ステップ 2：CLI で検査・比較を実行する

まず `cadelta inspect` で旧モデルのシェル構成と面数を確認します。

```bash
$ cargo run -p cadelta-cli -- inspect fixtures/block_old.step
```

```json
{
  "file": "fixtures/block_old.step",
  "part_count": 1,
  "total_faces": 6,
  "unique_prototypes": 1,
  "parts": [
    {
      "part_id": "P0",
      "part_name": "Shell_17",
      "face_count": 6,
      "geometry_hash": 14682322902719167327,
      "bbox": {
        "min": [0.0, 0.0, 0.0],
        "max": [100.0, 60.0, 20.0]
      }
    }
  ]
}
```

続いて `cadelta diff` で高さが 2 mm 伸びた `block_new.step` と比較します。

```bash
$ cargo run -p cadelta-cli -- diff \
    fixtures/block_old.step \
    fixtures/block_new.step \
    -o cadelta_out \
    --align none
```

```text
cadelta diff complete in 10.4 ms | Unchanged=1 TrimModified=4 Modified=1 Added=0 Removed=0 | max_dev=2.000 mm
Output written to cadelta_out
```

- **Unchanged (1)**：`Z = 0` の底面（位置・面積とも変化なし）。
- **TrimModified (4)**：4 つの側面（基底の平面自体は移動しておらず、高さ 20 → 22 mm により境界面積だけが拡大）。
- **Modified (1)**：`Z = 20 → 22 mm` に平行移動した上面（`max_deviation_mm = 2.000 mm`）。

## ステップ 3：Rust API から呼び出す

アプリケーションへ組み込む場合は `cadelta-core` の `DiffEngine` を直接呼び出します。

```rust
use std::path::Path;
use cadelta_core::DiffEngine;
use cadelta_core::types::{AlignmentMode, DiffOptions};

fn main() -> cadelta_core::error::Result<()> {
    let engine = DiffEngine::new();
    let opts = DiffOptions {
        alignment: AlignmentMode::None,
        ..DiffOptions::default()
    };

    let manifest = engine.compare(
        Path::new("fixtures/block_old.step"),
        Path::new("fixtures/block_new.step"),
        Some(Path::new("cadelta_out")),
        &opts,
    )?;

    for part in &manifest.parts {
        println!("Part [{}] {}", part.part_id, part.part_name);
        for face in &part.faces {
            println!(
                "  {:12} | {:12} | {:8} | area={:8.2} (dA={:+7.2}) | max_dev={:.3} mm",
                face.face_id,
                face.status.as_str(),
                face.surface_type.as_str(),
                face.area_mm2,
                face.area_delta_mm2,
                face.max_deviation_mm,
            );
        }
    }
    Ok(())
}
```

## ステップ 4：Web 3D ビューアで視覚確認する

```bash
$ cd viewer
$ npm install
$ npm run dev
```

ブラウザでビューアを開き、生成された `cadelta_out/` の 4 ファイル（`diff_manifest.json`・`diff_result.glb`・`edges.bin`・`edges.json`）を読み込むと、面ごとの色分け・B-Rep エッジ重畳・断面クリッピング・面クリック時の偏差表示を確認できます。
