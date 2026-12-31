/**
 * Declarative types, registries, and constants for Zenko's zero-dependency WebGL2 PBR 3D studio inspector.
 * All UI descriptors, shader indices, environment rigs, camera views, and defaults live here (zero hardcoding).
 */

export type ViewerShadingMode =
  | 'pbr'
  | 'albedo'
  | 'roughness'
  | 'metallic'
  | 'ao'
  | 'normals'
  | 'uv_checker'
  | 'clay'
  | 'wire_overlay'
  | 'wireframe'
  | 'matcap'

export type ViewerEnvPreset =
  | 'studio'
  | 'daylight'
  | 'sunset'
  | 'night_neon'
  | 'clean_white'
  | 'void'

export type ViewerToneMapper = 'pbr_neutral' | 'agx' | 'aces'

export type SkinningMode = 'lbs' | 'dual_quat'

export const MAX_MORPH_TARGETS = 64
export const SKIN_PALETTE_TEXELS_PER_JOINT = 6

export type CameraViewPreset = 'iso' | 'front' | 'back' | 'left' | 'right' | 'top' | 'bottom'

export type AlphaModeInt = 0 | 1 | 2 // 0 = OPAQUE, 1 = MASK, 2 = BLEND

export type Vec3 = [number, number, number]
export type Quat = [number, number, number, number]

export interface ParsedSubMesh {
  name: string
  positions: Float32Array
  normals: Float32Array
  tangents: Float32Array // vec4 per vertex: xyz tangent + w handedness (+1 / -1)
  uvs: Float32Array
  colors: Float32Array | null // optional RGB linear vertex colors (COLOR_0)
  indices: Uint32Array
  // Core PBR factors
  color: Vec3
  alpha: number
  roughness: number
  metallic: number
  emissive: Vec3
  normalScale: number
  occlusionStrength: number
  doubleSided: boolean
  alphaMode: AlphaModeInt
  alphaCutoff: number
  unlit: boolean
  // Three.js MeshPhysicalMaterial / glTF KHR_materials_* factors
  ior: number
  specularIntensity: number
  specularColor: Vec3
  clearcoat: number
  clearcoatRoughness: number
  transmission: number
  thickness: number
  attenuationColor: Vec3
  attenuationDistance: number
  dispersion: number
  sheen: number
  sheenRoughness: number
  sheenColor: Vec3
  iridescence: number
  iridescenceIor: number
  iridescenceThickness: number
  anisotropy: number
  anisotropyRotation: number
  // Texture indices (-1 if unused)
  baseTexIdx: number
  normalTexIdx: number
  mrTexIdx: number
  emissiveTexIdx: number
  aoTexIdx: number
  // Local AABB & scene-graph binding
  boundsMin: Vec3
  boundsMax: Vec3
  nodeIndex: number
  // glTF 2.0 Skinning & Morph Targets (Blendshapes)
  joints: Uint16Array | null
  weights: Float32Array | null
  skinIndex: number
  morphTargets: ParsedMorphTarget[]
  defaultMorphWeights: number[]
}

export interface ParsedGlbSkin {
  name: string
  joints: number[]
  inverseBindMatrices: Float32Array[]
  skeletonNode: number
}

export interface ParsedMorphTarget {
  name: string
  positionDeltas: Float32Array
  normalDeltas: Float32Array | null
}

export interface SubMeshMaterialOverride {
  color?: Vec3
  roughness?: number
  metallic?: number
  clearcoat?: number
  emissive?: Vec3
}

export interface ParsedGlbNode {
  name: string
  baseMatrix: Float32Array | null
  baseT: Vec3
  baseR: Quat
  baseS: Vec3
  children: number[]
  skin: number
  weights: number[] | null
}

export interface ParsedGlbAnimChannel {
  nodeIndex: number
  path: 'translation' | 'rotation' | 'scale' | 'weights'
  interpolation: 'LINEAR' | 'STEP' | 'CUBICSPLINE'
  times: Float32Array
  values: Float32Array
}

export interface ParsedGlbAnimation {
  name: string
  duration: number
  channels: ParsedGlbAnimChannel[]
}

export interface ParsedGlbTexture {
  bitmap: ImageBitmap
  wrapS: number
  wrapT: number
  srgb: boolean
}

export interface ParsedModel3D {
  subMeshes: ParsedSubMesh[]
  textures: ParsedGlbTexture[]
  nodes: ParsedGlbNode[]
  rootNodes: number[]
  skins: ParsedGlbSkin[]
  animations: ParsedGlbAnimation[]
  triCount: number
  vertCount: number
  totalBoneCount: number
  morphTargetNames: string[]
  boundsMin: Vec3
  boundsMax: Vec3
  dimensions: Vec3
  formatLabel: string
}

export interface CameraOrbitState {
  yaw: number
  pitch: number
  distance: number
  panX: number
  panY: number
  panZ: number
  ortho: boolean
}

export interface ViewerRenderSettings {
  shading: ViewerShadingMode
  envPreset: ViewerEnvPreset
  toneMapper: ViewerToneMapper
  exposure: number
  envRotation: number
  showGrid: boolean
  showContactShadow: boolean
  autoSpin: boolean
  selectedMeshIdx: number | null
  hiddenMeshes: ReadonlySet<number>
  skinningMode: SkinningMode
  morphWeightOverrides: Readonly<Record<string, number>>
  materialOverrides: Readonly<Record<number, SubMeshMaterialOverride>>
}

export interface ShadingModeDescriptor {
  id: ViewerShadingMode
  label: string
  shortLabel: string
  shaderIndex: number
  group: 'render' | 'channel'
}

export interface MaterialStudioOption {
  id: string
  label: string
}

export interface MaterialStudioCatalog {
  presets: MaterialStudioOption[]
  primitives: MaterialStudioOption[]
  pack_presets: MaterialStudioOption[]
}

export interface MaterialStudioState {
  active: boolean
  primitive: string
  preset: string
  seed: number
  uvScale: number
  normalScale: number
  roughnessScale: number
  metallicScale: number
  packPreset: string
  bitDepth16: boolean
}

export const DEFAULT_MATERIAL_STUDIO_STATE: Readonly<MaterialStudioState> = {
  active: false,
  primitive: 'material_ball',
  preset: 'brushed_steel',
  seed: 42,
  uvScale: 1.5,
  normalScale: 1.0,
  roughnessScale: 1.0,
  metallicScale: 1.0,
  packPreset: 'gltf_orm',
  bitDepth16: false,
}

export interface CustomHdrEnvInfo {
  name: string
  width: number
  height: number
}

export interface EnvPresetDescriptor {
  id: ViewerEnvPreset
  label: string
  bgHint: Vec3
  keyDir: Vec3
  keyColor: Vec3
  fillDir: Vec3
  fillColor: Vec3
  rimDir: Vec3
  rimColor: Vec3
  iblIntensity: number
}

export interface ToneMapperDescriptor {
  id: ViewerToneMapper
  label: string
  shaderIndex: number
}

export interface CameraViewDescriptor {
  id: CameraViewPreset
  label: string
  shortLabel: string
  shortcut: string
  yaw: number
  pitch: number
}

export const DEFAULT_CAMERA_STATE: Readonly<CameraOrbitState> = {
  yaw: 0.62,
  pitch: 0.34,
  distance: 3.15,
  panX: 0,
  panY: 0,
  panZ: 0,
  ortho: false,
}

export const DEFAULT_EXPOSURE = 1.08
export const MIN_EXPOSURE = 0.25
export const MAX_EXPOSURE = 2.6
export const MIN_CAMERA_DISTANCE = 0.65
export const MAX_CAMERA_DISTANCE = 14.0
export const MAX_PITCH_RAD = 1.54
export const ORBIT_DAMPING = 14.0
export const POINTER_PICK_THRESHOLD_PX = 5
export const PLAYBACK_SPEED_OPTIONS: readonly number[] = [0.25, 0.5, 1, 1.5, 2]

export const SHADING_MODE_DESCRIPTORS: readonly ShadingModeDescriptor[] = [
  { id: 'pbr', label: 'PBR Physical', shortLabel: 'PBR', shaderIndex: 0, group: 'render' },
  { id: 'clay', label: 'Sculpt Clay', shortLabel: 'Clay', shaderIndex: 1, group: 'render' },
  { id: 'wire_overlay', label: 'Shaded + Wire', shortLabel: 'Wire+', shaderIndex: 2, group: 'render' },
  { id: 'wireframe', label: 'Wireframe', shortLabel: 'Wire', shaderIndex: 3, group: 'render' },
  { id: 'matcap', label: 'Studio Matcap', shortLabel: 'Matcap', shaderIndex: 5, group: 'render' },
  { id: 'albedo', label: 'Albedo (BaseColor)', shortLabel: 'Albedo', shaderIndex: 7, group: 'channel' },
  { id: 'normals', label: 'World Normals', shortLabel: 'Normal', shaderIndex: 4, group: 'channel' },
  { id: 'roughness', label: 'Roughness Map', shortLabel: 'Rough', shaderIndex: 8, group: 'channel' },
  { id: 'metallic', label: 'Metallic Map', shortLabel: 'Metal', shaderIndex: 9, group: 'channel' },
  { id: 'ao', label: 'Ambient Occlusion', shortLabel: 'AO', shaderIndex: 10, group: 'channel' },
  { id: 'uv_checker', label: 'UV Checker Grid', shortLabel: 'UV', shaderIndex: 6, group: 'channel' },
]

export const SHADING_MODE_INDEX: Readonly<Record<ViewerShadingMode, number>> = Object.fromEntries(
  SHADING_MODE_DESCRIPTORS.map((d) => [d.id, d.shaderIndex]),
) as Record<ViewerShadingMode, number>

export const TONE_MAPPER_DESCRIPTORS: readonly ToneMapperDescriptor[] = [
  { id: 'pbr_neutral', label: 'PBR Neutral', shaderIndex: 0 },
  { id: 'agx', label: 'AgX Filmic', shaderIndex: 1 },
  { id: 'aces', label: 'ACES Filmic', shaderIndex: 2 },
]

export const TONE_MAPPER_INDEX: Readonly<Record<ViewerToneMapper, number>> = Object.fromEntries(
  TONE_MAPPER_DESCRIPTORS.map((d) => [d.id, d.shaderIndex]),
) as Record<ViewerToneMapper, number>

export const ENV_PRESET_DESCRIPTORS: readonly EnvPresetDescriptor[] = [
  {
    id: 'studio',
    label: 'Studio Room',
    bgHint: [0.055, 0.056, 0.064],
    keyDir: [0.58, 0.72, 0.38],
    keyColor: [2.5, 2.38, 2.22],
    fillDir: [-0.74, 0.28, 0.61],
    fillColor: [0.95, 1.05, 1.25],
    rimDir: [-0.22, 0.56, -0.8],
    rimColor: [1.55, 1.32, 1.15],
    iblIntensity: 1.05,
  },
  {
    id: 'daylight',
    label: 'Daylight Sky',
    bgHint: [0.08, 0.11, 0.16],
    keyDir: [0.52, 0.79, 0.32],
    keyColor: [3.1, 2.95, 2.65],
    fillDir: [-0.62, 0.48, 0.62],
    fillColor: [0.85, 1.05, 1.38],
    rimDir: [-0.4, 0.25, -0.88],
    rimColor: [0.75, 0.85, 1.05],
    iblIntensity: 1.12,
  },
  {
    id: 'sunset',
    label: 'Golden Hour',
    bgHint: [0.075, 0.052, 0.06],
    keyDir: [0.78, 0.34, 0.52],
    keyColor: [3.2, 1.95, 1.15],
    fillDir: [-0.68, 0.52, 0.52],
    fillColor: [0.68, 0.78, 1.25],
    rimDir: [-0.35, 0.45, -0.82],
    rimColor: [1.9, 1.05, 0.72],
    iblIntensity: 1.0,
  },
  {
    id: 'night_neon',
    label: 'Obsidian Rim',
    bgHint: [0.032, 0.034, 0.042],
    keyDir: [0.65, 0.55, 0.52],
    keyColor: [2.4, 1.45, 1.05],
    fillDir: [-0.78, 0.32, 0.54],
    fillColor: [0.62, 1.15, 1.55],
    rimDir: [0.08, 0.65, -0.75],
    rimColor: [2.1, 1.95, 1.85],
    iblIntensity: 0.92,
  },
  {
    id: 'clean_white',
    label: 'High-Key Sweep',
    bgHint: [0.16, 0.165, 0.175],
    keyDir: [0.45, 0.82, 0.35],
    keyColor: [2.35, 2.35, 2.35],
    fillDir: [-0.65, 0.45, 0.61],
    fillColor: [1.35, 1.38, 1.44],
    rimDir: [0.15, 0.55, -0.82],
    rimColor: [1.25, 1.25, 1.3],
    iblIntensity: 1.25,
  },
  {
    id: 'void',
    label: 'Matte Void',
    bgHint: [0.025, 0.026, 0.03],
    keyDir: [0.62, 0.68, 0.39],
    keyColor: [2.65, 2.52, 2.38],
    fillDir: [-0.72, 0.18, 0.67],
    fillColor: [0.55, 0.62, 0.72],
    rimDir: [-0.28, 0.52, -0.81],
    rimColor: [1.75, 1.65, 1.55],
    iblIntensity: 0.72,
  },
]

export const ENV_PRESET_MAP: Readonly<Record<ViewerEnvPreset, EnvPresetDescriptor>> =
  Object.fromEntries(ENV_PRESET_DESCRIPTORS.map((d) => [d.id, d])) as Record<
    ViewerEnvPreset,
    EnvPresetDescriptor
  >

export const CAMERA_VIEW_DESCRIPTORS: readonly CameraViewDescriptor[] = [
  { id: 'iso', label: 'Isometric', shortLabel: 'Iso', shortcut: '1', yaw: 0.62, pitch: 0.34 },
  { id: 'front', label: 'Front (+Z)', shortLabel: 'Front', shortcut: '2', yaw: 0, pitch: 0.02 },
  { id: 'right', label: 'Right (+X)', shortLabel: 'Right', shortcut: '3', yaw: Math.PI * 0.5, pitch: 0.02 },
  { id: 'back', label: 'Back (-Z)', shortLabel: 'Back', shortcut: '4', yaw: Math.PI, pitch: 0.02 },
  { id: 'left', label: 'Left (-X)', shortLabel: 'Left', shortcut: '5', yaw: -Math.PI * 0.5, pitch: 0.02 },
  { id: 'top', label: 'Top (+Y)', shortLabel: 'Top', shortcut: '6', yaw: 0, pitch: 1.5 },
  { id: 'bottom', label: 'Bottom (-Y)', shortLabel: 'Bot', shortcut: '7', yaw: 0, pitch: -1.5 },
]

export const CAMERA_VIEW_BY_KEY: Readonly<Record<string, CameraViewDescriptor>> = Object.fromEntries(
  CAMERA_VIEW_DESCRIPTORS.map((d) => [d.shortcut, d]),
)

export function createDefaultSubMeshMaterial(): Omit<
  ParsedSubMesh,
  'name' | 'positions' | 'normals' | 'tangents' | 'uvs' | 'colors' | 'indices' | 'boundsMin' | 'boundsMax' | 'nodeIndex'
> {
  return {
    color: [0.84, 0.84, 0.86],
    alpha: 1,
    roughness: 0.45,
    metallic: 0.08,
    emissive: [0, 0, 0],
    normalScale: 1,
    occlusionStrength: 1,
    doubleSided: false,
    alphaMode: 0,
    alphaCutoff: 0.5,
    unlit: false,
    ior: 1.5,
    specularIntensity: 1,
    specularColor: [1, 1, 1],
    clearcoat: 0,
    clearcoatRoughness: 0.08,
    transmission: 0,
    thickness: 0,
    attenuationColor: [1, 1, 1],
    attenuationDistance: 1e6,
    dispersion: 0,
    sheen: 0,
    sheenRoughness: 0.5,
    sheenColor: [0, 0, 0],
    iridescence: 0,
    iridescenceIor: 1.3,
    iridescenceThickness: 400,
    anisotropy: 0,
    anisotropyRotation: 0,
    baseTexIdx: -1,
    normalTexIdx: -1,
    mrTexIdx: -1,
    emissiveTexIdx: -1,
    aoTexIdx: -1,
    joints: null,
    weights: null,
    skinIndex: -1,
    morphTargets: [],
    defaultMorphWeights: [],
  }
}
