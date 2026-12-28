struct FrameUniforms {
    view_proj: mat4x4<f32>,
    fixed_proj: mat4x4<f32>,
    eye_pos: vec4<f32>,
    light_dir: vec4<f32>,
};

struct VectorInstance {
    model: mat4x4<f32>,
    color: vec4<f32>,
    flags: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

struct MeshInstance {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    tint: vec4<f32>,
    params: vec4<f32>, // x = opacity, y = shaded (1.0 or 0.0)
};

@group(0) @binding(0)
var<uniform> frame: FrameUniforms;

@group(1) @binding(0)
var<storage, read> vec_instances: array<VectorInstance>;

@group(1) @binding(0)
var<storage, read> mesh_instances: array<MeshInstance>;

// ============================================================================
// Vector Mobject Shader (2D / 3D Bezier Tessellation)
// ============================================================================

struct VectorVertIn {
    @location(0) pos: vec3<f32>,
};

struct VectorVertOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_vector(
    in: VectorVertIn,
    @builtin(instance_index) inst_idx: u32,
) -> VectorVertOut {
    let inst = vec_instances[inst_idx];
    let world_pos = inst.model * vec4<f32>(in.pos, 1.0);
    var out: VectorVertOut;
    if ((inst.flags & 1u) != 0u) {
        out.clip_pos = frame.fixed_proj * world_pos;
    } else {
        out.clip_pos = frame.view_proj * world_pos;
    }
    out.color = inst.color;
    return out;
}

@fragment
fn fs_vector(in: VectorVertOut) -> @location(0) vec4<f32> {
    return in.color;
}

// ============================================================================
// 3D Surface / Mesh Shader
// ============================================================================

struct MeshVertIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct MeshVertOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) params: vec4<f32>,
    @location(4) tint: vec4<f32>,
};

@vertex
fn vs_mesh(
    in: MeshVertIn,
    @builtin(instance_index) inst_idx: u32,
) -> MeshVertOut {
    let inst = mesh_instances[inst_idx];
    let wp = inst.model * vec4<f32>(in.pos, 1.0);
    let wn = (inst.normal_mat * vec4<f32>(in.normal, 0.0)).xyz;
    var out: MeshVertOut;
    out.clip_pos = frame.view_proj * wp;
    out.world_pos = wp.xyz;
    out.world_normal = wn;
    out.color = in.color;
    out.params = inst.params;
    out.tint = inst.tint;
    return out;
}

@fragment
fn fs_mesh(
    in: MeshVertOut,
    @builtin(front_facing) front_facing: bool,
) -> @location(0) vec4<f32> {
    let alpha = in.color.a * in.params.x;
    if (in.params.y < 0.5) {
        return vec4<f32>(in.color.rgb, alpha);
    }

    var n = normalize(in.world_normal);
    if (!front_facing) {
        n = -n;
    }

    let l1 = normalize(frame.light_dir.xyz);
    let l2 = normalize(vec3<f32>(-0.5, -0.6, 0.4));
    let v = normalize(frame.eye_pos.xyz - in.world_pos);
    let h = normalize(l1 + v);

    let diff1 = max(dot(n, l1), 0.0);
    let diff2 = max(dot(n, l2), 0.0) * 0.35;
    let ambient = 0.24;
    let spec = pow(max(dot(n, h), 0.0), 36.0) * 0.32;
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.14;

    let lit = in.color.rgb * (ambient + diff1 * 0.85 + diff2) + vec3<f32>(spec + rim);
    return vec4<f32>(lit, alpha);
}

@fragment
fn fs_wire(in: MeshVertOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.tint.rgb, in.tint.a * in.params.x);
}
