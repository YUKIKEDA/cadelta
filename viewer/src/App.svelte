<script lang="ts">
  import { onMount } from 'svelte';
  import { CadViewer } from './lib/CadViewer';
  import { extractStatusCounts, filterManifestFaces } from './lib/diffUtils';
  import type {
    CameraPreset,
    DiffManifest,
    DiffStatus,
    FaceDiff,
    ProjectionMode,
    SectionAxis,
    ViewMode,
  } from './lib/types';

  const ALL_STATUSES: DiffStatus[] = ['Added', 'Removed', 'Modified', 'TrimModified', 'Unchanged'];

  const STATUS_META: Record<DiffStatus, { label: string; color: string }> = {
    Added: { label: '追加', color: '#22c55e' },
    Removed: { label: '削除', color: '#ef4444' },
    Modified: { label: '形状変更', color: '#f59e0b' },
    TrimModified: { label: 'トリム変更', color: '#38bdf8' },
    Unchanged: { label: '変更なし', color: '#94a3b8' },
  };

  let viewportEl: HTMLDivElement;
  let folderInputEl: HTMLInputElement;
  let viewer: CadViewer | null = null;

  let manifest = $state<DiffManifest | null>(null);
  let activeSource = $state<'asm' | 'plate' | 'local'>('asm');
  let viewMode = $state<ViewMode>('overlay');
  let projectionMode = $state<ProjectionMode>('orthographic');
  let showEdges = $state(true);
  let unchangedOpacity = $state(0.35);
  let sectionAxis = $state<SectionAxis>('none');
  let sectionRatio = $state(0.5);
  let selectedFaceId = $state<string | null>(null);
  let isDraggingFiles = $state(false);
  let viewCubeLabel = $state<string | null>(null);
  let statusFilter = $state<Record<DiffStatus, boolean>>({
    Unchanged: false,
    TrimModified: true,
    Modified: true,
    Added: true,
    Removed: true,
  });
  let loadError = $state<string | null>(null);

  const statusCounts = $derived.by(() => extractStatusCounts(manifest));

  const allFaces = $derived.by(() => filterManifestFaces(manifest, statusFilter));

  const selectedEntry = $derived.by(() => {
    if (!manifest || !selectedFaceId) return null;
    for (const part of manifest.parts) {
      const f = part.faces.find((x) => x.face_id === selectedFaceId);
      if (f) return { partName: part.part_name || part.part_id, face: f };
    }
    return null;
  });

  async function loadSample(name: 'asm' | 'plate') {
    if (!viewer) return;
    activeSource = name;
    loadError = null;
    selectedFaceId = null;
    try {
      manifest = await viewer.loadFromBaseUrl(`/samples/${name}`);
    } catch (err) {
      loadError = err instanceof Error ? err.message : String(err);
    }
  }

  async function loadLocalFiles(files: FileList | null) {
    if (!viewer || !files || files.length === 0) return;
    loadError = null;
    selectedFaceId = null;
    try {
      manifest = await viewer.loadFromFiles(files);
      activeSource = 'local';
    } catch (err) {
      loadError = err instanceof Error ? err.message : String(err);
    }
  }

  function handleSelectFaceRow(face: FaceDiff) {
    selectedFaceId = face.face_id;
    viewer?.highlightAndFocusFace(face.face_id, true);
  }

  function setMode(mode: ViewMode) {
    viewMode = mode;
    viewer?.setViewMode(mode);
  }

  function setProjection(mode: ProjectionMode) {
    projectionMode = mode;
    viewer?.setProjectionMode(mode);
  }

  function toggleEdges() {
    showEdges = !showEdges;
    viewer?.setShowEdges(showEdges);
  }

  function updateUnchangedOpacity(val: number) {
    unchangedOpacity = val;
    viewer?.setUnchangedOpacity(val);
  }

  function updateSection(axis: SectionAxis, ratio: number) {
    sectionAxis = axis;
    sectionRatio = ratio;
    viewer?.setSection(axis, ratio);
  }

  function applyPreset(preset: CameraPreset) {
    viewer?.fitCameraToScene(preset);
  }

  function onFolderInputChange(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    void loadLocalFiles(input.files);
  }

  function onSectionAxisChange(e: Event) {
    const sel = e.currentTarget as HTMLSelectElement;
    updateSection(sel.value as SectionAxis, sectionRatio);
  }

  function onSectionRatioInput(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    updateSection(sectionAxis, parseFloat(input.value));
  }

  function onOpacityInput(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    updateUnchangedOpacity(parseFloat(input.value));
  }

  function onDragOver(ev: DragEvent) {
    ev.preventDefault();
    isDraggingFiles = true;
  }

  function onDragLeave() {
    isDraggingFiles = false;
  }

  async function onDrop(ev: DragEvent) {
    ev.preventDefault();
    isDraggingFiles = false;
    if (ev.dataTransfer?.files?.length) {
      await loadLocalFiles(ev.dataTransfer.files);
    }
  }

  onMount(() => {
    viewer = new CadViewer(viewportEl, {
      onFaceSelected: (face) => {
        selectedFaceId = face ? face.face_id : null;
      },
      onViewCubeHover: (label) => {
        viewCubeLabel = label;
      },
    });
    loadSample('asm');
    return () => {
      viewer?.dispose();
      viewer = null;
    };
  });
</script>

<div class="layout">
  <header class="topbar">
    <div class="brand">
      <strong>cadelta</strong>
      <span class="tag">3D CAD 差分ビューア</span>
    </div>

    <div class="controls">
      <div class="btn-group" title="内蔵サンプル切替">
        <button class:active={activeSource === 'asm'} onclick={() => loadSample('asm')}>
          アセンブリ例
        </button>
        <button class:active={activeSource === 'plate'} onclick={() => loadSample('plate')}>
          プレート例
        </button>
      </div>

      <button
        class:active={activeSource === 'local'}
        onclick={() => folderInputEl.click()}
        title="cadelta diff の出力フォルダを開く"
      >
        フォルダを開く
      </button>
      <input
        bind:this={folderInputEl}
        type="file"
        multiple
        webkitdirectory
        hidden
        onchange={onFolderInputChange}
      />

      <div class="btn-group" title="表示モード切替">
        <button class:active={viewMode === 'overlay'} onclick={() => setMode('overlay')}>
          重ね合わせ
        </button>
        <button class:active={viewMode === 'side-by-side'} onclick={() => setMode('side-by-side')}>
          左右比較
        </button>
      </div>

      <div class="btn-group" title="投影方式切替">
        <button
          class:active={projectionMode === 'orthographic'}
          onclick={() => setProjection('orthographic')}
        >
          平行投影
        </button>
        <button
          class:active={projectionMode === 'perspective'}
          onclick={() => setProjection('perspective')}
        >
          透視投影
        </button>
      </div>

      <button onclick={() => applyPreset('iso')} title="モデル全体へカメラをフィット">
        全体表示
      </button>

      <button class:active={showEdges} onclick={toggleEdges}>B-Rep 稜線</button>

      <div class="section-ctrl">
        <span>断面:</span>
        <select
          value={sectionAxis}
          onchange={onSectionAxisChange}
        >
          <option value="none">オフ</option>
          <option value="x">X 軸</option>
          <option value="y">Y 軸</option>
          <option value="z">Z 軸</option>
        </select>
        {#if sectionAxis !== 'none'}
          <input
            type="range"
            min="0"
            max="1"
            step="0.01"
            value={sectionRatio}
            oninput={onSectionRatioInput}
          />
        {/if}
      </div>
    </div>
  </header>

  <main class="workspace">
    <div
      class="viewport-wrap"
      role="region"
      aria-label="3D 差分ビューポート"
      ondragover={onDragOver}
      ondragleave={onDragLeave}
      ondrop={onDrop}
    >
      <div class="viewport" bind:this={viewportEl}></div>

      {#if viewCubeLabel}
        <div class="viewcube-tip" aria-live="polite">視点: {viewCubeLabel}</div>
      {/if}

      {#if viewMode === 'side-by-side'}
        <div class="split-labels">
          <span>旧モデル (OLD)</span>
          <span>新モデル (NEW)</span>
        </div>
      {/if}

      {#if isDraggingFiles}
        <div class="drop-overlay">
          cadelta diff の出力ファイル（diff_manifest.json / diff_result.glb 等）をドロップ
        </div>
      {/if}

      {#if loadError}
        <div class="error-banner">{loadError}</div>
      {/if}
    </div>

    <aside class="sidebar">
      {#if manifest}
        <section class="summary">
          <h3>差分サマリー ({manifest.summary.elapsed_ms.toFixed(1)} ms)</h3>
          <div class="kpi-grid">
            <div class="kpi">
              <span>パーツ数</span><strong>{manifest.summary.total_parts}</strong>
            </div>
            <div class="kpi">
              <span>キャッシュ</span><strong>{manifest.summary.instance_cache_hits}</strong>
            </div>
            <div class="kpi">
              <span>最大偏差</span>
              <strong>{manifest.summary.max_deviation_mm.toFixed(3)} mm</strong>
            </div>
          </div>

          {#if viewMode === 'overlay'}
            <div class="opacity-row">
              <span>変更なし透過度 ({Math.round(unchangedOpacity * 100)}%)</span>
              <input
                type="range"
                min="0"
                max="1"
                step="0.05"
                value={unchangedOpacity}
                oninput={onOpacityInput}
              />
            </div>
          {/if}

          <div class="filters">
            {#each ALL_STATUSES as st (st)}
              <label class="chip" style={`border-color:${STATUS_META[st].color}`}>
                <input
                  type="checkbox"
                  checked={statusFilter[st]}
                  onchange={() => (statusFilter[st] = !statusFilter[st])}
                />
                <i class="dot-sm" style={`background:${STATUS_META[st].color}`}></i>
                <span>{STATUS_META[st].label}</span>
                <strong class="cnt">{statusCounts[st]}</strong>
              </label>
            {/each}
          </div>
        </section>

        <section class="face-list">
          <h3>面一覧 ({allFaces.length} 件)</h3>
          <div class="rows">
            {#each allFaces as item (item.face.face_id)}
              <button
                class="face-row"
                class:selected={selectedFaceId === item.face.face_id}
                onclick={() => handleSelectFaceRow(item.face)}
              >
                <span
                  class="dot"
                  style={`background:${STATUS_META[item.face.status].color}`}
                ></span>
                <div class="face-meta">
                  <div class="face-title">{item.partName} · {item.face.surface_type}</div>
                  <div class="face-sub">
                    {STATUS_META[item.face.status].label} · Δ面積
                    {item.face.area_delta_mm2.toFixed(1)} mm²
                    {#if item.face.max_deviation_mm > 0.0005}
                      · 偏差 {item.face.max_deviation_mm.toFixed(2)} mm
                    {/if}
                  </div>
                </div>
              </button>
            {/each}
          </div>
        </section>

        {#if selectedEntry}
          <section class="inspector">
            <h4>選択中の面: {selectedEntry.partName} ({selectedEntry.face.face_id})</h4>
            <p>
              状態: <strong>{STATUS_META[selectedEntry.face.status].label}</strong>
              ({selectedEntry.face.status} / {selectedEntry.face.surface_type})
            </p>
            <p>
              面積: {selectedEntry.face.area_mm2.toFixed(2)} mm² (Δ
              {selectedEntry.face.area_delta_mm2.toFixed(2)} mm²)
            </p>
            <p>
              最大偏差: {selectedEntry.face.max_deviation_mm.toFixed(3)} mm / 平均偏差:
              {selectedEntry.face.mean_deviation_mm.toFixed(3)} mm
            </p>
          </section>
        {/if}
      {/if}
    </aside>
  </main>

  <footer class="statusbar">
    <div class="legend">
      {#each ALL_STATUSES as st (st)}
        <span class="legend-item">
          <i class="swatch" style={`background:${STATUS_META[st].color}`}></i>
          {STATUS_META[st].label}
        </span>
      {/each}
    </div>
    <div class="mouse-help">
      <span>左ドラッグ: 回転</span>
      <span>右ドラッグ: 平行移動</span>
      <span>ホイール: ズーム</span>
      <span>クリック: 面選択</span>
    </div>
  </footer>
</div>

<style>
  :global(body) {
    margin: 0;
    font-family:
      Inter, system-ui, -apple-system, 'Segoe UI', 'Hiragino Sans', 'Yu Gothic UI', sans-serif;
    background: #0b1120;
    color: #e2e8f0;
  }
  .layout {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }
  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 14px;
    background: #111827;
    border-bottom: 1px solid #1f2937;
    gap: 10px;
    flex-wrap: wrap;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 15px;
  }
  .tag {
    font-size: 11px;
    padding: 2px 6px;
    border-radius: 4px;
    background: #1e293b;
    color: #38bdf8;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .btn-group {
    display: inline-flex;
    border: 1px solid #334155;
    border-radius: 6px;
    overflow: hidden;
  }
  button {
    background: #1e293b;
    color: #e2e8f0;
    border: 1px solid #334155;
    padding: 5px 10px;
    font-size: 12px;
    cursor: pointer;
    border-radius: 5px;
  }
  button:hover {
    background: #273549;
  }
  .btn-group button {
    border: none;
    border-radius: 0;
    border-right: 1px solid #334155;
  }
  .btn-group button:last-child {
    border-right: none;
  }
  button.active {
    background: #2563eb;
    color: #fff;
  }
  .section-ctrl {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
  select {
    background: #1e293b;
    color: #e2e8f0;
    border: 1px solid #334155;
    border-radius: 4px;
    padding: 4px;
  }
  .workspace {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .viewport-wrap {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  .viewport {
    width: 100%;
    height: 100%;
  }
  .viewcube-tip {
    position: absolute;
    top: 146px;
    right: 14px;
    width: 128px;
    text-align: center;
    padding: 3px 6px;
    border-radius: 5px;
    background: rgba(15, 23, 42, 0.88);
    border: 1px solid #38bdf8;
    color: #e0f2fe;
    font-size: 11px;
    font-weight: 600;
    pointer-events: none;
    z-index: 6;
  }

  .split-labels {
    position: absolute;
    top: 10px;
    left: 0;
    right: 0;
    display: flex;
    justify-content: space-around;
    pointer-events: none;
    font-size: 12px;
    font-weight: 600;
    color: #cbd5e1;
  }
  .statusbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 16px;
    padding: 5px 14px;
    background: #111827;
    border-top: 1px solid #1f2937;
    font-size: 11px;
    color: #cbd5e1;
    flex-shrink: 0;
  }
  .legend,
  .mouse-help {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
  }
  .legend-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .swatch {
    width: 10px;
    height: 10px;
    border-radius: 2px;
    display: inline-block;
  }
  .mouse-help {
    color: #94a3b8;
  }
  .drop-overlay {
    position: absolute;
    inset: 12px;
    border: 2px dashed #38bdf8;
    border-radius: 10px;
    background: rgba(15, 23, 42, 0.85);
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 15px;
    font-weight: 600;
    color: #38bdf8;
    pointer-events: none;
  }
  .error-banner {
    position: absolute;
    top: 12px;
    left: 12px;
    background: #991b1b;
    padding: 8px 12px;
    border-radius: 6px;
    font-size: 12px;
  }
  .sidebar {
    width: 350px;
    background: #111827;
    border-left: 1px solid #1f2937;
    display: flex;
    flex-direction: column;
    padding: 12px;
    gap: 12px;
    overflow: hidden;
  }
  h3,
  h4 {
    margin: 0 0 8px 0;
    font-size: 12px;
    color: #94a3b8;
    letter-spacing: 0.04em;
  }
  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
    margin-bottom: 10px;
  }
  .kpi {
    background: #1e293b;
    padding: 6px 8px;
    border-radius: 6px;
    display: flex;
    flex-direction: column;
  }
  .kpi span {
    font-size: 10px;
    color: #94a3b8;
  }
  .kpi strong {
    font-size: 14px;
  }
  .opacity-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    color: #cbd5e1;
    margin-bottom: 10px;
  }
  .opacity-row input {
    width: 120px;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    padding: 3px 7px;
    border: 1px solid;
    border-radius: 999px;
    cursor: pointer;
  }
  .dot-sm {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    display: inline-block;
  }
  .cnt {
    font-size: 11px;
    color: #f8fafc;
    margin-left: 2px;
  }
  .face-list {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .rows {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
  }
  .face-row {
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    width: 100%;
    padding: 7px 8px;
    background: #1e293b;
    border: 1px solid transparent;
    border-radius: 6px;
  }
  .face-row.selected {
    border-color: #38bdf8;
    background: #172554;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .face-title {
    font-size: 12px;
    font-weight: 600;
  }
  .face-sub {
    font-size: 11px;
    color: #94a3b8;
  }
  .inspector {
    background: #1e293b;
    padding: 8px 10px;
    border-radius: 6px;
    font-size: 12px;
  }
  .inspector p {
    margin: 3px 0;
  }
</style>
