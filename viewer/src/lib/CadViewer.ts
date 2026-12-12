import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { binarySearchFace, type FaceRangeEntry } from './diffUtils';
import {
  buildViewCubeRegions,
  computeCameraPositionForDirection,
  easeOutCubic,
  interpolateCameraOrbit,
  VIEW_CUBE_MARGIN_PX,
  VIEW_CUBE_SIZE_PX,
  type ViewCubeRegion,
} from './viewCube';
import type {
  CameraPreset,
  DiffManifest,
  DiffStatus,
  EdgesMetadata,
  FaceDiff,
  PartDiff,
  ProjectionMode,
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
  /** 3D ビューで面がクリック・選択（または解除）されたときの通知。 */
  onFaceSelected?: (face: FaceDiff | null) => void;
  /** ViewCube の面・エッジ・頂点へホバーしたときの方向ラベル通知。 */
  onViewCubeHover?: (label: string | null) => void;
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
 * Three.js（Z-up CAD 座標系）ベースの 3D 差分ビューアコントローラ。
 *
 * 慣性なし（`enableDamping = false`）の Z-up CAD 操作、重ね合わせ／左右並列表示、
 * O(log F) 面ピッキング、B-Rep エッジ描画、断面クリッピング、GPU リソース破棄を一貫管理する。
 */
export class CadViewer {
  private container: HTMLElement;
  private renderer: THREE.WebGLRenderer;
  private sceneOld = new THREE.Scene();
  private sceneNew = new THREE.Scene();
  private orthoCamera: THREE.OrthographicCamera;
  private perspCamera: THREE.PerspectiveCamera;
  private camera: THREE.OrthographicCamera | THREE.PerspectiveCamera;
  private projectionMode: ProjectionMode = 'orthographic';
  private orthoHalfHeight = 120;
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

  private cameraAnim: {
    startMs: number;
    durationMs: number;
    startPos: [number, number, number];
    endPos: [number, number, number];
    startTarget: [number, number, number];
    endTarget: [number, number, number];
    startHalfH: number;
    endHalfH: number;
    startZoom: number;
    endZoom: number;
  } | null = null;
  private rafId = 0;
  private resizeObserver: ResizeObserver;
  private callbacks: CadViewerCallbacks;
  private viewCubeScene = new THREE.Scene();
  private viewCubeCamera = new THREE.OrthographicCamera(-1.15, 1.15, 1.15, -1.15, 0.1, 20);
  private viewCubeGroup = new THREE.Group();
  private viewCubeMeshes: THREE.Mesh[] = [];
  private viewCubeRegionByMesh = new Map<THREE.Object3D, ViewCubeRegion>();
  private hoveredViewCubeMesh: THREE.Mesh | null = null;
  private hoveredViewCubeLabel: string | null = null;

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

    const aspect = w / h;
    this.orthoCamera = new THREE.OrthographicCamera(
      -this.orthoHalfHeight * aspect,
      this.orthoHalfHeight * aspect,
      this.orthoHalfHeight,
      -this.orthoHalfHeight,
      -50000,
      100000,
    );
    this.perspCamera = new THREE.PerspectiveCamera(38, aspect, 0.1, 100000);
    // Set CAD Z-up BEFORE constructing OrbitControls so its internal
    // up-axis quaternion matches Z-up instead of twisting around Y-up.
    this.orthoCamera.up.set(0, 0, 1);
    this.perspCamera.up.set(0, 0, 1);
    this.orthoCamera.position.set(160, -160, 140);
    this.perspCamera.position.set(160, -160, 140);
    this.camera = this.orthoCamera;

    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = false;
    this.controls.screenSpacePanning = true;
    this.controls.rotateSpeed = 0.85;
    this.controls.panSpeed = 0.9;
    this.controls.zoomSpeed = 1.1;
    this.controls.zoomToCursor = true;
    this.controls.minDistance = 2;
    this.controls.maxDistance = 50000;

    this.controls.addEventListener('start', () => {
      this.cameraAnim = null;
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

    this.initViewCube();

    this.renderer.domElement.addEventListener('pointerdown', this.onPointerDown);
    this.renderer.domElement.addEventListener('pointermove', this.onPointerMove);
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
    this.fitCameraToScene('iso', false);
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
      color: 0xe2e8f0,
      transparent: true,
      opacity: 0.55,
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

  /**
   * 投影方式（平行投影 / 透視投影）を切り替える。
   * 切替前後で見かけのモデルサイズが揃うようにズーム・距離を自動同期する。
   */
  public setProjectionMode(mode: ProjectionMode): void {
    if (this.projectionMode === mode) return;
    const prevPos = this.camera.position.clone();
    const target = this.controls.target.clone();
    const dir = prevPos.clone().sub(target);
    const dist = Math.max(10, dir.length());
    const unitDir =
      dist > 1e-6 ? dir.clone().divideScalar(dist) : new THREE.Vector3(1, -1, 1).normalize();
    const halfFovRad = THREE.MathUtils.degToRad(this.perspCamera.fov * 0.5);

    this.projectionMode = mode;
    if (mode === 'perspective') {
      const visibleHalfH = this.orthoHalfHeight / Math.max(this.orthoCamera.zoom, 1e-4);
      const nextDist = Math.max(10, visibleHalfH / Math.tan(halfFovRad));
      this.perspCamera.position.copy(target).addScaledVector(unitDir, nextDist);
      this.perspCamera.up.set(0, 0, 1);
      this.camera = this.perspCamera;
    } else {
      this.orthoHalfHeight = Math.max(1, dist * Math.tan(halfFovRad));
      this.orthoCamera.zoom = 1;
      this.orthoCamera.position.copy(prevPos);
      this.orthoCamera.up.set(0, 0, 1);
      this.camera = this.orthoCamera;
    }

    this.controls.object = this.camera;
    this.handleResize();
    this.controls.update();
  }

  private updateCameraAspect(aspect: number): void {
    if (this.camera instanceof THREE.OrthographicCamera) {
      this.camera.left = -this.orthoHalfHeight * aspect;
      this.camera.right = this.orthoHalfHeight * aspect;
      this.camera.top = this.orthoHalfHeight;
      this.camera.bottom = -this.orthoHalfHeight;
      this.camera.updateProjectionMatrix();
    } else {
      this.camera.aspect = aspect;
      this.camera.updateProjectionMatrix();
    }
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
      const endPos = c.clone().addScaledVector(n, dist);
      this.startCameraTransition(
        [endPos.x, endPos.y, endPos.z],
        [c.x, c.y, c.z],
        this.orthoHalfHeight,
        this.orthoCamera.zoom,
      );
    }
  }

  /**
   * シーン全体が収まるようにカメラを標準視点プリセットへ配置する。
   *
   * @param preset 視点プリセット（既定: `'iso'`）
   * @param smooth `true` のときは球面補間で滑らかに遷移する（既定: `true`）
   */
  public fitCameraToScene(preset: CameraPreset = 'iso', smooth = true): void {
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

    const endPos = center.clone().add(offset);
    const nextHalfH = diag * 0.65;
    if (!smooth) {
      this.cameraAnim = null;
      this.orthoHalfHeight = nextHalfH;
      this.orthoCamera.zoom = 1;
      this.controls.target.copy(center);
      this.camera.position.copy(endPos);
      this.handleResize();
      this.controls.update();
      return;
    }

    this.startCameraTransition(
      [endPos.x, endPos.y, endPos.z],
      [center.x, center.y, center.z],
      nextHalfH,
      1,
    );
  }

  /**
   * 指定した視線方向ベクトルへカメラを球面補間で滑らかに遷移する（ViewCube 26 方向操作用）。
   *
   * @param direction 注視点からカメラへ向かう方向ベクトル `[dx, dy, dz]`
   */
  public setViewDirection(direction: readonly [number, number, number]): void {
    const target: [number, number, number] = [
      this.controls.target.x,
      this.controls.target.y,
      this.controls.target.z,
    ];
    const dist = Math.max(10, this.camera.position.distanceTo(this.controls.target));
    const endPos = computeCameraPositionForDirection(target, direction, dist);
    this.startCameraTransition(endPos, target, this.orthoHalfHeight, this.orthoCamera.zoom);
  }

  private startCameraTransition(
    endPos: [number, number, number],
    endTarget: [number, number, number],
    endHalfH: number,
    endZoom: number,
    durationMs = 260,
  ): void {
    this.cameraAnim = {
      startMs: performance.now(),
      durationMs,
      startPos: [this.camera.position.x, this.camera.position.y, this.camera.position.z],
      endPos,
      startTarget: [this.controls.target.x, this.controls.target.y, this.controls.target.z],
      endTarget,
      startHalfH: this.orthoHalfHeight,
      endHalfH,
      startZoom: this.orthoCamera.zoom,
      endZoom,
    };
  }

  private initViewCube(): void {
    this.viewCubeCamera.up.set(0, 0, 1);
    this.viewCubeScene.add(new THREE.AmbientLight(0xffffff, 0.9));
    const keyLight = new THREE.DirectionalLight(0xffffff, 0.6);
    keyLight.position.set(2, -3, 4);
    this.viewCubeScene.add(keyLight);

    const regions = buildViewCubeRegions();
    for (const region of regions) {
      const geo = new THREE.BoxGeometry(region.size[0], region.size[1], region.size[2]);
      const baseColor =
        region.kind === 'face' ? 0x334155 : region.kind === 'edge' ? 0x273449 : 0x1e293b;
      const mat = new THREE.MeshStandardMaterial({
        color: baseColor,
        roughness: 0.65,
        metalness: 0.1,
      });
      const mesh = new THREE.Mesh(geo, mat);
      mesh.position.set(region.center[0], region.center[1], region.center[2]);
      mesh.userData.baseColor = baseColor;
      this.viewCubeGroup.add(mesh);
      this.viewCubeMeshes.push(mesh);
      this.viewCubeRegionByMesh.set(mesh, region);

      if (region.kind === 'face') {
        const decal = this.createViewCubeFaceLabel(region);
        this.viewCubeGroup.add(decal);
      }
    }

    const outlineGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.004, 1.004, 1.004));
    const outlineMat = new THREE.LineBasicMaterial({ color: 0x94a3b8 });
    this.viewCubeGroup.add(new THREE.LineSegments(outlineGeo, outlineMat));

    // XYZ 軸トライアド（赤=X, 緑=Y, 青=Z）
    const axisOrigin = new THREE.Vector3(-0.62, -0.62, -0.62);
    const axisSpecs: Array<[THREE.Vector3, number]> = [
      [new THREE.Vector3(0.45, 0, 0), 0xef4444],
      [new THREE.Vector3(0, 0.45, 0), 0x22c55e],
      [new THREE.Vector3(0, 0, 0.45), 0x38bdf8],
    ];
    for (const [vec, color] of axisSpecs) {
      const g = new THREE.BufferGeometry().setFromPoints([axisOrigin, axisOrigin.clone().add(vec)]);
      this.viewCubeGroup.add(new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color })));
    }

    this.viewCubeScene.add(this.viewCubeGroup);
  }

  private createViewCubeFaceLabel(region: ViewCubeRegion): THREE.Mesh {
    const canvas = document.createElement('canvas');
    canvas.width = 128;
    canvas.height = 128;
    const ctx = canvas.getContext('2d');
    if (ctx) {
      ctx.clearRect(0, 0, 128, 128);
      ctx.fillStyle = '#e2e8f0';
      ctx.font = 'bold 54px "Yu Gothic UI", "Hiragino Sans", sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(region.label, 64, 66);
    }
    const tex = new THREE.CanvasTexture(canvas);
    tex.colorSpace = THREE.SRGBColorSpace;
    const mat = new THREE.MeshBasicMaterial({
      map: tex,
      transparent: true,
      depthWrite: false,
      polygonOffset: true,
      polygonOffsetFactor: -1,
    });
    const plane = new THREE.Mesh(new THREE.PlaneGeometry(0.62, 0.62), mat);
    const [sx, sy, sz] = region.signs;
    const normal = new THREE.Vector3(sx, sy, sz);
    const up =
      sz === 1
        ? new THREE.Vector3(0, 1, 0)
        : sz === -1
          ? new THREE.Vector3(0, -1, 0)
          : new THREE.Vector3(0, 0, 1);
    const right = new THREE.Vector3().crossVectors(up, normal).normalize();
    const basis = new THREE.Matrix4().makeBasis(right, up, normal);
    plane.quaternion.setFromRotationMatrix(basis);
    plane.position.copy(normal).multiplyScalar(0.503);
    return plane;
  }

  private pickViewCube(clientX: number, clientY: number): THREE.Mesh | null {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const localX = clientX - rect.left;
    const localY = clientY - rect.top;
    const vx = rect.width - VIEW_CUBE_SIZE_PX - VIEW_CUBE_MARGIN_PX;
    const vyTop = VIEW_CUBE_MARGIN_PX;
    if (
      localX < vx ||
      localX > vx + VIEW_CUBE_SIZE_PX ||
      localY < vyTop ||
      localY > vyTop + VIEW_CUBE_SIZE_PX
    ) {
      return null;
    }
    const ndc = new THREE.Vector2(
      ((localX - vx) / VIEW_CUBE_SIZE_PX) * 2 - 1,
      -((localY - vyTop) / VIEW_CUBE_SIZE_PX) * 2 + 1,
    );
    this.raycaster.setFromCamera(ndc, this.viewCubeCamera);
    const hits = this.raycaster.intersectObjects(this.viewCubeMeshes, false);
    return hits.length > 0 ? (hits[0].object as THREE.Mesh) : null;
  }

  private setViewCubeHover(mesh: THREE.Mesh | null): void {
    if (this.hoveredViewCubeMesh === mesh) return;
    if (this.hoveredViewCubeMesh) {
      const prevMat = this.hoveredViewCubeMesh.material as THREE.MeshStandardMaterial;
      prevMat.color.setHex(this.hoveredViewCubeMesh.userData.baseColor as number);
    }
    this.hoveredViewCubeMesh = mesh;
    let label: string | null = null;
    if (mesh) {
      const mat = mesh.material as THREE.MeshStandardMaterial;
      mat.color.setHex(0x38bdf8);
      label = this.viewCubeRegionByMesh.get(mesh)?.label ?? null;
    }
    this.renderer.domElement.style.cursor = mesh ? 'pointer' : '';
    if (label !== this.hoveredViewCubeLabel) {
      this.hoveredViewCubeLabel = label;
      this.callbacks.onViewCubeHover?.(label);
    }
  }

  private onPointerMove = (ev: PointerEvent): void => {
    if (ev.buttons !== 0) {
      this.setViewCubeHover(null);
      return;
    }
    const hitMesh = this.pickViewCube(ev.clientX, ev.clientY);
    this.setViewCubeHover(hitMesh);
  };

  private onPointerDown = (ev: PointerEvent): void => {
    this.pointerDownPos.set(ev.clientX, ev.clientY);
  };

  private onPointerUp = (ev: PointerEvent): void => {
    if (ev.button !== 0) return;
    if (Math.hypot(ev.clientX - this.pointerDownPos.x, ev.clientY - this.pointerDownPos.y) > 4) {
      return;
    }

    const cubeHit = this.pickViewCube(ev.clientX, ev.clientY);
    if (cubeHit) {
      const region = this.viewCubeRegionByMesh.get(cubeHit);
      if (region) {
        this.setViewDirection(region.direction);
      }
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
    this.updateCameraAspect(this.viewMode === 'side-by-side' ? w / 2 / h : w / h);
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

    if (this.cameraAnim) {
      const a = this.cameraAnim;
      const t = Math.min(1, (performance.now() - a.startMs) / a.durationMs);
      const k = easeOutCubic(t);
      const { position, target } = interpolateCameraOrbit(
        a.startPos,
        a.endPos,
        a.startTarget,
        a.endTarget,
        t,
      );
      this.camera.position.set(position[0], position[1], position[2]);
      this.controls.target.set(target[0], target[1], target[2]);
      this.orthoHalfHeight = a.startHalfH + (a.endHalfH - a.startHalfH) * k;
      this.orthoCamera.zoom = a.startZoom + (a.endZoom - a.startZoom) * k;
      if (t >= 1) {
        this.cameraAnim = null;
      }
    }

    this.controls.update();

    const w = this.renderer.domElement.clientWidth;
    const h = this.renderer.domElement.clientHeight;
    if (w <= 0 || h <= 0) return;

    if (this.viewMode === 'overlay') {
      this.renderer.setScissorTest(false);
      this.renderer.setViewport(0, 0, w, h);
      this.updateCameraAspect(w / h);
      this.renderer.render(this.sceneNew, this.camera);
    } else {
      const half = Math.floor(w / 2);
      this.updateCameraAspect(half / h);
      this.renderer.setScissorTest(true);

      this.renderer.setViewport(0, 0, half, h);
      this.renderer.setScissor(0, 0, half, h);
      this.renderer.render(this.sceneOld, this.camera);

      this.renderer.setViewport(half, 0, w - half, h);
      this.renderer.setScissor(half, 0, w - half, h);
      this.renderer.render(this.sceneNew, this.camera);
    }

    // 右上 ViewCube オーバーレイ描画（メインカメラとリアルタイム同期）
    const dir = this.camera.position.clone().sub(this.controls.target);
    if (dir.lengthSq() > 1e-8) {
      dir.normalize().multiplyScalar(3.15);
      this.viewCubeCamera.position.copy(dir);
      this.viewCubeCamera.lookAt(0, 0, 0);
    }
    const vx = Math.max(0, w - VIEW_CUBE_SIZE_PX - VIEW_CUBE_MARGIN_PX);
    const vy = Math.max(0, h - VIEW_CUBE_SIZE_PX - VIEW_CUBE_MARGIN_PX);
    const prevAutoClear = this.renderer.autoClear;
    this.renderer.autoClear = false;
    this.renderer.setScissorTest(true);
    this.renderer.setViewport(vx, vy, VIEW_CUBE_SIZE_PX, VIEW_CUBE_SIZE_PX);
    this.renderer.setScissor(vx, vy, VIEW_CUBE_SIZE_PX, VIEW_CUBE_SIZE_PX);
    this.renderer.clearDepth();
    this.renderer.render(this.viewCubeScene, this.viewCubeCamera);
    this.renderer.setScissorTest(false);
    this.renderer.autoClear = prevAutoClear;
  };

  /** アニメーションループ・リスナー・WebGL リソースをすべて解放する。 */
  public dispose(): void {
    cancelAnimationFrame(this.rafId);
    this.resizeObserver.disconnect();
    this.renderer.domElement.removeEventListener('pointerdown', this.onPointerDown);
    this.renderer.domElement.removeEventListener('pointermove', this.onPointerMove);
    this.renderer.domElement.removeEventListener('pointerup', this.onPointerUp);
    this.clearScene();
    disposeGroup(this.viewCubeGroup);
    this.controls.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }
}
