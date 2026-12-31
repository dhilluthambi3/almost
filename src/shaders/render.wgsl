struct TargetParticle {
    pos_breath: vec4<f32>,
    normal_curv: vec4<f32>,
    color_size: vec4<f32>,
};

struct SimParticle {
    pos_warmth: vec4<f32>,
    vel_phase: vec4<f32>,
    prev_pos: vec4<f32>,
};

struct RenderUniforms {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,      // xyz camera position, w = aspect ratio
    cam_right: vec4<f32>,    // xyz camera right, w = base pixel scale
    cam_up: vec4<f32>,       // xyz camera up, w = heart_pulse
    rim_cool: vec4<f32>,     // rgb cool twilight moonlight rim, w = brightness
    warm_ember: vec4<f32>,   // rgb body-heat warm ember, w = time
};

@group(0) @binding(0) var<uniform> r: RenderUniforms;
@group(0) @binding(1) var<storage, read> targets: array<TargetParticle>;
@group(0) @binding(2) var<storage, read> sims: array<SimParticle>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
) -> VsOut {
    let sp = sims[iid];
    let tp = targets[iid];

    // 6-vertex billboard quad
    var quad_uv = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let corner = quad_uv[vid];

    let world_p = sp.pos_warmth.xyz;
    let warmth = sp.pos_warmth.w;
    let ripple = sp.prev_pos.w;
    let normal = normalize(tp.normal_curv.xyz + vec3<f32>(0.0, 0.0, 1e-4));
    let landmark = tp.normal_curv.w;
    let base_col = tp.color_size.rgb;
    let base_size = tp.color_size.a;

    // View vector for Fresnel silhouette rim lighting & depth-of-field
    let to_cam = r.cam_pos.xyz - world_p;
    let dist = max(0.25, length(to_cam));
    let view_n = to_cam / dist;

    // Chiaroscuro lighting tuned for rich dark-ground marble-dust stardust (never blown out white!)
    let raw_ndotv = dot(normal, view_n);
    let ndotv = abs(raw_ndotv);
    let fresnel = pow(clamp(1.0 - ndotv, 0.0, 1.0), 2.4);

    let key_dir = normalize(vec3<f32>(0.48, 0.56, 0.68));
    let diffuse = clamp(dot(normal, key_dir) * 0.5 + 0.5, 0.0, 1.0);

    // Sculptural bronze/amber/twilight chiaroscuro
    var col = base_col * (0.26 + diffuse * 0.64);
    // Cool moonlight silhouette edge glow outlining shoulders, waist, hips & spine
    col += r.rim_cool.rgb * fresnel * 0.42;
    // Soft warm candlelight accent on fine landmarks (eyelids, lips, clavicles)
    col += r.warm_ember.rgb * landmark * 0.20;

    // Body-heat thermal bloom: deep rose-copper -> warm peach -> luminous candlelit gold
    let rose_heat = vec3<f32>(0.96, 0.36, 0.44);
    let gold_heat = vec3<f32>(1.0, 0.84, 0.66);
    let thermal = mix(rose_heat, gold_heat, smoothstep(0.18, 0.92, warmth));
    col = mix(col, thermal, clamp(warmth * 0.92, 0.0, 0.94));
    col *= 1.0 + warmth * 0.85 + ripple * 0.45;

    // Subtle shimmer on cardiac breath pulse
    let pulse_glow = r.cam_up.w * tp.pos_breath.w * (0.06 + warmth * 0.22);
    col += r.warm_ember.rgb * pulse_glow;

    // Fine jewel-like stardust radius + gentle 2.5mm outward lift so Veil stardust hovers crisply above skin!
    let size_world = r.cam_right.w * base_size * (0.85 + warmth * 0.65 + fresnel * 0.16 + ripple * 0.30);
    let lift_p = world_p + normal * (0.0028 + warmth * 0.003);
    let billboard_pos = lift_p
        + r.cam_right.xyz * (corner.x * size_world)
        + r.cam_up.xyz * (corner.y * size_world);

    let depth_fade = clamp(1.28 - dist * 0.22, 0.20, 1.0);
    // Strong front-surface visibility so back/front don't X-ray bleed through each other!
    let front_facing = smoothstep(-0.22, 0.24, raw_ndotv);
    let visibility = mix(0.09, 1.0, front_facing);
    let alpha = (0.28 + fresnel * 0.36 + warmth * 0.50 + landmark * 0.18) * depth_fade * visibility * r.rim_cool.w;

    var out: VsOut;
    out.clip_pos = r.view_proj * vec4<f32>(billboard_pos, 1.0);
    out.uv = corner;
    out.color = col;
    out.alpha = clamp(alpha, 0.015, 0.72);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.uv, in.uv);
    if (r2 > 1.0) {
        discard;
    }
    // Crisp stardust pinpoint core + delicate soft candlelight halo
    let core = exp(-r2 * 7.5);
    let halo = exp(-r2 * 2.4) * 0.22;
    let strength = (core + halo) * in.alpha;
    return vec4<f32>(in.color * strength, strength);
}
