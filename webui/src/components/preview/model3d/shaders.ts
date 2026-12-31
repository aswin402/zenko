/**
 * WebGL2 GLSL ES 3.00 Physical PBR + Procedural PMREM IBL + Studio Stage Shaders.
 * Implements Cook-Torrance GGX, Fdez-Agüera multi-scattering, TBN normal mapping,
 * glTF 2.0 `KHR_materials_*` (clearcoat, transmission+volume+dispersion, sheen,
 * iridescence, anisotropy, specular, ior, unlit), 7 inspection modes, and
 * Khronos PBR Neutral / Troy Sobotka AgX / Narkowicz ACES tone mapping + IGN dithering.
 */

export const PBR_VERT_SHADER = `#version 300 es
precision highp float;
precision highp sampler2DArray;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_norm;
layout(location = 2) in vec4 a_tan;
layout(location = 3) in vec2 a_uv;
layout(location = 4) in vec3 a_color;
layout(location = 5) in vec4 a_joints;
layout(location = 6) in vec4 a_weights;

uniform mat4 u_mvp;
uniform mat4 u_model;
uniform mat3 u_normal_mat;
uniform mat4 u_view;

// GPU Skinning (RGBA32F 6xN joint palette: cols 0..3 = LBS mat4, col 4 = qReal, col 5 = qDual)
uniform sampler2D u_joint_tex;
uniform int u_has_skin;
uniform int u_skin_mode; // 0 = LBS, 1 = Dual-Quaternion

// GPU Morph Targets / Blendshapes (RGBA32F 2D array: slice 2*i = POS delta, 2*i+1 = NORM delta)
uniform sampler2DArray u_morph_tex;
uniform int u_morph_count;
uniform int u_morph_tex_w;
uniform float u_morph_weights[64];

out vec3 v_world_pos;
out vec3 v_world_norm;
out vec3 v_world_tan;
out float v_tan_sign;
out vec3 v_view_norm;
out vec2 v_uv;
out vec3 v_color;

mat4 fetchJointMat(int j) {
  return mat4(
    texelFetch(u_joint_tex, ivec2(0, j), 0),
    texelFetch(u_joint_tex, ivec2(1, j), 0),
    texelFetch(u_joint_tex, ivec2(2, j), 0),
    texelFetch(u_joint_tex, ivec2(3, j), 0)
  );
}

vec3 quatRotate(vec4 q, vec3 v) {
  vec3 t = 2.0 * cross(q.xyz, v);
  return v + q.w * t + cross(q.xyz, t);
}

void main() {
  vec3 pos = a_pos;
  vec3 nrm = a_norm;
  vec3 tanDir = a_tan.xyz;

  // 1. Evaluate Morph Targets BEFORE Skinning (glTF 2.0 spec)
  if (u_morph_count > 0 && u_morph_tex_w > 0) {
    int vid = gl_VertexID;
    int mx = vid % u_morph_tex_w;
    int my = vid / u_morph_tex_w;
    int mCap = min(u_morph_count, 64);
    for (int i = 0; i < 64; i++) {
      if (i >= mCap) break;
      float mw = u_morph_weights[i];
      if (abs(mw) > 1e-5) {
        pos += texelFetch(u_morph_tex, ivec3(mx, my, i * 2), 0).xyz * mw;
        nrm += texelFetch(u_morph_tex, ivec3(mx, my, i * 2 + 1), 0).xyz * mw;
      }
    }
    float nl = length(nrm);
    if (nl > 1e-6) nrm /= nl;
  }

  // 2. Evaluate GPU Skeletal Skinning (LBS or Dual-Quaternion)
  if (u_has_skin == 1) {
    ivec4 jIdx = ivec4(a_joints + vec4(0.5));
    vec4 w = a_weights;
    float wSum = w.x + w.y + w.z + w.w;
    if (wSum > 1e-5) {
      w /= wSum;
      if (u_skin_mode == 1) {
        // Dual-Quaternion Skinning with shortest-arc antipodal alignment
        vec4 qr0 = texelFetch(u_joint_tex, ivec2(4, jIdx.x), 0);
        vec4 qd0 = texelFetch(u_joint_tex, ivec2(5, jIdx.x), 0);
        vec4 qr1 = texelFetch(u_joint_tex, ivec2(4, jIdx.y), 0);
        vec4 qd1 = texelFetch(u_joint_tex, ivec2(5, jIdx.y), 0);
        vec4 qr2 = texelFetch(u_joint_tex, ivec2(4, jIdx.z), 0);
        vec4 qd2 = texelFetch(u_joint_tex, ivec2(5, jIdx.z), 0);
        vec4 qr3 = texelFetch(u_joint_tex, ivec2(4, jIdx.w), 0);
        vec4 qd3 = texelFetch(u_joint_tex, ivec2(5, jIdx.w), 0);

        float s1 = dot(qr0, qr1) < 0.0 ? -1.0 : 1.0;
        float s2 = dot(qr0, qr2) < 0.0 ? -1.0 : 1.0;
        float s3 = dot(qr0, qr3) < 0.0 ? -1.0 : 1.0;

        vec4 bReal = qr0 * w.x + qr1 * (w.y * s1) + qr2 * (w.z * s2) + qr3 * (w.w * s3);
        vec4 bDual = qd0 * w.x + qd1 * (w.y * s1) + qd2 * (w.z * s2) + qd3 * (w.w * s3);
        float invLen = 1.0 / max(length(bReal), 1e-6);
        bReal *= invLen;
        bDual *= invLen;

        vec3 dqTrans = 2.0 * (bReal.w * bDual.xyz - bDual.w * bReal.xyz + cross(bReal.xyz, bDual.xyz));
        pos = quatRotate(bReal, pos) + dqTrans;
        nrm = quatRotate(bReal, nrm);
        tanDir = quatRotate(bReal, tanDir);
      } else {
        // Linear Blend Skinning (LBS)
        mat4 skinMat =
          fetchJointMat(jIdx.x) * w.x +
          fetchJointMat(jIdx.y) * w.y +
          fetchJointMat(jIdx.z) * w.z +
          fetchJointMat(jIdx.w) * w.w;
        pos = (skinMat * vec4(pos, 1.0)).xyz;
        mat3 skin3 = mat3(skinMat);
        nrm = skin3 * nrm;
        tanDir = skin3 * tanDir;
      }
    }
  }

  vec4 wp = u_model * vec4(pos, 1.0);
  v_world_pos = wp.xyz;
  v_world_norm = normalize(u_normal_mat * nrm);
  v_world_tan = normalize(mat3(u_model) * tanDir);
  v_tan_sign = a_tan.w;
  v_view_norm = normalize(mat3(u_view) * v_world_norm);
  v_uv = a_uv;
  v_color = a_color;
  gl_Position = u_mvp * vec4(pos, 1.0);
}
`

export const PBR_FRAG_SHADER = `#version 300 es
precision highp float;

in vec3 v_world_pos;
in vec3 v_world_norm;
in vec3 v_world_tan;
in float v_tan_sign;
in vec3 v_view_norm;
in vec2 v_uv;
in vec3 v_color;

// Material core uniforms
uniform vec3 u_base_color;
uniform float u_alpha;
uniform float u_roughness;
uniform float u_metallic;
uniform vec3 u_emissive;
uniform float u_normal_scale;
uniform float u_ao_strength;
uniform int u_alpha_mode;
uniform float u_alpha_cutoff;
uniform int u_unlit;

// Physical extension uniforms (KHR_materials_*)
uniform float u_ior;
uniform float u_spec_intensity;
uniform vec3 u_spec_color;
uniform float u_clearcoat;
uniform float u_clearcoat_rough;
uniform float u_transmission;
uniform float u_thickness;
uniform vec3 u_attenuation_color;
uniform float u_attenuation_dist;
uniform float u_dispersion;
uniform float u_sheen;
uniform float u_sheen_rough;
uniform vec3 u_sheen_color;
uniform float u_iridescence;
uniform float u_iridescence_ior;
uniform float u_iridescence_thick;
uniform float u_anisotropy;
uniform float u_anisotropy_rot;

// Texture flags & samplers
uniform int u_has_base_tex;
uniform int u_has_norm_tex;
uniform int u_has_mr_tex;
uniform int u_has_emissive_tex;
uniform int u_has_ao_tex;
uniform int u_has_vcolor;

uniform sampler2D u_base_tex;
uniform sampler2D u_norm_tex;
uniform sampler2D u_mr_tex;
uniform sampler2D u_emissive_tex;
uniform sampler2D u_ao_tex;
uniform samplerCube u_env_cube;

// Lighting, inspection & theme uniforms
uniform vec3 u_cam_pos;
uniform vec3 u_key_dir;
uniform vec3 u_key_col;
uniform vec3 u_fill_dir;
uniform vec3 u_fill_col;
uniform vec3 u_rim_dir;
uniform vec3 u_rim_col;
uniform float u_ibl_intensity;
uniform float u_env_rot;
uniform float u_exposure;
uniform int u_shading_mode; // 0=pbr, 1=clay, 2=wire_overlay(base), 3=wire, 4=normals, 5=matcap, 6=uv_checker, 7=albedo, 8=roughness, 9=metallic, 10=ao
uniform int u_tone_mapper;  // 0=pbr_neutral, 1=agx, 2=aces
uniform int u_wire_pass;    // 1 when drawing wireframe edges
uniform int u_selected;     // 1 when this part is selected
uniform vec3 u_accent;

out vec4 fragColor;

const float PI = 3.14159265359;
const float RGBM_RANGE = 8.0;
const float PMREM_MAX_MIP = 4.0;

vec3 rotateY(vec3 v, float angle) {
  float c = cos(angle);
  float s = sin(angle);
  return vec3(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

vec3 sampleEnvLod(vec3 dir, float roughness) {
  vec3 rdir = rotateY(normalize(dir), u_env_rot);
  vec4 enc = textureLod(u_env_cube, rdir, clamp(roughness, 0.0, 1.0) * PMREM_MAX_MIP);
  return enc.rgb * (enc.a * RGBM_RANGE);
}

float dGgx(float ndh, float a) {
  float a2 = a * a;
  float d = (ndh * ndh) * (a2 - 1.0) + 1.0;
  return a2 / (PI * d * d + 1e-6);
}

float dGgxAniso(float ndh, float tdh, float bdh, float at, float ab) {
  float a2 = at * ab;
  vec3 v = vec3(ab * tdh, at * bdh, a2 * ndh);
  float v2 = dot(v, v);
  float w2 = a2 / max(v2, 1e-6);
  return a2 * w2 * w2 / PI;
}

float vSmithGgx(float ndv, float ndl, float a) {
  float a2 = a * a;
  float gv = ndl * sqrt(ndv * ndv * (1.0 - a2) + a2);
  float gl = ndv * sqrt(ndl * ndl * (1.0 - a2) + a2);
  return 0.5 / max(gv + gl, 1e-5);
}

float vKelemen(float ldh) {
  return 0.25 / max(ldh * ldh, 1e-4);
}

float dCharlie(float rough, float ndh) {
  float invR = 1.0 / max(rough * rough, 0.02);
  float cos2h = ndh * ndh;
  float sin2h = max(1.0 - cos2h, 0.0078125);
  return (2.0 + invR) * pow(sin2h, invR * 0.5) / (2.0 * PI);
}

vec3 fSchlick(float cosTheta, vec3 f0, float f90) {
  float p = pow(clamp(1.0 - cosTheta, 0.0, 1.0), 5.0);
  return f0 + (vec3(f90) - f0) * p;
}

// Karis (UE4 / Three.js) analytical split-sum BRDF LUT approximation
vec2 envBrdfApprox(float rough, float ndv) {
  vec4 c0 = vec4(-1.0, -0.0275, -0.572, 0.022);
  vec4 c1 = vec4(1.0, 0.0425, 1.04, -0.04);
  vec4 r = rough * c0 + c1;
  float a004 = min(r.x * r.x, exp2(-9.28 * ndv)) * r.x + r.y;
  return vec2(-1.04, 1.04) * a004 + r.zw;
}

// Belcour & Barla thin-film iridescence spectral approximation
vec3 evalIridescence(float cosTheta, float ior, float thicknessNm) {
  float sin2 = max(0.0, 1.0 - cosTheta * cosTheta);
  float cosT = sqrt(max(0.0, 1.0 - sin2 / (ior * ior)));
  float opd = 2.0 * ior * thicknessNm * cosT;
  vec3 phase = (2.0 * PI * opd) / vec3(650.0, 510.0, 475.0);
  return 0.5 + 0.5 * cos(phase);
}

vec3 evalDirectLight(
  vec3 L, vec3 lCol, vec3 N, vec3 V, vec3 T, vec3 B,
  vec3 diffuseColor, vec3 f0, float rough, float at, float ab,
  float ccFactor, float ccRough, float sheenFactor, float sheenRough, vec3 sheenCol
) {
  float ndl = max(dot(N, L), 0.0);
  if (ndl <= 1e-4) return vec3(0.0);
  float ndv = max(dot(N, V), 1e-4);
  vec3 H = normalize(V + L);
  float ndh = max(dot(N, H), 0.0);
  float vdh = max(dot(V, H), 0.0);

  float a = max(rough * rough, 0.0025);
  float D = u_anisotropy > 0.005
    ? dGgxAniso(ndh, dot(T, H), dot(B, H), at, ab)
    : dGgx(ndh, a);
  float Vis = vSmithGgx(ndv, ndl, a);
  vec3 F = fSchlick(vdh, f0, 1.0);

  vec3 spec = D * Vis * F;
  vec3 diff = (vec3(1.0) - F) * (diffuseColor / PI);
  vec3 base = (diff + spec) * ndl;

  if (sheenFactor > 0.001) {
    float ds = dCharlie(sheenRough, ndh);
    base += sheenCol * (ds * 0.25 * sheenFactor * ndl);
  }

  if (ccFactor > 0.001) {
    float ca = max(ccRough * ccRough, 0.0025);
    float Dc = dGgx(ndh, ca);
    float Vc = vKelemen(vdh);
    vec3 Fc = fSchlick(vdh, vec3(0.04), 1.0);
    base = base * (1.0 - ccFactor * Fc.r) + (Dc * Vc * Fc) * (ccFactor * ndl);
  }

  return base * lCol;
}

vec3 toneMapPbrNeutral(vec3 col) {
  const float startComp = 0.8 - 0.04;
  const float desat = 0.15;
  float x = min(col.r, min(col.g, col.b));
  float offset = x < 0.08 ? x - 6.25 * x * x : 0.04;
  col -= offset;
  float peak = max(col.r, max(col.g, col.b));
  if (peak < startComp) return max(col, vec3(0.0));
  const float d = 1.0 - startComp;
  float newPeak = 1.0 - d * d / (peak + d - startComp);
  col *= newPeak / peak;
  float g = 1.0 - 1.0 / (desat * (peak - newPeak) + 1.0);
  return max(mix(col, vec3(newPeak), g), vec3(0.0));
}

vec3 agxDefaultContrastApprox(vec3 x) {
  vec3 x2 = x * x;
  vec3 x4 = x2 * x2;
  return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

vec3 toneMapAgx(vec3 col) {
  const mat3 agxInset = mat3(
    0.842479062253094, 0.0423282422610123, 0.0423756549057051,
    0.0784335999999992, 0.878468636469772, 0.0784336,
    0.0792237451477643, 0.0791661274605434, 0.879142973793104
  );
  const mat3 agxOutset = mat3(
    1.19687900512017, -0.0528968517574562, -0.0529716355144438,
    -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
    -0.0990297440797205, -0.0989611768448433, 1.15107367264116
  );
  vec3 val = agxInset * max(col, vec3(1e-6));
  val = clamp(log2(val), -12.47393, 4.026069);
  val = (val + 12.47393) / (4.026069 + 12.47393);
  val = agxDefaultContrastApprox(val);
  val = agxOutset * val;
  return clamp(val, 0.0, 1.0);
}

vec3 toneMapAces(vec3 x) {
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

vec3 linearToSrgb(vec3 c) {
  return pow(max(c, vec3(0.0)), vec3(1.0 / 2.2));
}

float ignDither(vec2 p) {
  return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))) - 0.5;
}

void main() {
  if (u_wire_pass == 1) {
    vec3 wireCol = u_selected == 1 ? mix(u_accent, vec3(1.0), 0.25) : u_accent;
    float wireAlpha = u_shading_mode == 3 ? 0.92 : 0.42;
    fragColor = vec4(wireCol, wireAlpha);
    return;
  }

  vec3 N = normalize(v_world_norm);
  if (!gl_FrontFacing) N = -N;

  // Tangent-space frame (T, B, N)
  vec3 T = normalize(v_world_tan - N * dot(N, v_world_tan));
  vec3 B = normalize(cross(N, T)) * (v_tan_sign < 0.0 ? -1.0 : 1.0);

  if (u_has_norm_tex == 1) {
    vec3 tsN = texture(u_norm_tex, v_uv).xyz * 2.0 - 1.0;
    tsN.xy *= u_normal_scale;
    N = normalize(mat3(T, B, N) * normalize(tsN));
    T = normalize(T - N * dot(N, T));
    B = normalize(cross(N, T)) * (v_tan_sign < 0.0 ? -1.0 : 1.0);
  }

  vec3 V = normalize(u_cam_pos - v_world_pos);
  float ndv = max(dot(N, V), 1e-4);

  // Sample textures & vertex color
  vec4 baseSample = u_has_base_tex == 1 ? texture(u_base_tex, v_uv) : vec4(1.0);
  vec3 albedo = u_base_color * baseSample.rgb * (u_has_vcolor == 1 ? v_color : vec3(1.0));
  float alpha = clamp(u_alpha * baseSample.a, 0.0, 1.0);

  if (u_alpha_mode == 1 && alpha < u_alpha_cutoff) discard;

  float rough = u_roughness;
  float metal = u_metallic;
  if (u_has_mr_tex == 1) {
    vec4 mr = texture(u_mr_tex, v_uv);
    rough *= mr.g;
    metal *= mr.b;
  }
  rough = clamp(rough, 0.04, 1.0);
  metal = clamp(metal, 0.0, 1.0);

  float ao = 1.0;
  if (u_has_ao_tex == 1) {
    ao = mix(1.0, texture(u_ao_tex, v_uv).r, u_ao_strength);
  }

  vec3 emissive = u_emissive;
  if (u_has_emissive_tex == 1) {
    emissive *= texture(u_emissive_tex, v_uv).rgb;
  }

  // Diagnostic & PBR Channel Solo Modes
  if (u_shading_mode == 7) {
    vec3 srgb = linearToSrgb(clamp(albedo, vec3(0.0), vec3(1.0)));
    if (u_selected == 1) srgb = mix(srgb, u_accent, pow(1.0 - ndv, 2.5) * 0.55);
    fragColor = vec4(srgb, u_alpha_mode == 2 ? alpha : 1.0);
    return;
  }

  if (u_shading_mode == 8) {
    vec3 col = vec3(rough);
    if (u_selected == 1) col = mix(col, u_accent, pow(1.0 - ndv, 2.5) * 0.55);
    fragColor = vec4(col, 1.0);
    return;
  }

  if (u_shading_mode == 9) {
    vec3 col = vec3(metal);
    if (u_selected == 1) col = mix(col, u_accent, pow(1.0 - ndv, 2.5) * 0.55);
    fragColor = vec4(col, 1.0);
    return;
  }

  if (u_shading_mode == 10) {
    vec3 col = vec3(ao);
    if (u_selected == 1) col = mix(col, u_accent, pow(1.0 - ndv, 2.5) * 0.55);
    fragColor = vec4(col, 1.0);
    return;
  }

  if (u_shading_mode == 4) {
    vec3 nCol = N * 0.5 + 0.5;
    if (u_selected == 1) nCol = mix(nCol, u_accent, pow(1.0 - ndv, 2.5) * 0.55);
    fragColor = vec4(nCol, 1.0);
    return;
  }

  if (u_shading_mode == 5) {
    vec3 vn = normalize(v_view_norm);
    if (!gl_FrontFacing) vn = -vn;
    vec2 mc = vn.xy * 0.5 + 0.5;
    float r = length(vn.xy);
    float specHi = pow(max(0.0, 1.0 - length(vn.xy - vec2(-0.28, 0.34)) * 1.45), 5.0);
    float rim = pow(clamp(r, 0.0, 1.0), 3.0);
    vec3 baseClay = mix(vec3(0.24, 0.25, 0.28), vec3(0.76, 0.74, 0.72), clamp(vn.z * 0.65 + mc.y * 0.4, 0.0, 1.0));
    vec3 matcap = baseClay + vec3(0.55, 0.52, 0.5) * specHi + u_accent * (rim * 0.16);
    if (u_selected == 1) matcap = mix(matcap, u_accent, pow(1.0 - ndv, 2.5) * 0.55);
    fragColor = vec4(clamp(matcap, 0.0, 1.0), 1.0);
    return;
  }

  if (u_shading_mode == 6) {
    vec2 grid = floor(v_uv * 8.0);
    float chk = mod(grid.x + grid.y, 2.0);
    vec3 uvGrad = vec3(fract(v_uv.x), fract(v_uv.y), 0.25);
    vec3 col = mix(vec3(0.14, 0.14, 0.16), mix(vec3(0.84, 0.84, 0.86), uvGrad, 0.35), chk);
    col *= (0.45 + 0.55 * max(dot(N, normalize(u_key_dir)), 0.0));
    if (u_selected == 1) col = mix(col, u_accent, pow(1.0 - ndv, 2.5) * 0.55);
    fragColor = vec4(col, 1.0);
    return;
  }

  if (u_shading_mode == 1) {
    vec3 clay = vec3(0.68, 0.66, 0.63);
    float kDiff = max(dot(N, normalize(u_key_dir)), 0.0);
    float fDiff = max(dot(N, normalize(u_fill_dir)), 0.0);
    float rDiff = pow(1.0 - ndv, 3.0);
    vec3 hdr = clay * (0.22 + kDiff * 0.82 + fDiff * 0.28) + vec3(0.22) * rDiff;
    vec3 srgb = linearToSrgb(toneMapPbrNeutral(hdr * u_exposure));
    if (u_selected == 1) srgb = mix(srgb, u_accent, pow(1.0 - ndv, 2.2) * 0.6);
    fragColor = vec4(srgb, 1.0);
    return;
  }

  // Unlit material shortcut
  if (u_unlit == 1) {
    vec3 srgb = linearToSrgb(toneMapPbrNeutral(albedo * u_exposure));
    fragColor = vec4(srgb, u_alpha_mode == 2 ? alpha : 1.0);
    return;
  }

  // Physical PBR Setup (Dielectric IOR + KHR_materials_specular + Iridescence + Anisotropy)
  float iorF0 = pow((u_ior - 1.0) / (u_ior + 1.0), 2.0);
  vec3 dielectricF0 = min(vec3(1.0), vec3(iorF0) * u_spec_color) * u_spec_intensity;
  vec3 f0 = mix(dielectricF0, albedo, metal);

  if (u_iridescence > 0.001) {
    vec3 irid = evalIridescence(ndv, u_iridescence_ior, u_iridescence_thick);
    f0 = mix(f0, irid, u_iridescence * (0.35 + 0.65 * (1.0 - ndv)));
  }

  vec3 diffuseColor = albedo * (1.0 - metal) * (1.0 - u_transmission);

  // Rotate tangent frame for anisotropy
  float ca = cos(u_anisotropy_rot);
  float sa = sin(u_anisotropy_rot);
  vec3 anisoT = normalize(T * ca + B * sa);
  vec3 anisoB = normalize(cross(N, anisoT));
  float aIso = max(rough * rough, 0.0025);
  float at = mix(aIso, 1.0, u_anisotropy * u_anisotropy);
  float ab = max(aIso * (1.0 - u_anisotropy * 0.85), 0.0025);

  // Direct Studio Lights (Key + Fill + Rim)
  vec3 Lo = vec3(0.0);
  Lo += evalDirectLight(normalize(u_key_dir), u_key_col, N, V, anisoT, anisoB, diffuseColor, f0, rough, at, ab, u_clearcoat, u_clearcoat_rough, u_sheen, u_sheen_rough, u_sheen_color);
  Lo += evalDirectLight(normalize(u_fill_dir), u_fill_col, N, V, anisoT, anisoB, diffuseColor, f0, rough, at, ab, u_clearcoat, u_clearcoat_rough, u_sheen, u_sheen_rough, u_sheen_color);
  Lo += evalDirectLight(normalize(u_rim_dir), u_rim_col, N, V, anisoT, anisoB, diffuseColor, f0, rough, at, ab, u_clearcoat, u_clearcoat_rough, u_sheen, u_sheen_rough, u_sheen_color);

  // Procedural PMREM Cubemap IBL with Fdez-Agüera Multi-Scattering Energy Compensation
  vec2 dfg = envBrdfApprox(rough, ndv);
  vec3 FssEss = f0 * dfg.x + dfg.y;
  float Ess = dfg.x + dfg.y;
  float Ems = max(0.0, 1.0 - Ess);
  vec3 Favg = f0 + (vec3(1.0) - f0) / 21.0;
  vec3 Fms = FssEss * Favg / max(vec3(1e-4), vec3(1.0) - Favg * Ems);

  // Bend reflection direction slightly along anisotropic tangent when anisotropy > 0
  vec3 bentN = N;
  if (u_anisotropy > 0.005) {
    vec3 anisoDir = cross(anisoB, V);
    vec3 anisoN = cross(anisoDir, anisoB);
    bentN = normalize(mix(N, anisoN, u_anisotropy * clamp(rough * 2.5, 0.0, 1.0) * 0.5));
  }
  vec3 R = reflect(-V, bentN);
  vec3 specIbl = sampleEnvLod(R, rough);
  vec3 diffIbl = sampleEnvLod(N, 1.0);

  vec3 iblColor = (FssEss + Fms * Ems) * specIbl + (vec3(1.0) - FssEss - Fms * Ems) * diffuseColor * diffIbl;

  // KHR_materials_transmission + volume Beer-Lambert attenuation + chromatic dispersion
  if (u_transmission > 0.001) {
    float eta = 1.0 / max(u_ior, 1.01);
    vec3 refrDir = refract(-V, N, eta);
    if (length(refrDir) < 0.001) refrDir = R;
    vec3 refrCol;
    if (u_dispersion > 0.001) {
      float spread = u_dispersion * 0.035;
      vec3 rDir = refract(-V, N, 1.0 / max(u_ior - spread, 1.01));
      vec3 bDir = refract(-V, N, 1.0 / (u_ior + spread));
      float rCh = sampleEnvLod(length(rDir) > 0.001 ? rDir : refrDir, rough * 0.75).r;
      float gCh = sampleEnvLod(refrDir, rough * 0.75).g;
      float bCh = sampleEnvLod(length(bDir) > 0.001 ? bDir : refrDir, rough * 0.75).b;
      refrCol = vec3(rCh, gCh, bCh);
    } else {
      refrCol = sampleEnvLod(refrDir, rough * 0.75);
    }
    vec3 volTint = u_thickness > 0.001
      ? pow(max(u_attenuation_color, vec3(0.01)), vec3(u_thickness / max(u_attenuation_dist, 0.01)))
      : vec3(1.0);
    iblColor += refrCol * albedo * volTint * u_transmission * (1.0 - metal) * (vec3(1.0) - FssEss);
  }

  // Clearcoat IBL with physical base attenuation
  if (u_clearcoat > 0.001) {
    vec3 ccIbl = sampleEnvLod(reflect(-V, N), u_clearcoat_rough);
    vec3 Fc = fSchlick(ndv, vec3(0.04), 1.0);
    iblColor = iblColor * (1.0 - u_clearcoat * Fc.r) + ccIbl * Fc * u_clearcoat;
  }

  // Sheen IBL grazing wrap
  if (u_sheen > 0.001) {
    iblColor += u_sheen_color * diffIbl * pow(1.0 - ndv, 2.5) * u_sheen * 0.45;
  }

  vec3 hdr = Lo + iblColor * (u_ibl_intensity * ao) + emissive;
  hdr *= u_exposure;

  // Industry-standard tone mapping
  vec3 mapped = u_tone_mapper == 1
    ? toneMapAgx(hdr)
    : (u_tone_mapper == 2 ? toneMapAces(hdr) : toneMapPbrNeutral(hdr));

  vec3 srgb = linearToSrgb(mapped);
  // IGN 8-bit dithering to eliminate banding on matte dark gradients
  srgb = clamp(srgb + ignDither(gl_FragCoord.xy) / 255.0, 0.0, 1.0);

  if (u_selected == 1) {
    float selRim = pow(1.0 - ndv, 2.2);
    srgb = mix(srgb, u_accent, clamp(0.14 + selRim * 0.65, 0.0, 0.85));
  }

  float outAlpha = u_alpha_mode == 2 ? alpha : (u_transmission > 0.05 ? mix(1.0, 0.96, u_transmission) : 1.0);
  fragColor = vec4(srgb, outAlpha);
}
`

export const STAGE_VERT_SHADER = `#version 300 es
precision highp float;

layout(location = 0) in vec2 a_quad;

uniform mat4 u_view_proj;
uniform float u_floor_y;
uniform float u_stage_radius;

out vec3 v_world_pos;

void main() {
  vec3 wp = vec3(a_quad.x * u_stage_radius, u_floor_y, a_quad.y * u_stage_radius);
  v_world_pos = wp;
  gl_Position = u_view_proj * vec4(wp, 1.0);
}
`

export const STAGE_FRAG_SHADER = `#version 300 es
precision highp float;

in vec3 v_world_pos;

uniform vec3 u_grid_col;
uniform vec3 u_accent;
uniform vec2 u_shadow_half; // model footprint half-extents (x, z)
uniform float u_stage_radius;
uniform int u_show_grid;
uniform int u_show_shadow;

out vec4 fragColor;

float gridLine(vec2 coord, float scale) {
  vec2 p = coord / scale;
  vec2 g = abs(fract(p - 0.5) - 0.5) / max(fwidth(p), vec2(1e-4));
  float line = min(g.x, g.y);
  return 1.0 - min(line, 1.0);
}

void main() {
  float dist = length(v_world_pos.xz);
  float fade = smoothstep(u_stage_radius, u_stage_radius * 0.22, dist);
  if (fade <= 0.002) discard;

  vec3 col = vec3(0.0);
  float alpha = 0.0;

  if (u_show_shadow == 1) {
    vec2 normFoot = v_world_pos.xz / max(u_shadow_half * 1.42, vec2(0.35));
    float d2 = dot(normFoot, normFoot);
    float innerShadow = exp(-d2 * 2.15) * 0.52;
    float outerPenumbra = exp(-d2 * 0.62) * 0.24;
    float sAlpha = clamp((innerShadow + outerPenumbra) * fade, 0.0, 0.62);
    col = vec3(0.0);
    alpha = sAlpha;
  }

  if (u_show_grid == 1) {
    float minor = gridLine(v_world_pos.xz, 0.25) * 0.14;
    float major = gridLine(v_world_pos.xz, 1.0) * 0.28;
    float axisX = (1.0 - min(abs(v_world_pos.z) / max(fwidth(v_world_pos.z), 1e-4), 1.0)) * 0.42;
    float axisZ = (1.0 - min(abs(v_world_pos.x) / max(fwidth(v_world_pos.x), 1e-4), 1.0)) * 0.30;

    float lineMask = max(max(minor, major), max(axisX, axisZ)) * fade;
    vec3 lineCol = axisX > major ? u_accent : u_grid_col;
    col = mix(col, lineCol, clamp(lineMask / max(alpha + lineMask, 1e-4), 0.0, 1.0));
    alpha = clamp(alpha + lineMask * (1.0 - alpha), 0.0, 0.85);
  }

  if (alpha <= 0.003) discard;
  fragColor = vec4(col, alpha);
}
`
