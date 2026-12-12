<script lang="ts">
  import { onMount } from 'svelte';
  import { CadViewer } from './lib/CadViewer';
  import type { DiffManifest, DiffStatus, FaceDiff, SectionAxis, ViewMode } from './lib/types';

  const ALL_STATUSES: DiffStatus[] = ['Added', 'Removed', 'Modified', 'TrimModified', 'Unchanged'];

  let viewportEl: HTMLDivElement;
  let viewer: CadViewer | null = null;

  let manifest = $state<DiffManifest | null>(null);
  let activeSample = $state<'asm' | 'plate'>('asm');
  let viewMode = $state<ViewMode>('overlay');
  let showEdges = $state(true);
  let sectionAxis = $state<SectionAxis>('none');
  let sectionRatio = $state(0.5);
  let selectedFaceId = $state<string | null>(null);
  let statusFilter = $state<Record<DiffStatus, boolean>>({
    Unchanged: false,
    TrimModified: true,
    Modified: true,
    Added: true,
    Removed: true,
  });
  let loadError = $state<string | null>(null);

  const allFaces = $derived.by(() => {
    if (!manifest) return [] as Array<{ partName: string; face: FaceDiff }>;
    const list: Array<{ partName: string; face: FaceDiff }> = [];
    for (const part of manifest.parts) {
      for (const face of part.faces) {
        if (statusFilter[face.status]) {
          list.push({ partName: part.name, face });
        }
      }
    }
    return list;
  });

  const selectedFace = $derived.by(() => {
    if (!manifest || !selectedFaceId) return null;
    for (const part of manifest.parts) {
      const f = part.faces.find((x) => x.face_id === selectedFaceId);
      if (f) return f;
    }
    return null;
  });

  async function loadSample(name: 'asm' | 'plate') {
    if (!viewer) return;
    activeSample = name;
    loadError = null;
    selectedFaceId = null;
    try {
      manifest = await viewer.loadFromBaseUrl(`/samples/${name}`);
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

  function toggleEdges() {
    showEdges = !showEdges;
    viewer?.setShowEdges(showEdges);
  }

  function updateSection(axis: SectionAxis, ratio: number) {
    sectionAxis = axis;
    sectionRatio = ratio;
    viewer?.setSection(axis, ratio);
  }

  onMount(() => {
    viewer = new CadViewer(viewportEl, {
      onFaceSelected: (face) => {
        selectedFaceId = face ? face.face_id : null;
      },
    });
    loadSample('asm');
    return () => {
      viewer?.dispose();
      viewer = null;
    };
  });

  const badgeColors: Record<DiffStatus, string> = {
    Unchanged: '#64748b',
    TrimModified: '#0284c7',
    Modified: '#d97706',
    Added: '#16a34a',
    Removed: '#dc2626',
  };
</script>

<div class="layout">
  <header class="topbar">
    <div class="brand">
      <strong>libcadelta</strong>
      <span class="tag">3D CAD Diff Viewer</span>
    </div>

    <div class="controls">
      <div class="btn-group">
        <button class:active={activeSample === 'asm'} onclick={() => loadSample('asm')}>Assembly Sample</button>
        <button class:active={activeSample === 'plate'} onclick={() => loadSample('plate')}>Plate Sample</button>
      </div>

      <div class="btn-group">
        <button class:active={viewMode === 'overlay'} onclick={() => setMode('overlay')}>Overlay</button>
        <button class:active={viewMode === 'side-by-side'} onclick={() => setMode('side-by-side')}>Side-by-Side</button>
      </div>

      <button class:active={showEdges} onclick={toggleEdges}>B-Rep Edges</button>
      <button onclick={() => viewer?.fitCameraToScene()}>Reset View</button>

      <div class="section-ctrl">
        <span>Section:</span>
        <select
          value={sectionAxis}
          onchange={(e) => updateSection((e.target as HTMLSelectElement).value as SectionAxis, sectionRatio)}
        >
          <option value="none">Off</option>
          <option value="x">X</option>
          <option value="y">Y</option>
          <option value="z">Z</option>
        </select>
        {#if sectionAxis !== 'none'}
          <input
            type="range"
            min="0"
            max="1"
            step="0.01"
            value={sectionRatio}
            oninput={(e) => updateSection(sectionAxis, parseFloat((e.target as HTMLInputElement).value))}
          />
        {/if}
      </div>
    </div>
  </header>

  <main class="workspace">
    <div class="viewport-wrap">
      <div class="viewport" bind:this={viewportEl}></div>
      {#if viewMode === 'side-by-side'}
        <div class="split-labels">
          <span>OLD MODEL</span>
          <span>NEW MODEL</span>
        </div>
      {/if}
      {#if loadError}
        <div class="error-banner">{loadError}</div>
      {/if}
    </div>

    <aside class="sidebar">
      {#if manifest}
        <section class="summary">
          <h3>Summary ({manifest.summary.elapsed_ms.toFixed(1)} ms)</h3>
          <div class="kpi-grid">
            <div class="kpi"><span>Parts</span><strong>{manifest.summary.total_parts}</strong></div>
            <div class="kpi"><span>Cache Hits</span><strong>{manifest.summary.instance_cache_hits}</strong></div>
            <div class="kpi"><span>Max Dev</span><strong>{manifest.summary.max_deviation_mm.toFixed(3)} mm</strong></div>
          </div>
          <div class="filters">
            {#each ALL_STATUSES as st (st)}
              <label class="chip" style={`border-color:${badgeColors[st]}`}>
                <input
                  type="checkbox"
                  checked={statusFilter[st]}
                  onchange={() => (statusFilter[st] = !statusFilter[st])}
                />
                <span>{st}</span>
              </label>
            {/each}
          </div>
        </section>

        <section class="face-list">
          <h3>Faces ({allFaces.length})</h3>
          <div class="rows">
            {#each allFaces as item (item.face.face_id)}
              <button
                class="face-row"
                class:selected={selectedFaceId === item.face.face_id}
                onclick={() => handleSelectFaceRow(item.face)}
              >
                <span class="dot" style={`background:${badgeColors[item.face.status]}`}></span>
                <div class="face-meta">
                  <div class="face-title">{item.partName} · {item.face.surface_type}</div>
                  <div class="face-sub">
                    {item.face.status} · ΔArea {item.face.area_delta_mm2.toFixed(1)} mm²
                    {#if item.face.max_deviation_mm > 0}
                      · Dev {item.face.max_deviation_mm.toFixed(2)} mm
                    {/if}
                  </div>
                </div>
              </button>
            {/each}
          </div>
        </section>

        {#if selectedFace}
          <section class="inspector">
            <h4>Selected Face: {selectedFace.face_id}</h4>
            <p>Status: <strong>{selectedFace.status}</strong> ({selectedFace.surface_type})</p>
            <p>Area: {selectedFace.area_mm2.toFixed(2)} mm² (Δ {selectedFace.area_delta_mm2.toFixed(2)} mm²)</p>
            <p>Triangles: [{selectedFace.triangle_start}..{selectedFace.triangle_start + selectedFace.triangle_count})</p>
          </section>
        {/if}
      {/if}
    </aside>
  </main>
</div>

<style>
  :global(body) {
    margin: 0;
    font-family: Inter, system-ui, -apple-system, sans-serif;
    background: #0b1120;
    color: #e2e8f0;
  }
  .layout { display: flex; flex-direction: column; height: 100vh; }
  .topbar {
    display: flex; align-items: center; justify-content: space-between;
    padding: 8px 14px; background: #111827; border-bottom: 1px solid #1f2937; gap: 12px;
  }
  .brand { display: flex; align-items: center; gap: 8px; font-size: 15px; }
  .tag { font-size: 11px; padding: 2px 6px; border-radius: 4px; background: #1e293b; color: #38bdf8; }
  .controls { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .btn-group { display: inline-flex; border: 1px solid #334155; border-radius: 6px; overflow: hidden; }
  button {
    background: #1e293b; color: #e2e8f0; border: 1px solid #334155;
    padding: 5px 10px; font-size: 12px; cursor: pointer; border-radius: 5px;
  }
  .btn-group button { border: none; border-radius: 0; }
  button.active { background: #2563eb; color: #fff; }
  .section-ctrl { display: flex; align-items: center; gap: 6px; font-size: 12px; }
  select { background: #1e293b; color: #e2e8f0; border: 1px solid #334155; border-radius: 4px; padding: 4px; }
  .workspace { display: flex; flex: 1; min-height: 0; }
  .viewport-wrap { position: relative; flex: 1; min-width: 0; }
  .viewport { width: 100%; height: 100%; }
  .split-labels {
    position: absolute; top: 10px; left: 0; right: 0; display: flex; justify-content: space-around;
    pointer-events: none; font-size: 12px; font-weight: 600; color: #cbd5e1;
  }
  .error-banner {
    position: absolute; bottom: 12px; left: 12px; background: #991b1b; padding: 8px 12px; border-radius: 6px;
  }
  .sidebar {
    width: 340px; background: #111827; border-left: 1px solid #1f2937;
    display: flex; flex-direction: column; padding: 12px; gap: 12px; overflow: hidden;
  }
  h3, h4 { margin: 0 0 8px 0; font-size: 13px; color: #94a3b8; text-transform: uppercase; letter-spacing: 0.04em; }
  .kpi-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; margin-bottom: 10px; }
  .kpi { background: #1e293b; padding: 6px 8px; border-radius: 6px; display: flex; flex-direction: column; }
  .kpi span { font-size: 10px; color: #94a3b8; }
  .kpi strong { font-size: 14px; }
  .filters { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip {
    display: inline-flex; align-items: center; gap: 4px; font-size: 11px;
    padding: 3px 6px; border: 1px solid; border-radius: 999px; cursor: pointer;
  }
  .face-list { display: flex; flex-direction: column; flex: 1; min-height: 0; }
  .rows { overflow-y: auto; display: flex; flex-direction: column; gap: 4px; flex: 1; }
  .face-row {
    display: flex; align-items: center; gap: 8px; text-align: left; width: 100%;
    padding: 7px 8px; background: #1e293b; border: 1px solid transparent; border-radius: 6px;
  }
  .face-row.selected { border-color: #38bdf8; background: #172554; }
  .dot { width: 10px; height: 10px; border-radius: 50%; flex-shrink: 0; }
  .face-title { font-size: 12px; font-weight: 600; }
  .face-sub { font-size: 11px; color: #94a3b8; }
  .inspector { background: #1e293b; padding: 8px 10px; border-radius: 6px; font-size: 12px; }
  .inspector p { margin: 3px 0; }
</style>
