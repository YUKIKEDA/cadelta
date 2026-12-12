# Third-Party Notices

`cadelta` is licensed under the **Apache License 2.0** (`LICENSE`).
All direct runtime and build dependencies use permissive licenses (Apache-2.0 / MIT / BSD / Zlib) with **zero GPL and zero LGPL dependencies**.

## Rust Crates (`Cargo.toml`)

| Crate | License | Purpose |
| --- | --- | --- |
| `truck-base`, `truck-geometry`, `truck-topology`, `truck-modeling`, `truck-polymesh`, `truck-meshalgo`, `truck-stepio` | Apache-2.0 | Pure Rust B-Rep CAD kernel, STEP I/O, and tessellation |
| `ruststep` | MIT / Apache-2.0 | ISO 10303-21 STEP parser |
| `nalgebra` | Apache-2.0 | Linear algebra, PCA, and 6-DoF Point-to-Plane ICP |
| `rayon` | MIT / Apache-2.0 | Data parallelism |
| `serde`, `serde_json` | MIT / Apache-2.0 | Manifest and report serialization |
| `thiserror` | MIT / Apache-2.0 | Typed error definitions |
| `clap` | MIT / Apache-2.0 | CLI argument parsing |

## Web Viewer (`viewer/package.json`)

| Package | License | Purpose |
| --- | --- | --- |
| `svelte` | MIT | UI framework (Svelte 5 Runes) |
| `three` | MIT | WebGL 3D rendering engine |
| `vite`, `@sveltejs/vite-plugin-svelte`, `typescript` | MIT / Apache-2.0 | Frontend build and type checking |
| `oxlint`, `oxfmt` | MIT | High-speed linter and formatter (dev only) |
