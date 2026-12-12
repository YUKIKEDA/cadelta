# チュートリアル

同梱の ISO-10303-21 STEP フィクスチャ（`fixtures/*.step`）を使いながら、`cadelta` の基本操作と実務パターンを体験するガイドです。

- **{doc}`quickstart`**：`fixtures/block_old.step` / `block_new.step` を対象に、`cadelta` CLI・Rust API・出力ファイル・Web ビューアまでを一通り通します。
- **{doc}`alignment-and-multishell`**：並進＋37° 回転した `aligned_*.step` に対する自動剛体位置合わせ、曲面ソリッド `cylinder_*.step`、および複数シェルと形状キャッシュが効く `multishell_*.step` を検証します。

```{toctree}
:maxdepth: 1

quickstart
alignment-and-multishell
```
