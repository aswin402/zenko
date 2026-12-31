/**
 * Zero-dependency WebGL2 PBR Renderer for Zenko's 3D Studio Inspector.
 * Manages GPU mesh VAOs, triangle-edge wireframe buffers, glTF textures, cached procedural
 * PMREM cubemaps, depth-sorted transparent passes, studio floor grid + contact shadow,
 * raycast part picking, and crisp PNG viewport snapshot capture.
 */

import {
  bakePmremFromEquirectHdr,
  uploadBakedPmremToWebGL,
  uploadPmremToWebGL,
  type DecodedEquirectHdr,
} from './envmap'
import {
  computeSkinPaletteData,
  computeWorldMatrices,
  evaluateNodeMorphWeights,
  mat3NormalFromMat4,
  mat4Identity,
  mat4Invert,
  mat4LookAt,
  mat4Mul,
  mat4Orthographic,
  mat4Perspective,
  pickSubMeshByRay,
  transformPointMat4,
} from './math'
import { PBR_FRAG_SHADER, PBR_VERT_SHADER, STAGE_FRAG_SHADER, STAGE_VERT_SHADER } from './shaders'
import {
  ENV_PRESET_MAP,
  MAX_MORPH_TARGETS,
  SHADING_MODE_INDEX,
  SKIN_PALETTE_TEXELS_PER_JOINT,
  TONE_MAPPER_INDEX,
  type CameraOrbitState,
  type ParsedModel3D,
  type ParsedSubMesh,
  type Vec3,
  type ViewerEnvPreset,
  type ViewerRenderSettings,
} from './types'

interface GpuSubMesh {
  vao: WebGLVertexArrayObject
  posBuf: WebGLBuffer
  normBuf: WebGLBuffer
  tanBuf: WebGLBuffer
  uvBuf: WebGLBuffer
  colBuf: WebGLBuffer | null
  jointsBuf: WebGLBuffer | null
  weightsBuf: WebGLBuffer | null
  morphTex: WebGLTexture | null
  morphTexWidth: number
  morphCount: number
  idxBuf: WebGLBuffer
  wireIdxBuf: WebGLBuffer
  indexCount: number
  wireIndexCount: number
  hasVColor: boolean
  hasSkin: boolean
  centroidLocal: Vec3
  meta: ParsedSubMesh
  subMeshIndex: number
}

interface GpuSkinPalette {
  tex: WebGLTexture
  jointCount: number
  data: Float32Array
}

interface ThemeRgbTokens {
  accent: Vec3
  grid: Vec3
}

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const sh = gl.createShader(type)
  if (!sh) throw new Error('WebGL2 shader allocation failed')
  gl.shaderSource(sh, src)
  gl.compileShader(sh)
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(sh) || 'unknown shader error'
    gl.deleteShader(sh)
    throw new Error(`WebGL2 shader compile failed: ${log}`)
  }
  return sh
}

function linkProgram(gl: WebGL2RenderingContext, vsSrc: string, fsSrc: string): WebGLProgram {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vsSrc)
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fsSrc)
  const prog = gl.createProgram()
  if (!prog) throw new Error('WebGL2 program allocation failed')
  gl.attachShader(prog, vs)
  gl.attachShader(prog, fs)
  gl.linkProgram(prog)
  gl.deleteShader(vs)
  gl.deleteShader(fs)
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(prog) || 'unknown link error'
    gl.deleteProgram(prog)
    throw new Error(`WebGL2 program link failed: ${log}`)
  }
  return prog
}

function buildWireframeEdgeIndices(triIndices: Uint32Array): Uint32Array {
  const triCount = Math.floor(triIndices.length / 3)
  const out = new Uint32Array(triCount * 6)
  for (let t = 0; t < triCount; t++) {
    const a = triIndices[t * 3]
    const b = triIndices[t * 3 + 1]
    const c = triIndices[t * 3 + 2]
    const o = t * 6
    out[o] = a; out[o + 1] = b
    out[o + 2] = b; out[o + 3] = c
    out[o + 4] = c; out[o + 5] = a
  }
  return out
}

function parseCssColorToRgb01(raw: string, fallback: Vec3): Vec3 {
  const s = raw.trim()
  if (s.startsWith('#')) {
    const hex = s.slice(1)
    if (hex.length === 6 || hex.length === 8) {
      return [
        Number.parseInt(hex.slice(0, 2), 16) / 255,
        Number.parseInt(hex.slice(2, 4), 16) / 255,
        Number.parseInt(hex.slice(4, 6), 16) / 255,
      ]
    }
    if (hex.length === 3) {
      return [
        Number.parseInt(hex[0] + hex[0], 16) / 255,
        Number.parseInt(hex[1] + hex[1], 16) / 255,
        Number.parseInt(hex[2] + hex[2], 16) / 255,
      ]
    }
  }
  const open = s.indexOf('(')
  const close = s.indexOf(')')
  if (open >= 0 && close > open) {
    const body = s.slice(open + 1, close)
    const nums: number[] = []
    let token = ''
    for (let i = 0; i <= body.length; i++) {
      const ch = i < body.length ? body[i] : ' '
      if (ch === ',' || ch === '/' || ch === ' ' || ch === '\t') {
        if (token.length > 0) {
          const val = Number.parseFloat(token)
          if (Number.isFinite(val)) nums.push(val)
          token = ''
        }
      } else {
        token += ch
      }
    }
    if (nums.length >= 3) {
      return [nums[0] / 255, nums[1] / 255, nums[2] / 255]
    }
  }
  return fallback
}

function readLiveThemeTokens(): ThemeRgbTokens {
  const cs = getComputedStyle(document.documentElement)
  const accent = parseCssColorToRgb01(cs.getPropertyValue('--accent') || '#ea5829', [0.92, 0.35, 0.16])
  const border = parseCssColorToRgb01(cs.getPropertyValue('--muted') || '#888892', [0.55, 0.55, 0.6])
  return { accent, grid: border }
}

function createSolidTexture(gl: WebGL2RenderingContext, rgba: [number, number, number, number]): WebGLTexture {
  const tex = gl.createTexture()!
  gl.bindTexture(gl.TEXTURE_2D, tex)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(rgba))
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
  return tex
}

export class Model3DWebGLRenderer {
  private readonly canvas: HTMLCanvasElement
  private readonly gl: WebGL2RenderingContext
  private readonly pbrProg: WebGLProgram
  private readonly stageProg: WebGLProgram
  private readonly pbrLoc: Record<string, WebGLUniformLocation | null>
  private readonly stageLoc: Record<string, WebGLUniformLocation | null>
  private readonly stageVao: WebGLVertexArrayObject
  private readonly stageBuf: WebGLBuffer
  private readonly fallbackWhiteTex: WebGLTexture
  private readonly fallbackNormalTex: WebGLTexture
  private readonly fallbackJointTex: WebGLTexture
  private readonly fallbackMorphTex: WebGLTexture
  private readonly envCubeCache = new Map<ViewerEnvPreset, WebGLTexture>()
  private customEnvCube: WebGLTexture | null = null
  private customEnvKeyDir: Vec3 | null = null
  private customEnvKeyColor: Vec3 | null = null

  private model: ParsedModel3D | null = null
  private gpuMeshes: GpuSubMesh[] = []
  private gpuTextures: WebGLTexture[] = []
  private gpuSkins: GpuSkinPalette[] = []
  private readonly morphWeightUniformBuf = new Float32Array(MAX_MORPH_TARGETS)
  private modelBaseMat: Float32Array = mat4Identity()
  private normFloorY = -0.75
  private normShadowHalf: [number, number] = [0.7, 0.7]
  private lastWorldMats: Float32Array[] = []
  private lastViewProj: Float32Array = mat4Identity()

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas
    const gl = canvas.getContext('webgl2', {
      antialias: true,
      alpha: true,
      premultipliedAlpha: true,
      preserveDrawingBuffer: true,
      powerPreference: 'high-performance',
    })
    if (!gl) throw new Error('WebGL2 context unavailable in this browser/webview')
    this.gl = gl

    this.pbrProg = linkProgram(gl, PBR_VERT_SHADER, PBR_FRAG_SHADER)
    this.stageProg = linkProgram(gl, STAGE_VERT_SHADER, STAGE_FRAG_SHADER)

    const pbrUniforms = [
      'u_mvp', 'u_model', 'u_normal_mat', 'u_view',
      'u_joint_tex', 'u_has_skin', 'u_skin_mode',
      'u_morph_tex', 'u_morph_count', 'u_morph_tex_w', 'u_morph_weights',
      'u_base_color', 'u_alpha', 'u_roughness', 'u_metallic', 'u_emissive',
      'u_normal_scale', 'u_ao_strength', 'u_alpha_mode', 'u_alpha_cutoff', 'u_unlit',
      'u_ior', 'u_spec_intensity', 'u_spec_color', 'u_clearcoat', 'u_clearcoat_rough',
      'u_transmission', 'u_thickness', 'u_attenuation_color', 'u_attenuation_dist', 'u_dispersion',
      'u_sheen', 'u_sheen_rough', 'u_sheen_color',
      'u_iridescence', 'u_iridescence_ior', 'u_iridescence_thick',
      'u_anisotropy', 'u_anisotropy_rot',
      'u_has_base_tex', 'u_has_norm_tex', 'u_has_mr_tex', 'u_has_emissive_tex', 'u_has_ao_tex', 'u_has_vcolor',
      'u_base_tex', 'u_norm_tex', 'u_mr_tex', 'u_emissive_tex', 'u_ao_tex', 'u_env_cube',
      'u_cam_pos', 'u_key_dir', 'u_key_col', 'u_fill_dir', 'u_fill_col', 'u_rim_dir', 'u_rim_col',
      'u_ibl_intensity', 'u_env_rot', 'u_exposure',
      'u_shading_mode', 'u_tone_mapper', 'u_wire_pass', 'u_selected', 'u_accent',
    ]
    this.pbrLoc = Object.fromEntries(pbrUniforms.map((u) => [u, gl.getUniformLocation(this.pbrProg, u)]))

    const stageUniforms = [
      'u_view_proj', 'u_floor_y', 'u_stage_radius',
      'u_grid_col', 'u_accent', 'u_shadow_half', 'u_show_grid', 'u_show_shadow',
    ]
    this.stageLoc = Object.fromEntries(stageUniforms.map((u) => [u, gl.getUniformLocation(this.stageProg, u)]))

    // Bind fixed sampler slots once
    gl.useProgram(this.pbrProg)
    gl.uniform1i(this.pbrLoc.u_base_tex, 0)
    gl.uniform1i(this.pbrLoc.u_norm_tex, 1)
    gl.uniform1i(this.pbrLoc.u_mr_tex, 2)
    gl.uniform1i(this.pbrLoc.u_emissive_tex, 3)
    gl.uniform1i(this.pbrLoc.u_ao_tex, 4)
    gl.uniform1i(this.pbrLoc.u_env_cube, 5)
    gl.uniform1i(this.pbrLoc.u_joint_tex, 6)
    gl.uniform1i(this.pbrLoc.u_morph_tex, 7)

    // Stage floor quad (-1..+1 XZ)
    this.stageVao = gl.createVertexArray()!
    this.stageBuf = gl.createBuffer()!
    gl.bindVertexArray(this.stageVao)
    gl.bindBuffer(gl.ARRAY_BUFFER, this.stageBuf)
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW)
    gl.enableVertexAttribArray(0)
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
    gl.bindVertexArray(null)

    this.fallbackWhiteTex = createSolidTexture(gl, [255, 255, 255, 255])
    this.fallbackNormalTex = createSolidTexture(gl, [128, 128, 255, 255])

    // Fallback 6x1 RGBA32F joint texture (identity matrix + identity dual-quat)
    this.fallbackJointTex = gl.createTexture()!
    gl.bindTexture(gl.TEXTURE_2D, this.fallbackJointTex)
    const idJoint = new Float32Array(SKIN_PALETTE_TEXELS_PER_JOINT * 4)
    idJoint[0] = 1; idJoint[5] = 1; idJoint[10] = 1; idJoint[15] = 1; idJoint[19] = 1
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, SKIN_PALETTE_TEXELS_PER_JOINT, 1, 0, gl.RGBA, gl.FLOAT, idJoint)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)

    // Fallback 1x1x1 RGBA32F morph texture array
    this.fallbackMorphTex = gl.createTexture()!
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.fallbackMorphTex)
    gl.texImage3D(gl.TEXTURE_2D_ARRAY, 0, gl.RGBA32F, 1, 1, 1, 0, gl.RGBA, gl.FLOAT, new Float32Array(4))
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.NEAREST)
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  }

  private getEnvCube(preset: ViewerEnvPreset): WebGLTexture | null {
    const existing = this.envCubeCache.get(preset)
    if (existing) return existing
    const tex = uploadPmremToWebGL(this.gl, preset)
    if (tex) this.envCubeCache.set(preset, tex)
    return tex
  }

  public setCustomHdrEnv(hdr: DecodedEquirectHdr | null): void {
    if (this.customEnvCube) {
      this.gl.deleteTexture(this.customEnvCube)
      this.customEnvCube = null
    }
    this.customEnvKeyDir = null
    this.customEnvKeyColor = null
    if (!hdr) return
    const baked = bakePmremFromEquirectHdr(hdr)
    this.customEnvCube = uploadBakedPmremToWebGL(this.gl, baked)
    this.customEnvKeyDir = hdr.keyDir
    this.customEnvKeyColor = hdr.keyColor
  }

  private clearModelResources(): void {
    const gl = this.gl
    for (const gm of this.gpuMeshes) {
      gl.deleteVertexArray(gm.vao)
      gl.deleteBuffer(gm.posBuf)
      gl.deleteBuffer(gm.normBuf)
      gl.deleteBuffer(gm.tanBuf)
      gl.deleteBuffer(gm.uvBuf)
      if (gm.colBuf) gl.deleteBuffer(gm.colBuf)
      if (gm.jointsBuf) gl.deleteBuffer(gm.jointsBuf)
      if (gm.weightsBuf) gl.deleteBuffer(gm.weightsBuf)
      if (gm.morphTex) gl.deleteTexture(gm.morphTex)
      gl.deleteBuffer(gm.idxBuf)
      gl.deleteBuffer(gm.wireIdxBuf)
    }
    for (const tex of this.gpuTextures) gl.deleteTexture(tex)
    for (const sk of this.gpuSkins) gl.deleteTexture(sk.tex)
    this.gpuMeshes = []
    this.gpuTextures = []
    this.gpuSkins = []
  }

  public setModel(model: ParsedModel3D): void {
    this.clearModelResources()
    this.model = model
    const gl = this.gl

    // Normalize model bounding box cleanly to ~1.9 unit radius centered at origin
    const cx = (model.boundsMin[0] + model.boundsMax[0]) * 0.5
    const cy = (model.boundsMin[1] + model.boundsMax[1]) * 0.5
    const cz = (model.boundsMin[2] + model.boundsMax[2]) * 0.5
    const maxSpan = Math.max(model.dimensions[0], model.dimensions[1], model.dimensions[2], 1e-4)
    const scale = 1.85 / maxSpan
    this.modelBaseMat = new Float32Array([
      scale, 0, 0, 0,
      0, scale, 0, 0,
      0, 0, scale, 0,
      -cx * scale, -cy * scale, -cz * scale, 1,
    ])
    this.normFloorY = (model.boundsMin[1] - cy) * scale - 0.004
    this.normShadowHalf = [
      Math.max(0.28, model.dimensions[0] * scale * 0.55),
      Math.max(0.28, model.dimensions[2] * scale * 0.55),
    ]

    // Upload textures (SRGB8_ALPHA8 for baseColor/emissive so shader works in true linear space!)
    for (const t of model.textures) {
      const tex = gl.createTexture()!
      gl.bindTexture(gl.TEXTURE_2D, tex)
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, 0)
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        t.srgb ? gl.SRGB8_ALPHA8 : gl.RGBA8,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        t.bitmap,
      )
      gl.generateMipmap(gl.TEXTURE_2D)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, t.wrapS)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, t.wrapT)
      this.gpuTextures.push(tex)
    }

    // Allocate RGBA32F joint palette textures (width=6, height=jointCount) per skin
    for (const skin of model.skins) {
      const jointCount = Math.max(1, skin.joints.length)
      const data = new Float32Array(jointCount * SKIN_PALETTE_TEXELS_PER_JOINT * 4)
      const tex = gl.createTexture()!
      gl.bindTexture(gl.TEXTURE_2D, tex)
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        gl.RGBA32F,
        SKIN_PALETTE_TEXELS_PER_JOINT,
        jointCount,
        0,
        gl.RGBA,
        gl.FLOAT,
        data,
      )
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
      this.gpuSkins.push({ tex, jointCount, data })
    }

    // Upload submesh VAOs
    for (let idx = 0; idx < model.subMeshes.length; idx++) {
      const sm = model.subMeshes[idx]
      const vao = gl.createVertexArray()!
      gl.bindVertexArray(vao)

      const bindAttr = (loc: number, data: Float32Array, size: number): WebGLBuffer => {
        const b = gl.createBuffer()!
        gl.bindBuffer(gl.ARRAY_BUFFER, b)
        gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW)
        gl.enableVertexAttribArray(loc)
        gl.vertexAttribPointer(loc, size, gl.FLOAT, false, 0, 0)
        return b
      }

      const posBuf = bindAttr(0, sm.positions, 3)
      const normBuf = bindAttr(1, sm.normals, 3)
      const tanBuf = bindAttr(2, sm.tangents, 4)
      const uvBuf = bindAttr(3, sm.uvs, 2)
      let colBuf: WebGLBuffer | null = null
      if (sm.colors) {
        colBuf = bindAttr(4, sm.colors, 3)
      } else {
        gl.disableVertexAttribArray(4)
        gl.vertexAttrib3f(4, 1, 1, 1)
      }

      let jointsBuf: WebGLBuffer | null = null
      let weightsBuf: WebGLBuffer | null = null
      const hasSkin = Boolean(sm.skinIndex >= 0 && sm.skinIndex < this.gpuSkins.length && sm.joints && sm.weights)
      if (hasSkin && sm.joints && sm.weights) {
        jointsBuf = gl.createBuffer()!
        gl.bindBuffer(gl.ARRAY_BUFFER, jointsBuf)
        gl.bufferData(gl.ARRAY_BUFFER, sm.joints, gl.STATIC_DRAW)
        gl.enableVertexAttribArray(5)
        gl.vertexAttribPointer(5, 4, gl.UNSIGNED_SHORT, false, 0, 0)
        weightsBuf = bindAttr(6, sm.weights, 4)
      } else {
        gl.disableVertexAttribArray(5)
        gl.vertexAttrib4f(5, 0, 0, 0, 0)
        gl.disableVertexAttribArray(6)
        gl.vertexAttrib4f(6, 1, 0, 0, 0)
      }

      // Upload Morph Target RGBA32F TEXTURE_2D_ARRAY (slice 2*i = POS delta, 2*i+1 = NORM delta)
      let morphTex: WebGLTexture | null = null
      let morphTexWidth = 0
      const morphCount = Math.min(sm.morphTargets.length, MAX_MORPH_TARGETS)
      if (morphCount > 0) {
        const vCount = Math.floor(sm.positions.length / 3)
        morphTexWidth = Math.max(1, Math.min(vCount, 2048))
        const morphTexHeight = Math.max(1, Math.ceil(vCount / morphTexWidth))
        const depth = morphCount * 2
        const texData = new Float32Array(morphTexWidth * morphTexHeight * depth * 4)
        const sliceStride = morphTexWidth * morphTexHeight * 4
        for (let m = 0; m < morphCount; m++) {
          const mt = sm.morphTargets[m]
          const posSlice = (m * 2) * sliceStride
          const normSlice = (m * 2 + 1) * sliceStride
          for (let v = 0; v < vCount; v++) {
            const pOff = posSlice + v * 4
            texData[pOff] = mt.positionDeltas[v * 3]
            texData[pOff + 1] = mt.positionDeltas[v * 3 + 1]
            texData[pOff + 2] = mt.positionDeltas[v * 3 + 2]
            if (mt.normalDeltas) {
              const nOff = normSlice + v * 4
              texData[nOff] = mt.normalDeltas[v * 3]
              texData[nOff + 1] = mt.normalDeltas[v * 3 + 1]
              texData[nOff + 2] = mt.normalDeltas[v * 3 + 2]
            }
          }
        }
        morphTex = gl.createTexture()!
        gl.bindTexture(gl.TEXTURE_2D_ARRAY, morphTex)
        gl.texImage3D(
          gl.TEXTURE_2D_ARRAY,
          0,
          gl.RGBA32F,
          morphTexWidth,
          morphTexHeight,
          depth,
          0,
          gl.RGBA,
          gl.FLOAT,
          texData,
        )
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.NEAREST)
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
      }

      const idxBuf = gl.createBuffer()!
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, idxBuf)
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, sm.indices, gl.STATIC_DRAW)

      const wireIndices = buildWireframeEdgeIndices(sm.indices)
      const wireIdxBuf = gl.createBuffer()!
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, wireIdxBuf)
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, wireIndices, gl.STATIC_DRAW)
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, idxBuf)

      gl.bindVertexArray(null)

      this.gpuMeshes.push({
        vao,
        posBuf,
        normBuf,
        tanBuf,
        uvBuf,
        colBuf,
        jointsBuf,
        weightsBuf,
        morphTex,
        morphTexWidth,
        morphCount,
        idxBuf,
        wireIdxBuf,
        indexCount: sm.indices.length,
        wireIndexCount: wireIndices.length,
        hasVColor: Boolean(sm.colors),
        hasSkin,
        centroidLocal: [
          (sm.boundsMin[0] + sm.boundsMax[0]) * 0.5,
          (sm.boundsMin[1] + sm.boundsMax[1]) * 0.5,
          (sm.boundsMin[2] + sm.boundsMax[2]) * 0.5,
        ],
        meta: sm,
        subMeshIndex: idx,
      })
    }
  }

  public render(
    camera: CameraOrbitState,
    settings: ViewerRenderSettings,
    animIndex: number,
    animTimeSec: number,
  ): void {
    const gl = this.gl
    const model = this.model
    if (!model) return

    const dpr = Math.min(window.devicePixelRatio || 1, 2)
    const w = Math.max(2, Math.floor(this.canvas.clientWidth * dpr))
    const h = Math.max(2, Math.floor(this.canvas.clientHeight * dpr))
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w
      this.canvas.height = h
    }

    gl.viewport(0, 0, w, h)
    gl.clearColor(0, 0, 0, 0)
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
    gl.enable(gl.DEPTH_TEST)
    gl.depthFunc(gl.LEQUAL)
    gl.depthMask(true)

    const target: Vec3 = [camera.panX, camera.panY, camera.panZ]
    const eye: Vec3 = [
      target[0] + Math.sin(camera.yaw) * Math.cos(camera.pitch) * camera.distance,
      target[1] + Math.sin(camera.pitch) * camera.distance,
      target[2] + Math.cos(camera.yaw) * Math.cos(camera.pitch) * camera.distance,
    ]
    const aspect = w / h
    const proj = camera.ortho
      ? mat4Orthographic(camera.distance * 0.42, aspect, 0.05, 80)
      : mat4Perspective((40 * Math.PI) / 180, aspect, 0.05, 80)
    const view = mat4LookAt(eye, target, [0, 1, 0])
    const viewProj = mat4Mul(proj, view)
    this.lastViewProj = viewProj

    const activeAnim = animIndex >= 0 && animIndex < model.animations.length ? model.animations[animIndex] : null
    const worldMats = computeWorldMatrices(model.nodes, model.rootNodes, activeAnim, animTimeSec)
    const animMorphWeights = evaluateNodeMorphWeights(model.nodes, activeAnim, animTimeSec)
    this.lastWorldMats = worldMats

    // Update GPU RGBA32F joint palette textures (LBS mat4 + Dual-Quaternion) once per frame
    for (let sIdx = 0; sIdx < this.gpuSkins.length; sIdx++) {
      const gpuSkin = this.gpuSkins[sIdx]
      const skinDef = model.skins[sIdx]
      if (!skinDef) continue
      computeSkinPaletteData(skinDef, worldMats, gpuSkin.data)
      gl.activeTexture(gl.TEXTURE6)
      gl.bindTexture(gl.TEXTURE_2D, gpuSkin.tex)
      gl.texSubImage2D(
        gl.TEXTURE_2D,
        0,
        0,
        0,
        SKIN_PALETTE_TEXELS_PER_JOINT,
        gpuSkin.jointCount,
        gl.RGBA,
        gl.FLOAT,
        gpuSkin.data,
      )
    }

    const theme = readLiveThemeTokens()
    const envDesc = ENV_PRESET_MAP[settings.envPreset]
    const useCustomHdr = this.customEnvCube !== null
    const envCube = this.customEnvCube ?? this.getEnvCube(settings.envPreset)

    // 1. Studio Floor Grid + Soft Contact Shadow (drawn beneath opaque scene with depth write off)
    if (settings.showGrid || settings.showContactShadow) {
      gl.useProgram(this.stageProg)
      gl.disable(gl.CULL_FACE)
      gl.enable(gl.BLEND)
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA)
      gl.depthMask(false)

      gl.uniformMatrix4fv(this.stageLoc.u_view_proj, false, viewProj)
      gl.uniform1f(this.stageLoc.u_floor_y, this.normFloorY)
      gl.uniform1f(this.stageLoc.u_stage_radius, 6.2)
      gl.uniform3fv(this.stageLoc.u_grid_col, theme.grid)
      gl.uniform3fv(this.stageLoc.u_accent, theme.accent)
      gl.uniform2fv(this.stageLoc.u_shadow_half, this.normShadowHalf)
      gl.uniform1i(this.stageLoc.u_show_grid, settings.showGrid ? 1 : 0)
      gl.uniform1i(this.stageLoc.u_show_shadow, settings.showContactShadow ? 1 : 0)

      gl.bindVertexArray(this.stageVao)
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4)
      gl.bindVertexArray(null)
      gl.depthMask(true)
    }

    // 2. Partition visible submeshes into opaque/mask pass vs back-to-front sorted BLEND pass
    interface DrawEntry {
      gm: GpuSubMesh
      meshWorld: Float32Array
      mvp: Float32Array
      normalMat: Float32Array
      camDistSq: number
    }
    const opaqueQueue: DrawEntry[] = []
    const blendQueue: DrawEntry[] = []

    for (const gm of this.gpuMeshes) {
      if (settings.hiddenMeshes.has(gm.subMeshIndex)) continue
      // Per glTF 2.0 §3.7.3.2, skinned meshes use joint world matrices directly (ignoring mesh node transform)
      const nodeMat =
        !gm.hasSkin && gm.meta.nodeIndex >= 0 && gm.meta.nodeIndex < worldMats.length
          ? worldMats[gm.meta.nodeIndex]
          : null
      const meshWorld = nodeMat ? mat4Mul(this.modelBaseMat, nodeMat) : this.modelBaseMat
      const mvp = mat4Mul(viewProj, meshWorld)
      const normalMat = mat3NormalFromMat4(meshWorld)
      const centerW = transformPointMat4(meshWorld, gm.centroidLocal)
      const dx = centerW[0] - eye[0]
      const dy = centerW[1] - eye[1]
      const dz = centerW[2] - eye[2]
      const entry: DrawEntry = { gm, meshWorld, mvp, normalMat, camDistSq: dx * dx + dy * dy + dz * dz }

      if (gm.meta.alphaMode === 2 || gm.meta.alpha < 0.999) {
        blendQueue.push(entry)
      } else {
        opaqueQueue.push(entry)
      }
    }
    // Back-to-front depth sort for transparent glass/blended submeshes
    blendQueue.sort((a, b) => b.camDistSq - a.camDistSq)

    // 3. Configure PBR Program shared uniforms
    gl.useProgram(this.pbrProg)
    gl.uniformMatrix4fv(this.pbrLoc.u_view, false, view)
    gl.uniform3fv(this.pbrLoc.u_cam_pos, eye)
    gl.uniform3fv(
      this.pbrLoc.u_key_dir,
      useCustomHdr && this.customEnvKeyDir ? this.customEnvKeyDir : envDesc.keyDir,
    )
    gl.uniform3fv(
      this.pbrLoc.u_key_col,
      useCustomHdr && this.customEnvKeyColor ? this.customEnvKeyColor : envDesc.keyColor,
    )
    gl.uniform3fv(this.pbrLoc.u_fill_dir, envDesc.fillDir)
    gl.uniform3fv(
      this.pbrLoc.u_fill_col,
      useCustomHdr ? [0.28, 0.3, 0.34] : envDesc.fillColor,
    )
    gl.uniform3fv(this.pbrLoc.u_rim_dir, envDesc.rimDir)
    gl.uniform3fv(
      this.pbrLoc.u_rim_col,
      useCustomHdr ? [0.35, 0.35, 0.38] : envDesc.rimColor,
    )
    gl.uniform1f(this.pbrLoc.u_ibl_intensity, useCustomHdr ? 1.25 : envDesc.iblIntensity)
    gl.uniform1f(this.pbrLoc.u_env_rot, settings.envRotation)
    gl.uniform1f(this.pbrLoc.u_exposure, settings.exposure)
    gl.uniform1i(this.pbrLoc.u_shading_mode, SHADING_MODE_INDEX[settings.shading])
    gl.uniform1i(this.pbrLoc.u_tone_mapper, TONE_MAPPER_INDEX[settings.toneMapper])
    gl.uniform1i(this.pbrLoc.u_skin_mode, settings.skinningMode === 'dual_quat' ? 1 : 0)
    gl.uniform3fv(this.pbrLoc.u_accent, theme.accent)

    gl.activeTexture(gl.TEXTURE5)
    gl.bindTexture(gl.TEXTURE_CUBE_MAP, envCube)

    const bindTexSlot = (slot: number, texIdx: number, fallback: WebGLTexture): number => {
      gl.activeTexture(gl.TEXTURE0 + slot)
      const valid = texIdx >= 0 && texIdx < this.gpuTextures.length
      gl.bindTexture(gl.TEXTURE_2D, valid ? this.gpuTextures[texIdx] : fallback)
      return valid ? 1 : 0
    }

    const drawSubMesh = (entry: DrawEntry, wirePass: boolean) => {
      const { gm, meshWorld, mvp, normalMat } = entry
      const m = gm.meta
      if (m.doubleSided || wirePass) gl.disable(gl.CULL_FACE)
      else gl.enable(gl.CULL_FACE)

      gl.uniformMatrix4fv(this.pbrLoc.u_mvp, false, mvp)
      gl.uniformMatrix4fv(this.pbrLoc.u_model, false, meshWorld)
      gl.uniformMatrix3fv(this.pbrLoc.u_normal_mat, false, normalMat)
      gl.uniform1i(this.pbrLoc.u_wire_pass, wirePass ? 1 : 0)
      gl.uniform1i(this.pbrLoc.u_selected, settings.selectedMeshIdx === gm.subMeshIndex ? 1 : 0)

      // Bind GPU skin palette texture (slot 6)
      gl.activeTexture(gl.TEXTURE6)
      if (gm.hasSkin && m.skinIndex >= 0 && m.skinIndex < this.gpuSkins.length) {
        gl.bindTexture(gl.TEXTURE_2D, this.gpuSkins[m.skinIndex].tex)
        gl.uniform1i(this.pbrLoc.u_has_skin, 1)
      } else {
        gl.bindTexture(gl.TEXTURE_2D, this.fallbackJointTex)
        gl.uniform1i(this.pbrLoc.u_has_skin, 0)
      }

      // Bind GPU morph target array texture (slot 7) & live/overridden blendshape weights
      gl.activeTexture(gl.TEXTURE7)
      if (gm.morphTex && gm.morphCount > 0) {
        gl.bindTexture(gl.TEXTURE_2D_ARRAY, gm.morphTex)
        const nodeAnimW = m.nodeIndex >= 0 ? animMorphWeights.get(m.nodeIndex) : undefined
        for (let k = 0; k < gm.morphCount; k++) {
          const tName = m.morphTargets[k]?.name
          const overrideW = tName !== undefined ? settings.morphWeightOverrides[tName] : undefined
          this.morphWeightUniformBuf[k] =
            overrideW !== undefined
              ? overrideW
              : nodeAnimW && k < nodeAnimW.length
                ? nodeAnimW[k]
                : (m.defaultMorphWeights[k] ?? 0)
        }
        gl.uniform1i(this.pbrLoc.u_morph_count, gm.morphCount)
        gl.uniform1i(this.pbrLoc.u_morph_tex_w, gm.morphTexWidth)
        gl.uniform1fv(this.pbrLoc.u_morph_weights, this.morphWeightUniformBuf)
      } else {
        gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.fallbackMorphTex)
        gl.uniform1i(this.pbrLoc.u_morph_count, 0)
        gl.uniform1i(this.pbrLoc.u_morph_tex_w, 0)
      }

      if (!wirePass) {
        const matOv = settings.materialOverrides[gm.subMeshIndex]
        gl.uniform3fv(this.pbrLoc.u_base_color, matOv?.color ?? m.color)
        gl.uniform1f(this.pbrLoc.u_alpha, m.alpha)
        gl.uniform1f(this.pbrLoc.u_roughness, matOv?.roughness ?? m.roughness)
        gl.uniform1f(this.pbrLoc.u_metallic, matOv?.metallic ?? m.metallic)
        gl.uniform3fv(this.pbrLoc.u_emissive, matOv?.emissive ?? m.emissive)
        gl.uniform1f(this.pbrLoc.u_normal_scale, m.normalScale)
        gl.uniform1f(this.pbrLoc.u_ao_strength, m.occlusionStrength)
        gl.uniform1i(this.pbrLoc.u_alpha_mode, m.alphaMode)
        gl.uniform1f(this.pbrLoc.u_alpha_cutoff, m.alphaCutoff)
        gl.uniform1i(this.pbrLoc.u_unlit, m.unlit ? 1 : 0)

        gl.uniform1f(this.pbrLoc.u_ior, m.ior)
        gl.uniform1f(this.pbrLoc.u_spec_intensity, m.specularIntensity)
        gl.uniform3fv(this.pbrLoc.u_spec_color, m.specularColor)
        gl.uniform1f(this.pbrLoc.u_clearcoat, matOv?.clearcoat ?? m.clearcoat)
        gl.uniform1f(this.pbrLoc.u_clearcoat_rough, m.clearcoatRoughness)
        gl.uniform1f(this.pbrLoc.u_transmission, m.transmission)
        gl.uniform1f(this.pbrLoc.u_thickness, m.thickness)
        gl.uniform3fv(this.pbrLoc.u_attenuation_color, m.attenuationColor)
        gl.uniform1f(this.pbrLoc.u_attenuation_dist, m.attenuationDistance)
        gl.uniform1f(this.pbrLoc.u_dispersion, m.dispersion)
        gl.uniform1f(this.pbrLoc.u_sheen, m.sheen)
        gl.uniform1f(this.pbrLoc.u_sheen_rough, m.sheenRoughness)
        gl.uniform3fv(this.pbrLoc.u_sheen_color, m.sheenColor)
        gl.uniform1f(this.pbrLoc.u_iridescence, m.iridescence)
        gl.uniform1f(this.pbrLoc.u_iridescence_ior, m.iridescenceIor)
        gl.uniform1f(this.pbrLoc.u_iridescence_thick, m.iridescenceThickness)
        gl.uniform1f(this.pbrLoc.u_anisotropy, m.anisotropy)
        gl.uniform1f(this.pbrLoc.u_anisotropy_rot, m.anisotropyRotation)

        gl.uniform1i(this.pbrLoc.u_has_base_tex, bindTexSlot(0, m.baseTexIdx, this.fallbackWhiteTex))
        gl.uniform1i(this.pbrLoc.u_has_norm_tex, bindTexSlot(1, m.normalTexIdx, this.fallbackNormalTex))
        gl.uniform1i(this.pbrLoc.u_has_mr_tex, bindTexSlot(2, m.mrTexIdx, this.fallbackWhiteTex))
        gl.uniform1i(this.pbrLoc.u_has_emissive_tex, bindTexSlot(3, m.emissiveTexIdx, this.fallbackWhiteTex))
        gl.uniform1i(this.pbrLoc.u_has_ao_tex, bindTexSlot(4, m.aoTexIdx, this.fallbackWhiteTex))
        gl.uniform1i(this.pbrLoc.u_has_vcolor, gm.hasVColor ? 1 : 0)
      }

      gl.bindVertexArray(gm.vao)
      if (wirePass) {
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gm.wireIdxBuf)
        gl.drawElements(gl.LINES, gm.wireIndexCount, gl.UNSIGNED_INT, 0)
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gm.idxBuf)
      } else {
        gl.drawElements(gl.TRIANGLES, gm.indexCount, gl.UNSIGNED_INT, 0)
      }
    }

    const isWireOnly = settings.shading === 'wireframe'
    const isWireOverlay = settings.shading === 'wire_overlay'

    if (isWireOnly) {
      gl.enable(gl.BLEND)
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA)
      gl.depthMask(true)
      for (const e of opaqueQueue) drawSubMesh(e, true)
      for (const e of blendQueue) drawSubMesh(e, true)
    } else {
      // Opaque pass (with optional polygonOffset when overlaying wireframe)
      gl.disable(gl.BLEND)
      gl.depthMask(true)
      if (isWireOverlay) {
        gl.enable(gl.POLYGON_OFFSET_FILL)
        gl.polygonOffset(1.0, 1.0)
      }
      for (const e of opaqueQueue) drawSubMesh(e, false)
      if (isWireOverlay) gl.disable(gl.POLYGON_OFFSET_FILL)

      // Transparent back-to-front pass (`depthMask(false)` prevents self-occlusion artifacts!)
      if (blendQueue.length > 0) {
        gl.enable(gl.BLEND)
        gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA)
        gl.depthMask(false)
        for (const e of blendQueue) drawSubMesh(e, false)
        gl.depthMask(true)
      }

      // Wireframe topology overlay pass
      if (isWireOverlay) {
        gl.enable(gl.BLEND)
        gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA)
        gl.depthMask(false)
        for (const e of opaqueQueue) drawSubMesh(e, true)
        for (const e of blendQueue) drawSubMesh(e, true)
        gl.depthMask(true)
      }
    }

    gl.bindVertexArray(null)
  }

  public pick(ndcX: number, ndcY: number, hiddenMeshes: ReadonlySet<number>): number | null {
    if (!this.model) return null
    const invVp = mat4Invert(this.lastViewProj)
    if (!invVp) return null
    return pickSubMeshByRay(
      this.model.subMeshes,
      this.lastWorldMats,
      this.modelBaseMat,
      invVp,
      ndcX,
      ndcY,
      hiddenMeshes,
    )
  }

  public capturePngDataUrl(): string {
    return this.canvas.toDataURL('image/png')
  }

  public dispose(): void {
    this.clearModelResources()
    const gl = this.gl
    for (const tex of this.envCubeCache.values()) gl.deleteTexture(tex)
    this.envCubeCache.clear()
    if (this.customEnvCube) {
      gl.deleteTexture(this.customEnvCube)
      this.customEnvCube = null
    }
    gl.deleteTexture(this.fallbackWhiteTex)
    gl.deleteTexture(this.fallbackNormalTex)
    gl.deleteTexture(this.fallbackJointTex)
    gl.deleteTexture(this.fallbackMorphTex)
    gl.deleteVertexArray(this.stageVao)
    gl.deleteBuffer(this.stageBuf)
    gl.deleteProgram(this.pbrProg)
    gl.deleteProgram(this.stageProg)
  }
}
