import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { binarySearchFace, type FaceRangeEntry } from './diffUtils';
import type {
  CameraPreset,
  DiffManifest,
  DiffStatus,
  EdgesMetadata,
  FaceDiff,
  PartDiff,
  SectionAxis,
  ViewMode,
} from './types';

interface PickableMeshRecord {
  mesh: THREE.Mesh;
  side: 'old' | 'new';
  nodeName: string;
  ranges: FaceRangeEntry[];
}

const STATUS_COLORS: Record<DiffStatus, THREE.Color> = {
  Unchanged: new THREE.Color(0xcbd5e1),
  TrimModified: new THREE.Color(0x38bdf8),
  Modified: new THREE.Color(0xf59e0b),
  Added: new THREE.Color(0x22c55e),
  Removed: new THREE.Color(0xef4444),
};

/** `CadViewer` から UI 層へ通知するコールバック定義。 */
export interface CadViewerCallbacks {
  onFaceSelected?: (face: FaceDiff | null) => void;
}

function disposeGroup(g: THREE.Group): void {
  while (g.children.length > 0) {
    const obj = g.children[0] as THREE.Mesh | THREE.LineSegments;
    obj.geometry?.dispose();
    if (Array.isArray(obj.material)) {
      obj.material.forEach((m: THREE.Material) => m.dispose());
    } else {
      obj.material?.dispose();
    }
    g.remove(obj);
  }
}

/**
 * Pure vanilla Three.js CAD diff viewer (decoupled from any UI framework).
 * - Z-up CAD OrbitControls with screen-space panning & cursor-centered zoom
 * - Part-level merged GLB meshes + O(log F) binary search face picking
 * - Overlay (with dedicated removed-only old faces to avoid Z-fighting) & Side-by-Side modes
 * - XYZ Section Plane clipping & B-Rep edge overlay
 */
/**
 * Three.js（Z-up CAD 座標系）ベースの 3D 差分ビューアコントローラ。
 *
 * 重ね合わせ表示・左右並列表示、O(log F) 面ピッキング、B-Rep エッジ描画、
 * 断面クリッピング、および GPU リソース破棄を一貫管理する。
 */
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
  private oldRemovedGroup = new THREE.Group();
  private newGroup = new THREE.Group();
  private edgesOldGroup = new THREE.Group();
  private edgesNewGroup = new THREE.Group();
  private highlightOldGroup = new THREE.Group();
  private highlightNewGroup = new THREE.Group();

  private pickables: PickableMeshRecord[] = [];
  private overlayRemovedPickables: PickableMeshRecord[] = [];
  private faceIndexById = new Map<string, { record: PickableMeshRecord; entry: FaceRangeEntry }>();
  private manifest: DiffManifest | null = null;

  private viewMode: ViewMode = 'overlay';
  private showEdges = true;
  private unchangedOpacity = 0.35;

  private clippingPlane = new THREE.Plane(new THREE.Vector3(-1, 0, 0), 1e9);
  private sectionAxis: SectionAxis = 'none';
  private sectionRatio = 0.5;

  private animTargetPos: THREE.Vector3 | null = null;
  private animTargetLook: THREE.Vector3 | null = null;
  private rafId = 0;
  private resizeObserver: ResizeObserver;
  private callbacks: CadViewerCallbacks;

  /**
   * 指定コンテナ DOM 要素に WebGL キャンバスと OrbitControls を初期化する。
   *
   * @param container 描画先の親 HTML 要素
   * @param callbacks 面選択・状態通知コールバック
   */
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

    this.camera = new THREE.PerspectiveCamera(38, w / h, 0.1, 100000);
    // Set CAD Z-up BEFORE constructing OrbitControls so its internal
    // up-axis quaternion matches Z-up instead of twisting around Y-up.
    this.camera.up.set(0, 0, 1);
    this.camera.position.set(160, -160, 140);

    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.12;
    this.controls.screenSpacePanning = true;
    this.controls.rotateSpeed = 0.85;
    this.controls.panSpeed = 0.9;
    this.controls.zoomSpeed = 1.1;
    this.controls.zoomToCursor = true;
    this.controls.minDistance = 2;
    this.controls.maxDistance = 50000;

    this.controls.addEventListener('start', () => {
      this.animTargetPos = null;
      this.animTargetLook = null;
    });

    this.setupLighting(this.sceneOld);
    this.setupLighting(this.sceneNew);

    this.sceneOld.background = new THREE.Color(0x0f172a);
    this.sceneNew.background = new THREE.Color(0x0f172a);

    this.sceneOld.add(this.oldGroup);
    this.sceneOld.add(this.edgesOldGroup);
    this.sceneOld.add(this.highlightOldGroup);
    this.sceneNew.add(this.newGroup);
    this.sceneNew.add(this.oldRemovedGroup);
    this.sceneNew.add(this.edgesNewGroup);
    this.sceneNew.add(this.highlightNewGroup);

    this.renderer.domElement.addEventListener('pointerdown', this.onPointerDown);
    this.renderer.domElement.addEventListener('pointerup', this.onPointerUp);

    this.resizeObserver = new ResizeObserver(() => this.handleResize());
    this.resizeObserver.observe(container);

    this.animate();
  }

  private setupLighting(scene: THREE.Scene): void {
    const hemi = new THREE.HemisphereLight(0xf8fafc, 0x334155, 1.0);
    scene.add(hemi);
    const dir1 = new THREE.DirectionalLight(0xffffff, 1.2);
    dir1.position.set(220, -240, 320);
    scene.add(dir1);
    const dir2 = new THREE.DirectionalLight(0xbfdbfe, 0.65);
    dir2.position.set(-220, 200, -180);
    scene.add(dir2);
  }

  /**
   * 配信済み URL プレフィックスからマニフェスト・GLB・エッジ一式を読み込む。
   *
   * @param baseUrl `diff_manifest.json` を含むディレクトリ URL
   * @returns 読み込んだ `DiffManifest`
   */
  public async loadFromBaseUrl(baseUrl: string): Promise<DiffManifest> {
    const cleanBase = baseUrl.replace(/\/+$/, '');
    const manifestRes = await fetch(`${cleanBase}/diff_manifest.json`);
    if (!manifestRes.ok) {
      throw new Error(`diff_manifest.json の読み込みに失敗しました (${manifestRes.status})`);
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

  /**
   * Load local diff output folder selected via file picker or drag-and-drop.
   */
  /**
   * フォルダ選択またはドラッグ＆ドロップされたローカルファイル群を読み込む。
   *
   * @param files ユーザーが選択したファイル一覧
   * @returns 読み込んだ `DiffManifest`
   */
  public async loadFromFiles(files: FileList | File[]): Promise<DiffManifest> {
    const fileList = Array.from(files);
    const findByName = (name: string): File | undefined =>
      fileList.find((f) => f.name.toLowerCase() === name.toLowerCase());

    const manifestFile = findByName('diff_manifest.json');
    if (!manifestFile) {
      throw new Error(
        'diff_manifest.json が見つかりません。cadelta diff の出力フォルダを選択してください。',
      );
    }

    const manifest: DiffManifest = JSON.parse(await manifestFile.text());
    const glbFile = findByName(manifest.glb_file);
    if (!glbFile) {
      throw new Error(`GLB ファイル (${manifest.glb_file}) が見つかりません。`);
    }

    const edgesJsonFile = manifest.edges_json_file
      ? findByName(manifest.edges_json_file)
      : undefined;
    const edgesBinFile = manifest.edges_bin_file ? findByName(manifest.edges_bin_file) : undefined;

    const glbUrl = URL.createObjectURL(glbFile);
    const edgesJsonUrl = edgesJsonFile ? URL.createObjectURL(edgesJsonFile) : null;
    const edgesBinUrl = edgesBinFile ? URL.createObjectURL(edgesBinFile) : null;

    try {
      await this.loadAssets(manifest, glbUrl, edgesJsonUrl, edgesBinUrl);
    } finally {
      URL.revokeObjectURL(glbUrl);
      if (edgesJsonUrl) URL.revokeObjectURL(edgesJsonUrl);
      if (edgesBinUrl) URL.revokeObjectURL(edgesBinUrl);
    }

    return manifest;
  }

  /**
   * パース済みのマニフェスト・GLB バイナリ・エッジデータから 3D シーンを構築する。
   *
   * @param manifest 差分マニフェスト
   * @param glbBuffer `diff_result.glb` の ArrayBuffer
   * @param edgesMeta `edges.json` メタデータ（省略可）
   * @param edgesBin `edges.bin` バイナリ（省略可）
   */
  public async loadAssets(
    manifest: DiffManifest,
    glbUrl: string,
    edgesJsonUrl: string | null,
    edgesBinUrl: string | null,
  ): Promise<void> {
    this.clearScene();
    this.manifest = manifest;

    const loader = new GLTFLoader();
    const gltf = await loader.loadAsync(glbUrl);

    const nodeFacesMap = new Map<
      string,
      { part: PartDiff; side: 'old' | 'new'; faces: FaceDiff[] }
    >();
    for (const part of manifest.parts) {
      if (part.old_node_name) {
        nodeFacesMap.set(part.old_node_name, {
          part,
          side: 'old',
          faces: part.faces.filter((f) => f.side === 'old'),
        });
      }
      if (part.new_node_name) {
        nodeFacesMap.set(part.new_node_name, {
          part,
          side: 'new',
          faces: part.faces.filter((f) => f.side === 'new'),
        });
      }
    }

    gltf.scene.updateMatrixWorld(true);
    gltf.scene.traverse((obj: THREE.Object3D) => {
      if (!(obj instanceof THREE.Mesh)) return;

      const nodeName = this.resolveNodeName(obj, nodeFacesMap);
      const side: 'old' | 'new' = nodeName.startsWith('old_') ? 'old' : 'new';
      const entryInfo = nodeFacesMap.get(nodeName);
      const faces = entryInfo ? entryInfo.faces : [];

      const nonIndexed = obj.geometry.index ? obj.geometry.toNonIndexed() : obj.geometry.clone();
      nonIndexed.applyMatrix4(obj.matrixWorld);
      nonIndexed.computeVertexNormals();

      const posAttr = nonIndexed.getAttribute('position') as THREE.BufferAttribute;
      const triCount = Math.floor(posAttr.count / 3);
      const colors = new Float32Array(posAttr.count * 3);

      const defaultCol = side === 'old' ? new THREE.Color(0x94a3b8) : STATUS_COLORS.Unchanged;
      for (let i = 0; i < posAttr.count; ++i) {
        colors[i * 3] = defaultCol.r;
        colors[i * 3 + 1] = defaultCol.g;
        colors[i * 3 + 2] = defaultCol.b;
      }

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

      const isTranslucent = !hasChangedFace;
      const mat = new THREE.MeshStandardMaterial({
        vertexColors: true,
        roughness: 0.45,
        metalness: 0.1,
        side: THREE.DoubleSide,
        transparent: isTranslucent,
        opacity: isTranslucent ? this.unchangedOpacity : 0.98,
        depthWrite: !isTranslucent,
        polygonOffset: true,
        polygonOffsetFactor: 1,
        polygonOffsetUnits: 1,
        clippingPlanes: [this.clippingPlane],
        clipShadows: true,
      });

      const mesh = new THREE.Mesh(nonIndexed, mat);
      mesh.name = nodeName;
      mesh.userData = { side, hasChangedFace };

      if (side === 'old') {
        this.oldGroup.add(mesh);
        // Extract only Removed faces into a dedicated overlay mesh so unchanged
        // old faces never Z-fight with new faces in Overlay mode.
        const removedRanges = ranges.filter((r) => r.face.status === 'Removed');
        if (removedRanges.length > 0) {
          this.addRemovedOverlayMesh(nodeName, posAttr, removedRanges);
        }
      } else {
        this.newGroup.add(mesh);
      }

      const rec: PickableMeshRecord = { mesh, side, nodeName, ranges };
      this.pickables.push(rec);
      for (const r of ranges) {
        this.faceIndexById.set(r.face.face_id, { record: rec, entry: r });
      }
    });

    if (edgesJsonUrl && edgesBinUrl) {
      await this.loadBRepEdges(edgesJsonUrl, edgesBinUrl);
    }

    this.applyViewMode();
    this.updateSectionPlane();
    this.fitCameraToScene('iso');
  }

  private addRemovedOverlayMesh(
    nodeName: string,
    srcPos: THREE.BufferAttribute,
    removedRanges: FaceRangeEntry[],
  ): void {
    let totalTris = 0;
    for (const r of removedRanges) {
      totalTris += r.end - r.start;
    }
    if (totalTris <= 0) return;

    const outPos = new Float32Array(totalTris * 9);
    const remappedRanges: FaceRangeEntry[] = [];
    let cursor = 0;
    let triCursor = 0;
    for (const r of removedRanges) {
      const startTri = triCursor;
      for (let t = r.start; t < r.end; ++t) {
        const base = t * 3;
        for (let v = 0; v < 3; ++v) {
          outPos[cursor++] = srcPos.getX(base + v);
          outPos[cursor++] = srcPos.getY(base + v);
          outPos[cursor++] = srcPos.getZ(base + v);
        }
        triCursor++;
      }
      remappedRanges.push({ face: r.face, start: startTri, end: triCursor });
    }

    const geom = new THREE.BufferGeometry();
    geom.setAttribute('position', new THREE.BufferAttribute(outPos, 3));
    geom.computeVertexNormals();
    const mat = new THREE.MeshStandardMaterial({
      color: STATUS_COLORS.Removed,
      roughness: 0.45,
      metalness: 0.1,
      side: THREE.DoubleSide,
      polygonOffset: true,
      polygonOffsetFactor: 1,
      polygonOffsetUnits: 1,
      clippingPlanes: [this.clippingPlane],
      clipShadows: true,
    });
    const mesh = new THREE.Mesh(geom, mat);
    mesh.name = `overlay_removed_${nodeName}`;
    this.oldRemovedGroup.add(mesh);
    this.overlayRemovedPickables.push({
      mesh,
      side: 'old',
      nodeName,
      ranges: remappedRanges,
    });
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
      color: 0x64748b,
      transparent: true,
      opacity: 0.5,
      clippingPlanes: [this.clippingPlane],
    });
    const newMat = new THREE.LineBasicMaterial({
      color: 0xe2e8f0,
      transparent: true,
      opacity: 0.55,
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

  /** 表示モード（重ね合わせ / 左右並列比較）を切り替える。 */
  public setViewMode(mode: ViewMode): void {
    this.viewMode = mode;
    this.applyViewMode();
  }

  /** B-Rep 稜線オーバーレイの表示・非表示を切り替える。 */
  public setShowEdges(show: boolean): void {
    this.showEdges = show;
    this.updateEdgeVisibility();
  }

  /** `Unchanged` 面の不透明度（0.05〜1.0）を更新する。 */
  public setUnchangedOpacity(opacity: number): void {
    this.unchangedOpacity = Math.max(0, Math.min(1, opacity));
    this.applyViewMode();
  }

  /** 断面クリッピング軸と位置比率（0.0〜1.0）を設定する。 */
  public setSection(axis: SectionAxis, ratio: number): void {
    this.sectionAxis = axis;
    this.sectionRatio = ratio;
    this.updateSectionPlane();
  }

  private updateEdgeVisibility(): void {
    this.edgesOldGroup.visible = this.showEdges && this.viewMode === 'side-by-side';
    this.edgesNewGroup.visible = this.showEdges;
  }

  private applyViewMode(): void {
    if (this.viewMode === 'overlay') {
      this.oldRemovedGroup.visible = true;
      this.sceneOld.remove(this.highlightOldGroup);
      this.sceneNew.add(this.highlightOldGroup);
      for (const rec of this.pickables) {
        const mat = rec.mesh.material as THREE.MeshStandardMaterial;
        const hasChanged = Boolean(rec.mesh.userData.hasChangedFace);
        if (rec.side === 'old') {
          rec.mesh.visible = false;
        } else if (hasChanged) {
          rec.mesh.visible = true;
          mat.transparent = false;
          mat.opacity = 0.98;
          mat.depthWrite = true;
        } else {
          rec.mesh.visible = this.unchangedOpacity > 0.01;
          mat.transparent = this.unchangedOpacity < 0.99;
          mat.opacity = this.unchangedOpacity;
          mat.depthWrite = this.unchangedOpacity >= 0.99;
        }
        mat.needsUpdate = true;
      }
    } else {
      this.oldRemovedGroup.visible = false;
      this.sceneNew.remove(this.highlightOldGroup);
      this.sceneOld.add(this.highlightOldGroup);
      for (const rec of this.pickables) {
        const mat = rec.mesh.material as THREE.MeshStandardMaterial;
        rec.mesh.visible = true;
        mat.transparent = false;
        mat.opacity = 1.0;
        mat.depthWrite = true;
        mat.needsUpdate = true;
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

  /**
   * 指定 `faceId` の面をハイライト表示し、必要に応じカメラをフォーカスする。
   *
   * @param faceId ハイライト対象の面 ID（`null` で解除）
   * @param focusCamera `true` のとき対象面へカメラを移動する
   */
  public highlightAndFocusFace(faceId: string | null, focusCamera = true): void {
    disposeGroup(this.highlightOldGroup);
    disposeGroup(this.highlightNewGroup);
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
        opacity: 0.42,
        side: THREE.DoubleSide,
        depthTest: false,
      });
      const targetGroup = record.side === 'old' ? this.highlightOldGroup : this.highlightNewGroup;
      targetGroup.add(new THREE.Mesh(geom, mat));
    }

    if (focusCamera) {
      const f = entry.face;
      const c = new THREE.Vector3(...f.centroid);
      const n = new THREE.Vector3(...f.normal);
      if (n.lengthSq() < 0.01) {
        n.set(0.6, -0.7, 0.5).normalize();
      } else {
        n.normalize();
      }
      const diag = new THREE.Vector3(...f.bbox.max).distanceTo(new THREE.Vector3(...f.bbox.min));
      const dist = Math.max(35, diag * 2.2);
      this.animTargetLook = c;
      this.animTargetPos = c.clone().addScaledVector(n, dist);
    }
  }

  /** シーン全体が収まるようにカメラを標準視点プリセットへ配置する。 */
  public fitCameraToScene(preset: CameraPreset = 'iso'): void {
    if (!this.manifest) return;
    const min = new THREE.Vector3(...this.manifest.scene_bbox.min);
    const max = new THREE.Vector3(...this.manifest.scene_bbox.max);
    const center = min.clone().add(max).multiplyScalar(0.5);
    const diag = Math.max(10, min.distanceTo(max));

    let offset: THREE.Vector3;
    switch (preset) {
      case 'front':
        offset = new THREE.Vector3(0, -diag * 1.5, 0);
        break;
      case 'top':
        offset = new THREE.Vector3(0, -diag * 0.01, diag * 1.6);
        break;
      case 'right':
        offset = new THREE.Vector3(diag * 1.5, 0, 0);
        break;
      case 'iso':
      default:
        offset = new THREE.Vector3(diag * 0.95, -diag * 1.1, diag * 0.85);
        break;
    }

    this.animTargetPos = null;
    this.animTargetLook = null;
    this.controls.target.copy(center);
    this.camera.position.copy(center).add(offset);
    this.controls.update();
  }

  private onPointerDown = (ev: PointerEvent): void => {
    this.pointerDownPos.set(ev.clientX, ev.clientY);
  };

  private onPointerUp = (ev: PointerEvent): void => {
    if (ev.button !== 0) return;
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
    const activePool =
      this.viewMode === 'overlay'
        ? [...this.pickables, ...this.overlayRemovedPickables]
        : this.pickables;
    const meshes = activePool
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
    const rec = activePool.find((r) => r.mesh === hit.object);
    if (!rec) return;

    const face = binarySearchFace(rec.ranges, faceIdx);
    if (face) {
      this.highlightAndFocusFace(face.face_id, false);
      this.callbacks.onFaceSelected?.(face);
    }
  };

  private handleResize(): void {
    const w = Math.max(this.container.clientWidth, 1);
    const h = Math.max(this.container.clientHeight, 1);
    this.renderer.setSize(w, h);
    this.camera.aspect = this.viewMode === 'side-by-side' ? w / 2 / h : w / h;
    this.camera.updateProjectionMatrix();
  }

  private clearScene(): void {
    disposeGroup(this.oldGroup);
    disposeGroup(this.oldRemovedGroup);
    disposeGroup(this.newGroup);
    disposeGroup(this.edgesOldGroup);
    disposeGroup(this.edgesNewGroup);
    disposeGroup(this.highlightOldGroup);
    disposeGroup(this.highlightNewGroup);
    this.pickables = [];
    this.overlayRemovedPickables = [];
    this.faceIndexById.clear();
  }

  private animate = (): void => {
    this.rafId = requestAnimationFrame(this.animate);

    if (this.animTargetPos && this.animTargetLook) {
      this.camera.position.lerp(this.animTargetPos, 0.14);
      this.controls.target.lerp(this.animTargetLook, 0.14);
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

      this.renderer.setViewport(0, 0, half, h);
      this.renderer.setScissor(0, 0, half, h);
      this.renderer.render(this.sceneOld, this.camera);

      this.renderer.setViewport(half, 0, w - half, h);
      this.renderer.setScissor(half, 0, w - half, h);
      this.renderer.render(this.sceneNew, this.camera);
    }
  };

  /** アニメーションループ・リスナー・WebGL リソースをすべて解放する。 */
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
