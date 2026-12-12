# 剛体位置合わせ・曲面・マルチシェル比較

このチュートリアルでは、同梱フィクスチャのうち **位置ずれモデル（`aligned_*.step`）**、**円筒曲面（`cylinder_*.step`）**、**マルチシェルアセンブリ（`multishell_*.step`）** の 3 パターンを実行・検証します。

## 1. 並進・回転ずれしたモデルの自動位置合わせ

`fixtures/aligned_new.step` は、`aligned_old.step` に対して並進 `(+145, -82, +40) mm` と Z 軸周り `37°` 回転を加えた STEP ファイルです。既定の `AlignmentMode::Auto` のまま比較を実行します。

```bash
$ cargo run -p cadelta-cli -- diff \
    fixtures/aligned_old.step \
    fixtures/aligned_new.step \
    -o out_aligned
```

```text
cadelta diff complete in 12.6 ms | Unchanged=6 TrimModified=0 Modified=0 Added=0 Removed=0 | max_dev=0.000 mm
```

`out_aligned/diff_manifest.json` の `alignment` には、初期 RMSE（> 50 mm）から主軸 24 姿勢＋Point-to-Plane ICP によって 0.05 mm 未満まで収束した 4×4 変換行列が記録されます。

## 2. 曲面ソリッド（円筒）の比較

`fixtures/cylinder_old.step`（半径 15 mm・高さ 30 mm）と `cylinder_new.step`（半径 15 mm・高さ 33 mm）は、`truck-modeling` の回転スイープ（`rsweep`）で生成した非平面ソリッドです。

```bash
$ cargo run -p cadelta-cli -- diff \
    fixtures/cylinder_old.step \
    fixtures/cylinder_new.step \
    -o out_cyl \
    --align none
```

曲面は `SurfaceType::Cylinder` / `Swept` として分類され、円筒側面のトリム変更と上面の 3 mm オフセットが検出されます。

## 3. マルチシェルアセンブリと形状ハッシュキャッシュ

`fixtures/multishell_old.step`（ベースプレート＋同一柱 4 本 = 5 シェル）と `multishell_new.step`（さらに補強リブ 1 本を追加 = 6 シェル）を比較します。

```bash
$ cargo run -p cadelta-cli -- diff \
    fixtures/multishell_old.step \
    fixtures/multishell_new.step \
    -o out_asm \
    --align none
```

```text
cadelta diff complete in 45.9 ms | Unchanged=30 TrimModified=0 Modified=0 Added=6 Removed=0 | max_dev=0.000 mm
```

`out_asm/diff_manifest.json` の `summary` を確認すると、4 本の同一柱に対して **`instance_cache_hits: 3`** が記録されており、2 本目以降の面マッチング計算が形状ハッシュキャッシュから再利用されていることが分かります。
