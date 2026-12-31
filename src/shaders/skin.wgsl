struct SkinUniforms {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,       // xyz camera position, w = time
    albedo: vec4<f32>,        // rgb linear skin base, w = breath_level
    sss_color: vec4<f32>,     // rgb linear subsurface scattering tint, w = heart_pulse
    rim_cool: vec4<f32>,      // rgb blue-hour window key/rim light, w = veil_dim (1.0 in Skin, ~0.72 in Veil)
    warm_light: vec4<f32>,    // rgb warm candlelight key light, w = warmth_global
    touch_pos: vec4<f32>,     // xyz world touch point, w = active (1/0)
    touch_vel: vec4<f32>,     // xyz touch velocity, w = pressure (0..1)
    touch_extra: vec4<f32>,   // x = reach, y = linger_sec, z = texture_strength (0..1), w = pad
};

@group(0) @binding(0) var<uniform> u: SkinUniforms;

struct VsIn {
    @location(0) pos_breath: vec4<f32>,
    @location(1) normal_tag: vec4<f32>,
    @location(2) uv_extra: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tag: f32,
    @location(4) touch_heat: f32,
};

// Fast deterministic 3D value noise for realistic procedural skin pores, subtle freckles & dermis texture
fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let n000 = hash3(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash3(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash3(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash3(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash3(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash3(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash3(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash3(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, s.x);
    let nx10 = mix(n010, n110, s.x);
    let nx01 = mix(n001, n101, s.x);
    let nx11 = mix(n011, n111, s.x);
    let nxy0 = mix(nx00, nx10, s.y);
    let nxy1 = mix(nx01, nx11, s.y);
    return mix(nxy0, nxy1, s.z);
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var pos = v.pos_breath.xyz;
    let breath_w = v.pos_breath.w;
    var norm = normalize(v.normal_tag.xyz);
    let softness = v.uv_extra.w;

    // 1. Living breathing & subtle cardiac expansion across ribcage & collarbone
    let breath_disp = (u.albedo.w - 0.5) * 0.011 * breath_w;
    let heart_disp = u.sss_color.w * 0.0022 * breath_w * (0.35 + u.warm_light.w * 0.85);
    pos += norm * (breath_disp + heart_disp);

    // 2. Real-time tactile skin indentation, surrounding rim bulge & tangential drag (Page 4!)
    var heat = 0.0;
    let reach = max(0.06, u.touch_extra.x * 0.42);
    let diff = pos - u.touch_pos.xyz;
    let dist2 = dot(diff, diff);
    let r2 = reach * reach;

    if (u.touch_pos.w > 0.5 && dist2 < r2 * 6.0) {
        let rnorm = sqrt(dist2) / reach;
        let gauss = exp(-rnorm * rnorm * 1.45);
        // Volume-preserving rim lift around indentation (Page 4 "02 Settle")
        let rim = exp(-pow(rnorm - 1.35, 2.0) * 2.4) * 0.22;
        let pressure = u.touch_vel.w;
        let indent = (-gauss + rim) * pressure * (0.004 + softness * 0.0075);
        pos += norm * indent;

        // Tangential skin carry along stroke direction (Page 4 "03 Glide")
        let tvel = u.touch_vel.xyz;
        let tangent_vel = tvel - norm * dot(tvel, norm);
        let drag_len = min(length(tangent_vel), 1.4);
        if (drag_len > 0.001) {
            let drag_dir = tangent_vel / max(length(tangent_vel), 1e-4);
            pos += drag_dir * (gauss * 0.0065 * drag_len * (0.4 + softness * 0.6));
        }

        // Subtle local thermal flush right where hand touches
        heat = clamp(gauss * (0.45 + pressure * 0.55 + min(u.touch_extra.y * 0.25, 0.4)), 0.0, 1.0);
    }

    var out: VsOut;
    out.clip_pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.world_pos = pos;
    out.world_normal = norm;
    out.uv = v.uv_extra.xy;
    out.tag = v.normal_tag.w;
    out.touch_heat = heat;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let V = normalize(u.cam_pos.xyz - in.world_pos);
    var N = normalize(in.world_normal);

    // 1. Multi-octave realistic skin micro-texture (pores, fine dermis grain, organic tone variation)
    let tex_str = u.touch_extra.z;
    let p_macro = in.world_pos * 18.0;
    let p_mid = in.world_pos * 68.0;
    let p_pore = in.world_pos * 240.0;

    let macro_var = noise3(p_macro) - 0.5;
    let mid_var = noise3(p_mid) - 0.5;
    let pore_a = noise3(p_pore);
    let pore_x = noise3(p_pore + vec3<f32>(0.35, 0.0, 0.0)) - pore_a;
    let pore_y = noise3(p_pore + vec3<f32>(0.0, 0.35, 0.0)) - pore_a;
    let pore_z = noise3(p_pore + vec3<f32>(0.0, 0.0, 0.35)) - pore_a;

    // Perturb surface normal subtly for realistic skin pores & micro-relief
    if (in.tag < 0.5) {
        let bump = vec3<f32>(pore_x, pore_y, pore_z) * (0.28 * tex_str);
        N = normalize(N - bump);
    }

    // 2. Base skin coloration with organic warmth, blush, rose lips, and expressive eyes
    var base = u.albedo.rgb;
    var roughness = clamp(0.46 + (pore_a - 0.5) * 0.14 * tex_str - in.touch_heat * 0.12, 0.22, 0.72);

    if (in.tag > 0.5 && in.tag < 1.5) {
        // Expressive eye: soft natural sclera, warm dark hazel-brown iris & deep pupil
        let fwd_dot = clamp(dot(N, normalize(vec3<f32>(0.0, -0.02, 1.0))), 0.0, 1.0);
        let is_iris = smoothstep(0.84, 0.88, fwd_dot);
        let is_pupil = smoothstep(0.955, 0.975, fwd_dot);
        let sclera = vec3<f32>(0.62, 0.58, 0.56);
        let iris = vec3<f32>(0.085, 0.048, 0.032);
        base = mix(sclera, iris, is_iris);
        base = mix(base, vec3<f32>(0.008, 0.006, 0.008), is_pupil);
        roughness = 0.08;
    } else {
        // Subtle organic dermis tonal variation (warm melanin / subtle rose undertones)
        base *= (1.0 + macro_var * 0.11 * tex_str + mid_var * 0.055 * tex_str);

        // Soft warm rose blush along cheekbones, collarbone, & chest
        let blush_zone = exp(-pow((in.world_pos.y - 0.72) / 0.04, 2.0)) * 0.24
                       + exp(-pow((in.world_pos.y - 0.41) / 0.14, 2.0)) * 0.14;
        base = mix(base, base * vec3<f32>(1.20, 0.84, 0.82), clamp(blush_zone * tex_str, 0.0, 0.36));

        // Lips (tag >= 1.5): delicate natural warm rose-berry with soft satin sheen
        if (in.tag >= 1.5) {
            base = mix(base, vec3<f32>(0.34, 0.11, 0.13) + u.albedo.rgb * 0.32, 0.62);
            roughness = 0.26;
        }

        // Tactile body-heat thermal flush where hand touches or lingers
        let flush = clamp(in.touch_heat * 0.68, 0.0, 0.78);
        base = mix(base, base * vec3<f32>(1.30, 0.82, 0.76) + vec3<f32>(0.08, 0.025, 0.02), flush);
    }

    // 3. Dramatic Chiaroscuro Blue-Hour + Warm Candlelight Lighting with Pre-Integrated SSS
    let L_warm = normalize(vec3<f32>(0.68, 0.48, 0.56));  // Sculptural side-front candlelight key
    let L_cool = normalize(vec3<f32>(-0.84, 0.38, 0.22)); // Deep blue-hour window twilight rim
    let L_rim  = normalize(vec3<f32>(-0.35, 0.65, -0.78)); // Back rim separating silhouette

    let ndl_w = dot(N, L_warm);
    let ndl_c = dot(N, L_cool);
    let ndl_r = dot(N, L_rim);
    let ndv = clamp(dot(N, V), 0.0, 1.0);

    // Pre-integrated skin Subsurface Scattering: warm crimson-terracotta bleed along shadow terminator
    let wrap_w = clamp((ndl_w + 0.36) / 1.36, 0.0, 1.0);
    let sss_band_w = pow(clamp(1.0 - abs(ndl_w + 0.05), 0.0, 1.0), 2.8) * 0.62;
    let diff_w = base * wrap_w + u.sss_color.rgb * sss_band_w * 0.42;

    let wrap_c = clamp((ndl_c + 0.26) / 1.26, 0.0, 1.0);
    let diff_c = base * wrap_c;

    // Dual-lobe skin oil sheen & crisp wet cornea catchlight
    let H_w = normalize(L_warm + V);
    let H_c = normalize(L_cool + V);
    let spec_pow1 = mix(72.0, 14.0, roughness);
    let spec_pow2 = mix(220.0, 32.0, roughness);
    let fresnel = 0.032 + 0.968 * pow(1.0 - ndv, 4.4);

    let spec_w = (pow(max(dot(N, H_w), 0.0), spec_pow1) * 0.42 + pow(max(dot(N, H_w), 0.0), spec_pow2) * 0.32) * fresnel;
    let spec_c = pow(max(dot(N, H_c), 0.0), spec_pow1) * 0.34 * fresnel;

    // Grazing silhouette velvet peach-fuzz rim
    let peach_fuzz = pow(1.0 - ndv, 3.0) * (0.38 + max(ndl_r, 0.0) * 0.62);

    let warm_col = u.warm_light.rgb * 1.52;
    let cool_col = u.rim_cool.rgb * 0.72;
    let amb_col = mix(vec3<f32>(0.025, 0.018, 0.038), vec3<f32>(0.055, 0.038, 0.048), clamp(N.y * 0.5 + 0.5, 0.0, 1.0));

    var color = base * amb_col
              + diff_w * warm_col
              + diff_c * cool_col
              + warm_col * spec_w
              + cool_col * spec_c
              + mix(cool_col, warm_col, 0.40) * peach_fuzz * 0.48;

    // Soft ember glow directly under touch heat
    color += vec3<f32>(0.95, 0.42, 0.32) * (in.touch_heat * 0.14);

    // Subtle veil dimming when Hybrid Veil overlays luminous particles
    color *= u.rim_cool.w;

    // Filmic ACES-inspired tone mapping so highlights stay silky and rich (never chalky!)
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    color = clamp((color * (a * color + b)) / (color * (c * color + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));

    return vec4<f32>(color, 1.0);
}
