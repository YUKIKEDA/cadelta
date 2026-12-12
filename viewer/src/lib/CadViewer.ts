import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { DRACOLoader } from 'three/examples/jsm/loaders/DRACOLoader.js';
import type {
  DiffManifest,
  DiffStatus,
  EdgesMetadata,
  FaceDiff,
  PartDiff,
  SectionAxis,
  ViewMode,
} from './types';

interface FaceRangeEntry {
  face: FaceDiff;
  start: number;
  end: number; // exclusive
}

interface PickableMeshRecord {
  mesh: THREE.Mesh;
  side: 'old' | 'new';
  nodeName: string;
  ranges: FaceRangeEntry[];
}

const STATUS_COLORS: Record<DiffStatus, THREE.Color> = {
  Unchanged: new THREE.Color(0x94a3b8),
  TrimModified: new THREE.Color(0x38bdf8),
  Modified: new THREE.Color(0xf59e0b),
  Added: new THREE.Color(0x22c55e),
  Removed: new THREE.Color(0xef4444),
};

export interface CadViewerCallbacks {
  onFaceSelected?: (face: FaceDiff | null) => void;
}

/**
 * Pure vanilla Three.js CAD diff viewer (completely decoupled from any UI framework).
 * - Preserves part-level GLB meshes + O(log F) binary search triangle-range -> face_id picking
 * - Overlay & synchronized Side-by-Side modes (single WebGL context via scissor viewport)
 * - XYZ Section Plane clipping
 * - Clean B-Rep edges (edges.bin) with dynamic interaction downgrade for high FPS
 */
function disposeGroup(g: THREE.Group): void {
  while (g.children.length > 0) {
    const obj = g.children[0] as THREE.Mesh | THREE.LineSegments;
    obj.geometry?.dispose();
    if (Array.isArray(obj.material)) {
      obj.material.forEach((m) => m.dispose());
    } else {
      obj.material?.dispose();
    }
    g.remove(obj);
  }
}

export class CadViewer {
  private container: HTMLElement;
  private renderer: THREE.WebGLRenderer;
  private sceneOld = new THREE.Scene();
  private sceneNew = new THREE.Scene();
  private camera: THREE.PerspectiveCamera;
  private controls: OrbitControls;
  private raycaster = new THREE.Raycaster();
  private pointer = new THREE.Vector2();
  private pointerDownPos = new THREE.Vector2();

  private oldGroup = new THREE.Group();
  private newGroup = new THREE.Group();
  private edgesOldGroup = new THREE.Group();
  private edgesNewGroup = new THREE.Group();
  private highlightGroup = new THREE.Group();

  private pickables: PickableMeshRecord[] = [];
  private faceIndexById = new Map<string, { record: PickableMeshRecord; entry: FaceRangeEntry }>();
  private manifest: DiffManifest | null = null;

  private viewMode: ViewMode = 'overlay';
  private showEdges = true;
  private isInteracting = false;
  private dynamicDowngrade = true;

  private clippingPlane = new THREE.Plane(new THREE.Vector3(-1, 0, 0), 1e6);
  private sectionAxis: SectionAxis = 'none';
  private sectionRatio = 1.0;

  private animTargetPos: THREE.Vector3 | null = null;
  private animTargetLook: THREE.Vector3 | null = null;
  private rafId = 0;
  private resizeObserver: ResizeObserver;
  private callbacks: CadViewerCallbacks;

  constructor(container: HTMLElement, callbacks: CadViewerCallbacks = {}) {
    this.container = container;
    this.callbacks = callbacks;

    this.renderer = new THREE.WebGLRenderer({
      antialias: true,
      powerPreference: 'high-performance',
    });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.localClippingEnabled = true;
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.05;
    container.appendChild(this.renderer.domElement);

    const w = Math.max(container.clientWidth, 1);
    const h = Math.max(container.clientHeight, 1);
    this.renderer.setSize(w, h);

    this.camera = new THREE.PerspectiveCamera(40, w / h, 0.1, 100000);
    this.camera.position.set(160, 140, 140);

    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.08;

    // Dynamic interaction downgrade: temporarily hide heavy B-Rep edges while orbiting/zooming
    this.controls.addEventListener('start', () => {
      this.isInteracting = true;
      this.animTargetPos = null;
      this.animTargetLook = null;
      if (this.dynamicDowngrade) {
        this.edgesOldGroup.visible = false;
        this.edgesNewGroup.visible = false;
      }
    });
    this.controls.addEventListener('end', () => {
      this.isInteracting = false;
      this.updateEdgeVisibility();
    });

    this.setupLighting(this.sceneOld);
    this.setupLighting(this.sceneNew);

    this.sceneOld.background = new THREE.Color(0x0f172a);
    this.sceneNew.background = new THREE.Color(0x0f172a);

    this.sceneOld.add(this.oldGroup);
    this.sceneOld.add(this.edgesOldGroup);
    this.sceneNew.add(this.newGroup);
    this.sceneNew.add(this.edgesNewGroup);
    this.sceneNew.add(this.highlightGroup);

    this.renderer.domElement.addEventListener('pointerdown', this.onPointerDown);
    this.renderer.domElement.addEventListener('pointerup', this.onPointerUp);

    this.resizeObserver = new ResizeObserver(() => this.handleResize());
    this.resizeObserver.observe(container);

    this.animate();
  }

  private setupLighting(scene: THREE.Scene): void {
    const hemi = new THREE.HemisphereLight(0xf8fafc, 0x334155, 0.9);
    scene.add(hemi);
    const dir1 = new THREE.DirectionalLight(0xffffff, 1.15);
    dir1.position.set(200, 300, 250);
    scene.add(dir1);
    const dir2 = new THREE.DirectionalLight(0x93c5fd, 0.55);
    dir2.position.set(-200, -150, -180);
    scene.add(dir2);
  }

  public async loadFromBaseUrl(baseUrl: string): Promise<DiffManifest> {
    const cleanBase = baseUrl.replace(/\/+$/, '');
    const manifestRes = await fetch(`${cleanBase}/diff_manifest.json`);
    if (!manifestRes.ok) {
      throw new Error(`Failed to fetch diff_manifest.json (${manifestRes.status})`);
    }
    const manifest: DiffManifest = await manifestRes.json();

    const glbUrl = `${cleanBase}/${manifest.glb_file}`;
    const edgesJsonUrl = manifest.edges_json_file
      ? `${cleanBase}/${manifest.edges_json_file}`
      : null;
    const edgesBinUrl = manifest.edges_bin_file ? `${cleanBase}/${manifest.edges_bin_file}` : null;

    await this.loadAssets(manifest, glbUrl, edgesJsonUrl, edgesBinUrl);
    return manifest;
  }

  public async loadAssets(
    manifest: DiffManifest,
    glbUrl: string,
    edgesJsonUrl: string | null,
    edgesBinUrl: string | null,
  ): Promise<void> {
    this.clearScene();
    this.manifest = manifest;

    const loader = new GLTFLoader();
    const draco = new DRACOLoader();
    draco.setDecoderPath('https://www.gstatic.com/draco/versioned/decoders/1.5.7/');
    loader.setDRACOLoader(draco);

    const gltf = await loader.loadAsync(glbUrl);
    draco.dispose();

    // Index faces by mesh node name from manifest
    const nodeFacesMap = new Map<
      string,
      { part: PartDiff; side: 'old' | 'new'; faces: FaceDiff[] }
    >();
    for (const part of manifest.parts) {
      if (part.old_mesh_node) {
        nodeFacesMap.set(part.old_mesh_node, {
          part,
          side: 'old',
          faces: part.faces.filter((f) => f.side === 'old'),
        });
      }
      if (part.new_mesh_node) {
        nodeFacesMap.set(part.new_mesh_node, {
          part,
          side: 'new',
          faces: part.faces.filter((f) => f.side === 'new'),
        });
      }
    }

    // Traverse GLTF scene and build colored, pickable meshes for old and new groups
    gltf.scene.updateMatrixWorld(true);
    gltf.scene.traverse((obj) => {
      if (!(obj instanceof THREE.Mesh)) return;

      // Resolve OCCT XCAF node name (may sit on mesh or immediate parent)
      const nodeName = this.resolveNodeName(obj, nodeFacesMap);
      const side: 'old' | 'new' = nodeName.startsWith('old_') ? 'old' : 'new';
      const entryInfo = nodeFacesMap.get(nodeName);
      const faces = entryInfo ? entryInfo.faces : [];

      const nonIndexed = obj.geometry.index ? obj.geometry.toNonIndexed() : obj.geometry.clone();
      nonIndexed.applyMatrix4(obj.matrixWorld);
      nonIndexed.computeVertexNormals();

      const posAttr = nonIndexed.getAttribute('position');
      const triCount = Math.floor(posAttr.count / 3);
      const colors = new Float32Array(posAttr.count * 3);

      // Default neutral color
      const defaultCol = side === 'old' ? new THREE.Color(0x64748b) : STATUS_COLORS.Unchanged;
      for (let i = 0; i < posAttr.count; ++i) {
        colors[i * 3] = defaultCol.r;
        colors[i * 3 + 1] = defaultCol.g;
        colors[i * 3 + 2] = defaultCol.b;
      }

      // Paint triangles by FaceDiff status and build sorted face_ranges for O(log F) picking
      const ranges: FaceRangeEntry[] = [];
      let hasChangedFace = false;
      for (const f of faces) {
        const start = f.triangle_start;
        const end = Math.min(triCount, start + f.triangle_count);
        if (end <= start) continue;
        ranges.push({ face: f, start, end });
        if (f.status !== 'Unchanged') hasChangedFace = true;

        const col = STATUS_COLORS[f.status] ?? defaultCol;
        for (let t = start; t < end; ++t) {
          for (let v = 0; v < 3; ++v) {
            const vi = t * 3 + v;
            colors[vi * 3] = col.r;
            colors[vi * 3 + 1] = col.g;
            colors[vi * 3 + 2] = col.b;
          }
        }
      }
      ranges.sort((a, b) => a.start - b.start);
      nonIndexed.setAttribute('color', new THREE.BufferAttribute(colors, 3));

      // In Overlay mode, unchanged/old parts are rendered translucent; changed parts opaque
      const isTranslucent = side === 'old' ? !hasChangedFace : !hasChangedFace;
      const mat = new THREE.MeshStandardMaterial({
        vertexColors: true,
        roughness: 0.42,
        metalness: 0.15,
        side: THREE.DoubleSide,
        transparent: isTranslucent,
        opacity: isTranslucent ? 0.28 : 0.96,
        depthWrite: !isTranslucent,
        clippingPlanes: [this.clippingPlane],
        clipShadows: true,
      });

      const mesh = new THREE.Mesh(nonIndexed, mat);
      mesh.name = nodeName;
      mesh.userData = { side, hasChangedFace };

      if (side === 'old') {
        this.oldGroup.add(mesh);
      } else {
        this.newGroup.add(mesh);
      }

      const rec: PickableMeshRecord = { mesh, side, nodeName, ranges };
      this.pickables.push(rec);
      for (const r of ranges) {
        this.faceIndexById.set(r.face.face_id, { record: rec, entry: r });
      }
    });

    // Load clean B-Rep edges (edges.bin + edges.json)
    if (edgesJsonUrl && edgesBinUrl) {
      await this.loadBRepEdges(edgesJsonUrl, edgesBinUrl);
    }

    this.applyViewMode();
    this.updateSectionPlane();
    this.fitCameraToScene();
  }

  private resolveNodeName(obj: THREE.Object3D, map: Map<string, unknown>): string {
    let cur: THREE.Object3D | null = obj;
    while (cur) {
      if (cur.name && map.has(cur.name)) return cur.name;
      if (cur.name && (cur.name.startsWith('old_') || cur.name.startsWith('new_'))) {
        return cur.name;
      }
      cur = cur.parent;
    }
    return obj.name || 'new_unknown';
  }

  private async loadBRepEdges(jsonUrl: string, binUrl: string): Promise<void> {
    const [metaRes, binRes] = await Promise.all([fetch(jsonUrl), fetch(binUrl)]);
    if (!metaRes.ok || !binRes.ok) return;

    const meta: EdgesMetadata = await metaRes.json();
    const buf = await binRes.arrayBuffer();

    const oldMat = new THREE.LineBasicMaterial({
      color: 0x475569,
      transparent: true,
      opacity: 0.45,
      clippingPlanes: [this.clippingPlane],
    });
    const newMat = new THREE.LineBasicMaterial({
      color: 0xe2e8f0,
      transparent: true,
      opacity: 0.65,
      clippingPlanes: [this.clippingPlane],
    });

    for (const p of meta.parts) {
      if (p.vertex_count < 2) continue;
      const arr = new Float32Array(buf, p.byte_offset, p.vertex_count * 3);
      const geom = new THREE.BufferGeometry();
      geom.setAttribute('position', new THREE.BufferAttribute(arr, 3));
      const lines = new THREE.LineSegments(geom, p.side === 'old' ? oldMat : newMat);
      lines.name = `edges_${p.node_name}`;
      if (p.side === 'old') {
        this.edgesOldGroup.add(lines);
      } else {
        this.edgesNewGroup.add(lines);
      }
    }
  }

  public setViewMode(mode: ViewMode): void {
    this.viewMode = mode;
    this.applyViewMode();
  }

  public setShowEdges(show: boolean): void {
    this.showEdges = show;
    this.updateEdgeVisibility();
  }

  public setDynamicDowngrade(enabled: boolean): void {
    this.dynamicDowngrade = enabled;
    this.updateEdgeVisibility();
  }

  public setSection(axis: SectionAxis, ratio: number): void {
    this.sectionAxis = axis;
    this.sectionRatio = ratio;
    this.updateSectionPlane();
  }

  private updateEdgeVisibility(): void {
    const vis = this.showEdges && (!this.dynamicDowngrade || !this.isInteracting);
    this.edgesOldGroup.visible = vis && this.viewMode === 'side-by-side';
    this.edgesNewGroup.visible = vis;
  }

  private applyViewMode(): void {
    // In overlay mode, merge oldGroup into sceneNew so both old (removed) and new render together
    if (this.viewMode === 'overlay') {
      this.sceneOld.remove(this.oldGroup);
      this.sceneNew.add(this.oldGroup);
      for (const rec of this.pickables) {
        const mat = rec.mesh.material as THREE.MeshStandardMaterial;
        const hasChanged = Boolean(rec.mesh.userData.hasChangedFace);
        if (rec.side === 'old') {
          rec.mesh.visible = hasChanged; // only show removed/changed old faces in overlay
          mat.transparent = !hasChanged;
          mat.opacity = hasChanged ? 0.92 : 0.15;
          mat.depthWrite = hasChanged;
        } else {
          rec.mesh.visible = true;
          mat.transparent = !hasChanged;
          mat.opacity = hasChanged ? 0.96 : 0.26;
          mat.depthWrite = hasChanged;
        }
      }
    } else {
      // Side-by-side: old in sceneOld (left viewport), new in sceneNew (right viewport)
      this.sceneNew.remove(this.oldGroup);
      this.sceneOld.add(this.oldGroup);
      for (const rec of this.pickables) {
        const mat = rec.mesh.material as THREE.MeshStandardMaterial;
        rec.mesh.visible = true;
        mat.transparent = false;
        mat.opacity = 1.0;
        mat.depthWrite = true;
      }
    }
    this.updateEdgeVisibility();
  }

  private updateSectionPlane(): void {
    if (!this.manifest || this.sectionAxis === 'none') {
      this.clippingPlane.set(new THREE.Vector3(-1, 0, 0), 1e9);
      return;
    }
    const bb = this.manifest.scene_bbox;
    const idx = this.sectionAxis === 'x' ? 0 : this.sectionAxis === 'y' ? 1 : 2;
    const minV = bb.min[idx] - 2;
    const maxV = bb.max[idx] + 2;
    const pos = minV + (maxV - minV) * this.sectionRatio;
    const normal = new THREE.Vector3(idx === 0 ? -1 : 0, idx === 1 ? -1 : 0, idx === 2 ? -1 : 0);
    this.clippingPlane.set(normal, pos);
  }

  public highlightAndFocusFace(faceId: string | null, focusCamera = true): void {
    while (this.highlightGroup.children.length > 0) {
      const child = this.highlightGroup.children[0] as THREE.Mesh;
      child.geometry.dispose();
      (child.material as THREE.Material).dispose();
      this.highlightGroup.remove(child);
    }

    if (!faceId) return;
    const found = this.faceIndexById.get(faceId);
    if (!found) return;

    const { record, entry } = found;
    const srcPos = record.mesh.geometry.getAttribute('position') as THREE.BufferAttribute;
    const triCount = entry.end - entry.start;
    if (triCount > 0) {
      const hlPos = new Float32Array(triCount * 9);
      for (let t = 0; t < triCount; ++t) {
        const base = (entry.start + t) * 3;
        for (let v = 0; v < 3; ++v) {
          hlPos[t * 9 + v * 3] = srcPos.getX(base + v);
          hlPos[t * 9 + v * 3 + 1] = srcPos.getY(base + v);
          hlPos[t * 9 + v * 3 + 2] = srcPos.getZ(base + v);
        }
      }
      const geom = new THREE.BufferGeometry();
      geom.setAttribute('position', new THREE.BufferAttribute(hlPos, 3));
      geom.computeVertexNormals();
      const mat = new THREE.MeshBasicMaterial({
        color: 0xffffff,
        transparent: true,
        opacity: 0.45,
        side: THREE.DoubleSide,
        depthTest: false,
      });
      this.highlightGroup.add(new THREE.Mesh(geom, mat));
    }

    if (focusCamera) {
      const f = entry.face;
      const c = new THREE.Vector3(...f.centroid);
      const n = new THREE.Vector3(...f.normal).normalize();
      if (n.lengthSq() < 0.1) n.set(0, 0, 1);
      const diag = new THREE.Vector3(...f.bbox.max).distanceTo(new THREE.Vector3(...f.bbox.min));
      const dist = Math.max(25, diag * 2.4);
      this.animTargetLook = c;
      this.animTargetPos = c.clone().addScaledVector(n, dist);
    }
  }

  public fitCameraToScene(): void {
    if (!this.manifest) return;
    const min = new THREE.Vector3(...this.manifest.scene_bbox.min);
    const max = new THREE.Vector3(...this.manifest.scene_bbox.max);
    const center = min.clone().add(max).multiplyScalar(0.5);
    const diag = Math.max(10, min.distanceTo(max));

    this.controls.target.copy(center);
    this.camera.position.copy(center).add(new THREE.Vector3(diag * 0.9, -diag * 1.1, diag * 0.85));
    this.camera.up.set(0, 0, 1); // CAD Z-up convention
    this.controls.update();
  }

  private onPointerDown = (ev: PointerEvent): void => {
    this.pointerDownPos.set(ev.clientX, ev.clientY);
  };

  private onPointerUp = (ev: PointerEvent): void => {
    // Ignore drag gestures
    if (Math.hypot(ev.clientX - this.pointerDownPos.x, ev.clientY - this.pointerDownPos.y) > 4) {
      return;
    }

    const rect = this.renderer.domElement.getBoundingClientRect();
    let localX = ev.clientX - rect.left;
    let vpWidth = rect.width;
    let pickSideFilter: 'old' | 'new' | null = null;

    if (this.viewMode === 'side-by-side') {
      const half = rect.width / 2;
      if (localX < half) {
        pickSideFilter = 'old';
        vpWidth = half;
      } else {
        pickSideFilter = 'new';
        localX -= half;
        vpWidth = half;
      }
    }

    this.pointer.x = (localX / vpWidth) * 2 - 1;
    this.pointer.y = -((ev.clientY - rect.top) / rect.height) * 2 + 1;

    this.raycaster.setFromCamera(this.pointer, this.camera);
    const meshes = this.pickables
      .filter((r) => r.mesh.visible && (!pickSideFilter || r.side === pickSideFilter))
      .map((r) => r.mesh);

    const hits = this.raycaster.intersectObjects(meshes, false);
    if (hits.length === 0 || hits[0].faceIndex == null) {
      this.highlightAndFocusFace(null, false);
      this.callbacks.onFaceSelected?.(null);
      return;
    }

    const hit = hits[0];
    const faceIdx = hit.faceIndex;
    if (faceIdx == null) return;
    const rec = this.pickables.find((r) => r.mesh === hit.object);
    if (!rec) return;

    // O(log F) binary search on triangle_start..end
    const face = this.binarySearchFace(rec.ranges, faceIdx);
    if (face) {
      this.highlightAndFocusFace(face.face_id, false);
      this.callbacks.onFaceSelected?.(face);
    }
  };

  private binarySearchFace(ranges: FaceRangeEntry[], triIndex: number): FaceDiff | null {
    let lo = 0;
    let hi = ranges.length - 1;
    while (lo <= hi) {
      const mid = (lo + hi) >>> 1;
      const r = ranges[mid];
      if (triIndex < r.start) hi = mid - 1;
      else if (triIndex >= r.end) lo = mid + 1;
      else return r.face;
    }
    return null;
  }

  private handleResize(): void {
    const w = Math.max(this.container.clientWidth, 1);
    const h = Math.max(this.container.clientHeight, 1);
    this.renderer.setSize(w, h);
    this.camera.aspect = this.viewMode === 'side-by-side' ? w / 2 / h : w / h;
    this.camera.updateProjectionMatrix();
  }

  private clearScene(): void {
    disposeGroup(this.oldGroup);
    disposeGroup(this.newGroup);
    disposeGroup(this.edgesOldGroup);
    disposeGroup(this.edgesNewGroup);
    disposeGroup(this.highlightGroup);
    this.pickables = [];
    this.faceIndexById.clear();
  }

  private animate = (): void => {
    this.rafId = requestAnimationFrame(this.animate);

    if (this.animTargetPos && this.animTargetLook) {
      this.camera.position.lerp(this.animTargetPos, 0.12);
      this.controls.target.lerp(this.animTargetLook, 0.12);
      if (
        this.camera.position.distanceTo(this.animTargetPos) < 0.25 &&
        this.controls.target.distanceTo(this.animTargetLook) < 0.25
      ) {
        this.animTargetPos = null;
        this.animTargetLook = null;
      }
    }

    this.controls.update();

    const w = this.renderer.domElement.clientWidth;
    const h = this.renderer.domElement.clientHeight;
    if (w <= 0 || h <= 0) return;

    if (this.viewMode === 'overlay') {
      this.renderer.setScissorTest(false);
      this.renderer.setViewport(0, 0, w, h);
      this.camera.aspect = w / h;
      this.camera.updateProjectionMatrix();
      this.renderer.render(this.sceneNew, this.camera);
    } else {
      const half = Math.floor(w / 2);
      this.camera.aspect = half / h;
      this.camera.updateProjectionMatrix();
      this.renderer.setScissorTest(true);

      // Left viewport: Old model
      this.renderer.setViewport(0, 0, half, h);
      this.renderer.setScissor(0, 0, half, h);
      this.renderer.render(this.sceneOld, this.camera);

      // Right viewport: New model (synchronized camera)
      this.renderer.setViewport(half, 0, w - half, h);
      this.renderer.setScissor(half, 0, w - half, h);
      this.renderer.render(this.sceneNew, this.camera);
    }
  };

  public dispose(): void {
    cancelAnimationFrame(this.rafId);
    this.resizeObserver.disconnect();
    this.renderer.domElement.removeEventListener('pointerdown', this.onPointerDown);
    this.renderer.domElement.removeEventListener('pointerup', this.onPointerUp);
    this.clearScene();
    this.controls.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }
}
