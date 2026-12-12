export type DiffStatus = 'Unchanged' | 'TrimModified' | 'Modified' | 'Added' | 'Removed';

export type ViewMode = 'overlay' | 'side-by-side';

export type SectionAxis = 'none' | 'x' | 'y' | 'z';

export interface BoundingBox {
  min: [number, number, number];
  max: [number, number, number];
}

export interface FaceDiff {
  face_id: string;
  part_id: string;
  side: 'new' | 'old';
  local_face_index: number;
  matched_face_id: string;
  status: DiffStatus;
  surface_type: string;
  area_mm2: number;
  area_delta_mm2: number;
  max_deviation_mm: number;
  mean_deviation_mm: number;
  centroid: [number, number, number];
  normal: [number, number, number];
  bbox: BoundingBox;
  triangle_start: number;
  triangle_count: number;
}

export interface PartDiff {
  part_id: string;
  name: string;
  prototype_id: string;
  side: 'matched' | 'added' | 'removed';
  old_mesh_node: string;
  new_mesh_node: string;
  old_volume_mm3: number;
  new_volume_mm3: number;
  old_area_mm2: number;
  new_area_mm2: number;
  old_face_count: number;
  new_face_count: number;
  reused_from_instance_cache: boolean;
  faces: FaceDiff[];
}

export interface DiffManifest {
  schema_version: string;
  old_file: string;
  new_file: string;
  glb_file: string;
  edges_bin_file: string;
  edges_json_file: string;
  scene_bbox: BoundingBox;
  alignment: {
    applied: boolean;
    method: string;
    initial_rmse_mm: number;
    final_rmse_mm: number;
    icp_iterations: number;
  };
  summary: {
    total_parts: number;
    unique_prototypes: number;
    instance_cache_hits: number;
    total_faces: number;
    unchanged_faces: number;
    trim_modified_faces: number;
    modified_faces: number;
    added_faces: number;
    removed_faces: number;
    max_deviation_mm: number;
    elapsed_ms: number;
  };
  parts: PartDiff[];
}

export interface EdgesMetadata {
  schema_version: string;
  binary_file: string;
  format: string;
  parts: Array<{
    node_name: string;
    part_name: string;
    side: 'old' | 'new';
    byte_offset: number;
    vertex_count: number;
  }>;
}
