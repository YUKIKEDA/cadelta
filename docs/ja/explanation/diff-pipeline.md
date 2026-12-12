# 差分比較パイプラインのアルゴリズムと数理

`cadelta-core` が STEP ファイルから面単位の 5 状態差分を算出する 4 段階のアルゴリズムを数式とともに解説します。

## 第 1 段階：STEP 展開・パニックガード付きテッセレーション

`step_loader::load_step` は `ruststep::parser::parse` で ISO-10303-21 データセクションを解析し、`truck_stepio::r#in::Table` から全シェルを抽出します。不正な STEP 入力でカーネルが異常終了しないよう、`to_compressed_shell` と `robust_triangulation` を `std::panic::catch_unwind` で保護し、すべて型付きエラー `CadeltaError::StepParse` へ変換します。

各面から三角形メッシュを取得し、面積重み付き重心 $c$・単位法線 $n$・AABB・曲面種別（`Plane` / `Cylinder` / `Cone` / `Sphere` / `Torus` / `BSpline` / `Swept`）と解析曲面パラメータを事前計算します。

## 第 2 段階：剛体位置合わせ（24 姿勢主軸探索 ＋ Point-to-Plane ICP）

1. **`Auto` 恒等変換ガード**：変換前の点群から最近傍距離の **60% トリム分位 RMSE** を計算し、`linear_mm` 以内であれば位置ずれなしと判定してスキップします（新規パーツ追加による重心シフトの誤補正を防止）。
2. **主軸（PCA）24 姿勢探索**：両モデルの共分散固有ベクトルから正規直交基底 $U_P, U_Q \in \mathrm{SO}(3)$ を求め、固有値縮退にも対応できるよう正六面体群 $O \subset \mathrm{SO}(3)$ の **24 通りの回転候補**を内部 3D KD-Tree で全評価します。
3. **6 自由度線形化 Point-to-Plane ICP**：微小回転 $\omega$ と微小並進 $t$ をまとめた $\xi = [\omega^\top, t^\top]^\top \in \mathbb{R}^6$ に対し、ヤコビアン行 $J_i = [(q_i \times n_{p,i})^\top,\; n_{p,i}^\top]$ と残差 $r_i = (q_i - p_i) \cdot n_{p,i}$ から Levenberg-Marquardt 正規方程式を解きます。

$$
\left( \sum_{i \in \mathcal{I}} J_i^\top J_i + \lambda I_6 \right) \xi = -\sum_{i \in \mathcal{I}} J_i^\top r_i
$$

得られた $\omega$ はロドリゲスの回転公式 $\exp([\omega]_\times) \in \mathrm{SO}(3)$ で厳密に直交性を保ったまま累積更新します。インライア集合 $\mathcal{I}$ は、反復回数に応じたアニーリング下限（初期 6 反復は `5.0 mm`、以降 `0.5 mm`）と法線一致条件（$n_q \cdot n_p > 0.5$）で選定します。

## 第 3 段階：2 段階面マッチングと `TrimModified` 分離

1. **ステージ 1（`Unchanged`）**：曲面種別一致・AABB 交差・法線角差 $\le \varepsilon_{\text{ang}}$・相対面積差 $\le \varepsilon_{\text{area}}$・点-三角形最短距離 $\le 2\varepsilon_{\text{lin}}$ を満たす面を確定します。
2. **ステージ 2A（`TrimModified`）**：残余面のうち基底の解析曲面（平面の法線・オフセット、円筒の軸・半径、球の中心・半径）が一致するペアを `TrimModified` と判定し、境界トリムのみの変化を面移動から分離します。
3. **ステージ 2B（`Modified`）**：残る近傍ペアについて、Ericson の点-三角形厳密最短距離アルゴリズムで `max_deviation_mm` と `mean_deviation_mm` を算出し、`max_match_distance_mm` 以内なら `Modified` として対応付けます。
4. **形状ハッシュキャッシュ**：パーツの面数・曲面種別・量子化面積のソート列から位置不変ハッシュを計算し、同一 `(old_hash, new_hash, 相対重心ベクトル)` のペアでは面比較結果を再利用します（`instance_cache_hits`）。
