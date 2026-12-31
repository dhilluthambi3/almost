struct SkinUniforms {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,       // xyz camera position, w = time
    light_dir: vec4<f32>,     // xyz normalized key-light direction (toward light), w = shadow_softness
    albedo: vec4<f32>,        // rgb linear skin base, w = breath_level
    sss_color: vec4<f32>,     // rgb linear subsurface scattering tint, w = heart_pulse
    rim_cool: vec4<f32>,      // rgb blue-hour window key/rim light, w = veil_dim (1.0 in Skin, ~0.76 in Veil)
    warm_light: vec4<f32>,    // rgb warm candlelight key light, w = warmth_global
    touch_pos: vec4<f32>,     // xyz world touch point, w = active (1/0)
    touch_vel: vec4<f32>,     // xyz touch velocity, w = pressure (0..1)
    touch_extra: vec4<f32>,   // x = reach, y = skin_finish_sheen (-0.35 matte .. 0.85 oil), z = texture_strength (0..1), w = thermal_enabled (1/0)
};

@group(0) @binding(0) var<uniform> u: SkinUniforms;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_samp: sampler_comparison;
@group(0) @binding(3) var<storage, read> thermal_buf: array<vec4<f32>>;

struct VsIn {
    @location(0) pos_breath: vec4<f32>,   // xyz position, w = breath weight
    @location(1) normal_tag: vec4<f32>,   // xyz smooth normal, w = part tag (0=body, 1=eye, 2=upper_eyelashes)
    @location(2) uv_ao_cav: vec4<f32>,    // xy = UV, z = baked hemispherical AO (0..1), w = signed cavity (-1..1)
    @location(3) detail_masks: vec4<f32>, // x = lip, y = areola, z = brow_lash, w = nail
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv_ao_cav: vec4<f32>,
    @location(3) detail_masks: vec4<f32>,
    @location(4) @interpolate(flat) part_tag: u32,
    @location(5) light_clip: vec4<f32>,
    @location(6) instant_heat: f32,
};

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

/// Bilinear lookup into the 512x512 persistent UV body-heat & sheen memory buffer.
fn sample_thermal_uv(uv: vec2<f32>) -> vec3<f32> {
    if (u.touch_extra.w < 0.5) {
        return vec3<f32>(0.0);
    }
    let sz = 512.0;
    let tc = clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999)) * (sz - 1.0);
    let i0 = vec2<u32>(floor(tc));
    let i1 = min(i0 + vec2<u32>(1u), vec2<u32>(511u));
    let f = fract(tc);

    let c00 = thermal_buf[i0.y * 512u + i0.x].xyz;
    let c10 = thermal_buf[i0.y * 512u + i1.x].xyz;
    let c01 = thermal_buf[i1.y * 512u + i0.x].xyz;
    let c11 = thermal_buf[i1.y * 512u + i1.x].xyz;
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
}

/// 9-tap Poisson-disk PCF soft shadow lookup from the 2048x2048 key-light shadow map.
fn sample_shadow_pcf(light_clip: vec4<f32>, ndl: f32) -> f32 {
    let ndc = light_clip.xyz / max(light_clip.w, 1e-5);
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, -ndc.y * 0.5 + 0.5);
    if (uv.x < 0.01 || uv.x > 0.99 || uv.y < 0.01 || uv.y > 0.99 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }

    let bias = max(0.0024 * (1.0 - ndl), 0.00095);
    let depth = ndc.z - bias;
    let spread = (2.1 + u.light_dir.w * 2.6) / 2048.0;

    var taps = array<vec2<f32>, 9>(
        vec2<f32>( 0.000,  0.000),
        vec2<f32>(-0.942, -0.399),
        vec2<f32>( 0.945, -0.768),
        vec2<f32>(-0.094, -0.929),
        vec2<f32>( 0.344,  0.293),
        vec2<f32>(-0.915,  0.457),
        vec2<f32>(-0.815, -0.879),
        vec2<f32>( 0.974,  0.756),
        vec2<f32>( 0.443, -0.975),
    );

    var sum = 0.0;
    for (var i = 0; i < 9; i++) {
        sum += textureSampleCompare(shadow_tex, shadow_samp, uv + taps[i] * spread, depth);
    }
    return sum / 9.0;
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var pos = v.pos_breath.xyz;
    let breath_w = v.pos_breath.w;
    let norm = normalize(v.normal_tag.xyz);

    // 1. Living breathing & subtle cardiac expansion across ribcage & collarbone
    let breath_disp = (u.albedo.w - 0.5) * 0.011 * breath_w;
    let heart_disp = u.sss_color.w * 0.0022 * breath_w * (0.35 + u.warm_light.w * 0.85);
    pos += norm * (breath_disp + heart_disp);

    // 2. Real-time tactile skin indentation, volume-preserving rim lift & tangential drag
    var instant_heat = 0.0;
    if (u.touch_pos.w > 0.5) {
        let reach = max(0.05, u.touch_extra.x * 0.40);
        let diff = pos - u.touch_pos.xyz;
        let dist2 = dot(diff, diff);
        let r2 = reach * reach;
        if (dist2 < r2 * 5.5) {
            let rnorm = sqrt(dist2) / reach;
            let gauss = exp(-rnorm * rnorm * 1.45);
            let rim = exp(-pow(rnorm - 1.35, 2.0) * 2.4) * 0.22;
            let pressure = u.touch_vel.w;
            pos += norm * ((-gauss + rim) * pressure * 0.0085);

            // Tangential elastic skin drag along stroke direction
            let tvel = u.touch_vel.xyz;
            let tangent_vel = tvel - norm * dot(tvel, norm);
            let drag_len = min(length(tangent_vel), 1.4);
            if (drag_len > 0.001) {
                let drag_dir = tangent_vel / max(length(tangent_vel), 1e-4);
                pos += drag_dir * (gauss * 0.006 * drag_len);
            }
            instant_heat = clamp(gauss * (0.45 + pressure * 0.55), 0.0, 1.0);
        }
    }

    var out: VsOut;
    out.clip_pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.world_pos = pos;
    out.world_normal = norm;
    out.uv_ao_cav = v.uv_ao_cav;
    out.detail_masks = v.detail_masks;
    out.part_tag = u32(v.normal_tag.w + 0.5);
    out.instant_heat = instant_heat;
    // Smooth normal offset eliminates grazing shadow acne across cheeks and curves
    out.light_clip = u.light_view_proj * vec4<f32>(pos + norm * 0.0034, 1.0);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let V = normalize(u.cam_pos.xyz - in.world_pos);
    var N = normalize(in.world_normal);

    let uv = in.uv_ao_cav.xy;
    let baked_ao = clamp(in.uv_ao_cav.z, 0.16, 1.0);
    let cavity = clamp(in.uv_ao_cav.w, -1.0, 1.0);

    let lip_mask = in.detail_masks.x;
    let areola_mask = in.detail_masks.y;
    let brow_lash = in.detail_masks.z;
    let nail_mask = in.detail_masks.w;
    let tag = in.part_tag;

    // Persistent UV body-heat, moisture sheen & goosebump shimmer!
    let mem = sample_thermal_uv(uv);
    let total_heat = clamp(max(in.instant_heat * 0.85, mem.x), 0.0, 1.0);
    let finish_sheen = u.touch_extra.y; // -0.35 Matte, 0.0 Natural, 0.85 Dewy Oil
    let moist_sheen = clamp(mem.y + max(finish_sheen, 0.0) * 0.65, 0.0, 1.35);
    let goosebump = clamp(mem.z, 0.0, 1.0);

    // 1. Silky Multi-Scale Procedural Micro-Skin Relief (fine pores, subtle lip creases, goosebumps)
    let tex_str = u.touch_extra.z;
    let p_macro = in.world_pos * 13.0;
    let p_mid   = in.world_pos * 48.0;
    let p_pore  = in.world_pos * 340.0;
    let p_fine  = in.world_pos * 680.0;

    let macro_var = noise3(p_macro) - 0.5;
    let mid_var   = noise3(p_mid) - 0.5;
    let pore_a    = noise3(p_pore);
    let fine_a    = noise3(p_fine);

    // Subtle goosebump micro-nodules when shivering under slow touch
    let gb_cell = pow(noise3(in.world_pos * 175.0), 3.0) * goosebump;

    if (tag == 0u) {
        let eps = 0.28;
        let px = (noise3(p_pore + vec3<f32>(eps, 0.0, 0.0)) - pore_a)
               + (noise3(p_fine + vec3<f32>(eps, 0.0, 0.0)) - fine_a) * 0.40;
        let py = (noise3(p_pore + vec3<f32>(0.0, eps, 0.0)) - pore_a)
               + (noise3(p_fine + vec3<f32>(0.0, eps, 0.0)) - fine_a) * 0.40;
        let pz = (noise3(p_pore + vec3<f32>(0.0, 0.0, eps)) - pore_a)
               + (noise3(p_fine + vec3<f32>(0.0, 0.0, eps)) - fine_a) * 0.40;

        // Delicate vertical lip micro-creases on lips
        let lip_grain = sin(in.world_pos.x * 1100.0 + mid_var * 3.5) * lip_mask * 0.085;
        // Silky fine epidermis (zero bumpy orange-peel under grazing light!)
        let bump_amp = (0.105 + areola_mask * 0.14 + goosebump * 0.30) * tex_str * (1.0 - nail_mask * 0.88);
        let bump = (vec3<f32>(px + lip_grain, py, pz) + vec3<f32>(gb_cell * 0.22)) * bump_amp;
        N = normalize(N - bump);
    }

    // 2. Photorealistic Anatomical Pigmentation & Micro-Details
    var base = u.albedo.rgb;
    let rough_finish_bias = -finish_sheen * 0.18;
    var roughness = clamp(
        0.43 + rough_finish_bias + (pore_a - 0.5) * 0.09 * tex_str - moist_sheen * 0.14 - total_heat * 0.07 + goosebump * 0.05,
        0.13,
        0.78
    );
    var sss_weight = 1.0;

    if (tag == 2u) {
        // Upper Eyelashes (MakeHuman lash geometry): deep velvety espresso-black
        base = vec3<f32>(0.016, 0.011, 0.011);
        roughness = 0.44;
        sss_weight = 0.04;
    } else if (tag == 1u) {
        // Expressive Realistic Eye: moist warm sclera, radial-fiber hazel-amber iris, limbal ring, deep pupil
        let fwd_dot = clamp(dot(N, normalize(vec3<f32>(0.0, -0.02, 1.0))), 0.0, 1.0);
        let iris_r = smoothstep(0.840, 0.868, fwd_dot);
        let limbal = smoothstep(0.840, 0.866, fwd_dot) * (1.0 - smoothstep(0.878, 0.908, fwd_dot));
        let collarette = smoothstep(0.915, 0.942, fwd_dot) * (1.0 - smoothstep(0.950, 0.966, fwd_dot));
        let pupil = smoothstep(0.958, 0.974, fwd_dot);

        let ang = atan2(N.y, N.x);
        let radial_str = noise3(vec3<f32>(cos(ang) * 14.0, sin(ang) * 14.0, fwd_dot * 28.0));
        let sclera_ao = mix(0.68, 1.0, baked_ao);
        let sclera = mix(vec3<f32>(0.56, 0.44, 0.42), vec3<f32>(0.74, 0.70, 0.67), smoothstep(0.55, 0.82, fwd_dot)) * sclera_ao;
        var iris_col = mix(vec3<f32>(0.042, 0.022, 0.012), vec3<f32>(0.20, 0.105, 0.045), radial_str);
        iris_col = mix(iris_col, vec3<f32>(0.28, 0.15, 0.055), collarette * 0.65);
        base = mix(sclera, iris_col, iris_r);
        base = mix(base, vec3<f32>(0.015, 0.010, 0.009), limbal * 0.85);
        base = mix(base, vec3<f32>(0.004, 0.003, 0.005), pupil);
        roughness = 0.04;
        sss_weight = 0.12;
    } else {
        // Organic dermis tonal variation (subtle melanin + warm vascular capillary undertone)
        base *= (1.0 + macro_var * 0.10 * tex_str + mid_var * 0.045 * tex_str);

        // Concave creases (spinal furrow, under-breasts, clavicle hollows, navel, sacral dimples, lip seam)
        // pick up warm deep-umber crimson blood-shadow tone!
        let crease_depth = clamp(-cavity * 0.72, 0.0, 0.62);
        base *= mix(vec3<f32>(1.0), vec3<f32>(0.70, 0.51, 0.47), crease_depth);

        // Delicate scattered freckles across upper cheeks, nose bridge & shoulders/décolletage
        let freckle_zone = exp(-pow((in.world_pos.y - 0.715) / 0.040, 2.0)) * 0.82
                         + exp(-pow((in.world_pos.y - 0.505) / 0.072, 2.0)) * 0.52;
        let freckle_dot = smoothstep(0.85, 0.95, noise3(in.world_pos * 215.0)) * freckle_zone * tex_str;
        base = mix(base, base * vec3<f32>(0.58, 0.42, 0.34), clamp(freckle_dot * 0.52, 0.0, 0.42));

        // Soft rose warmth on cheeks, ears, collarbone, chest & knees
        let blush = exp(-pow((in.world_pos.y - 0.712) / 0.038, 2.0)) * 0.22
                  + exp(-pow((in.world_pos.y - 0.415) / 0.125, 2.0)) * 0.13;
        base = mix(base, base * vec3<f32>(1.18, 0.83, 0.81), clamp(blush * tex_str, 0.0, 0.30));

        // Realistic Feathered Lips (harmonized rose-terracotta vermilion + deeper parting line + satin sheen)
        if (lip_mask > 0.01) {
            let lip_seam = clamp(-cavity * 1.15, 0.0, 0.65) * lip_mask;
            var lip_col = mix(u.albedo.rgb * vec3<f32>(0.92, 0.43, 0.45), vec3<f32>(0.34, 0.095, 0.115), 0.56);
            lip_col *= (1.0 - lip_seam * 0.45);
            base = mix(base, lip_col, lip_mask * 0.84);
            roughness = mix(roughness, 0.22, lip_mask * 0.82);
        }

        // Realistic Feathered Areola & Nipple Pigmentation (harmonized naturally with skin tone)
        if (areola_mask > 0.01) {
            let areola_col = u.albedo.rgb * vec3<f32>(0.66, 0.36, 0.34) + vec3<f32>(0.040, 0.011, 0.011);
            let edge_break = clamp(areola_mask + (mid_var * 0.14), 0.0, 1.0);
            base = mix(base, areola_col, smoothstep(0.08, 0.86, edge_break) * 0.84);
            roughness = mix(roughness, 0.33, areola_mask * 0.65);
        }

        // Soft Natural Feathered Eyebrows & Subtle Upper Lash-Root Shadow (angled curved hair strokes!)
        if (brow_lash > 0.01) {
            let sx = select(-1.0, 1.0, in.world_pos.x >= 0.0);
            let stroke_coord = vec3<f32>(
                in.world_pos.x * 190.0 + in.world_pos.y * 340.0 * sx,
                in.world_pos.y * 280.0 - in.world_pos.x * 110.0 * sx,
                in.world_pos.z * 210.0
            );
            let hair_stroke = smoothstep(0.22, 0.80, noise3(stroke_coord));
            let brow_col = mix(u.albedo.rgb * 0.16, vec3<f32>(0.045, 0.028, 0.022), 0.80);
            let mask_eff = clamp(brow_lash * 1.48 * (0.52 + hair_stroke * 0.48), 0.0, 0.82);
            base = mix(base, brow_col, mask_eff);
            roughness = mix(roughness, 0.56, mask_eff);
            sss_weight = mix(sss_weight, 0.30, mask_eff);
        }

        // Glossy Translucent Fingernails & Toenails (warm ivory-rose nail plate + high gloss)
        if (nail_mask > 0.01) {
            let nail_col = mix(u.albedo.rgb * 1.15 + vec3<f32>(0.07, 0.045, 0.045), vec3<f32>(0.72, 0.54, 0.50), 0.48);
            base = mix(base, nail_col, nail_mask * 0.74);
            roughness = mix(roughness, 0.11, nail_mask * 0.88);
        }

        // Persistent Body-Heat Thermal Blush + Warm Arousal Flush where you caressed or lingered!
        let flush = clamp(total_heat * 0.75 + u.warm_light.w * 0.14 * blush, 0.0, 0.82);
        base = mix(base, base * vec3<f32>(1.34, 0.78, 0.74) + vec3<f32>(0.075, 0.020, 0.018), flush);
    }

    // 3. Caravaggio Chiaroscuro Lighting + 2048px PCF Soft Shadows + Warm Crimson SSS Terminator!
    let L_warm = normalize(u.light_dir.xyz);                         // Interactive warm candlelight key
    let L_cool = normalize(vec3<f32>(-L_warm.x * 0.92, 0.32, -L_warm.z * 0.35 + 0.22)); // Opposing blue-hour window fill
    let L_rim  = normalize(vec3<f32>(-L_warm.x * 0.55, 0.60, -0.84)); // Back-rim contour highlight

    let ndl_w = dot(N, L_warm);
    let ndl_c = dot(N, L_cool);
    let ndl_r = dot(N, L_rim);
    let ndv = clamp(dot(N, V), 0.0, 1.0);

    // Real 2048x2048 PCF soft self-shadowing from key light!
    let shadow_vis = sample_shadow_pcf(in.light_clip, max(ndl_w, 0.0));

    // Pre-integrated Skin Subsurface Scattering:
    // Warm blood-red SSS glows gently along the shadow penumbra & terminator!
    let lit_w = max(ndl_w, 0.0) * shadow_vis;
    let wrap_w = clamp((ndl_w + 0.38) / 1.38, 0.0, 1.0) * mix(0.24, 1.0, shadow_vis);
    let penumbra = (1.0 - shadow_vis) * clamp(ndl_w + 0.24, 0.0, 1.0);
    let terminator = pow(clamp(1.0 - abs(ndl_w + 0.05), 0.0, 1.0), 2.5) * mix(0.32, 1.0, shadow_vis);
    let sss_bleed = (terminator * 0.56 + penumbra * 0.48) * sss_weight * (0.62 + baked_ao * 0.38);

    // Thin-area backlight translucency (ears, nostrils, fingers glow warm crimson when backlit!)
    let back_trans = pow(clamp(dot(V, -L_warm), 0.0, 1.0), 3.0) * pow(1.0 - ndv, 1.8) * sss_weight * 0.45;

    let diff_w = base * wrap_w + u.sss_color.rgb * (sss_bleed * 0.46 + back_trans);
    let diff_c = base * clamp((ndl_c + 0.22) / 1.22, 0.0, 1.0) * (0.42 + baked_ao * 0.58);

    // Dual-lobe specular: broad skin oil sheen + sharp wet highlight (amplified by Dewy Oil finish, lips, eyes, nails & heat!)
    let H_w = normalize(L_warm + V);
    let H_c = normalize(L_cool + V);
    let spec_pow1 = mix(82.0, 12.0, roughness);
    let spec_pow2 = mix(280.0, 36.0, roughness);
    let fresnel = 0.032 + 0.968 * pow(1.0 - ndv, 4.3);
    let sheen_boost = clamp(1.0 + moist_sheen * 1.15 + finish_sheen * 0.45 + nail_mask * 1.25, 0.45, 3.2);

    let spec_w = (pow(max(dot(N, H_w), 0.0), spec_pow1) * 0.40 + pow(max(dot(N, H_w), 0.0), spec_pow2) * 0.36)
                 * fresnel * shadow_vis * sheen_boost * (0.35 + baked_ao * 0.65);
    let spec_c = pow(max(dot(N, H_c), 0.0), spec_pow1) * 0.26 * fresnel * sheen_boost * (0.4 + baked_ao * 0.6);

    // Velvet peach-fuzz Fresnel rim catching twilight & warm key along silhouettes
    let peach_boost = 1.0 + max(-finish_sheen, 0.0) * 0.65;
    let peach_fuzz = pow(1.0 - ndv, 3.1) * (0.30 + max(ndl_r, 0.0) * 0.70) * (0.34 + baked_ao * 0.66) * peach_boost;

    let warm_col = u.warm_light.rgb * 1.78;
    let cool_col = u.rim_cool.rgb * 0.52;
    // Deep dramatic ambient modulated strongly by baked hemispherical AO (velvet dark shadows!)
    let amb_base = mix(vec3<f32>(0.015, 0.011, 0.024), vec3<f32>(0.038, 0.026, 0.038), clamp(N.y * 0.5 + 0.5, 0.0, 1.0));
    let ao_col = mix(u.sss_color.rgb * 0.055, vec3<f32>(1.0), baked_ao);

    var color = base * amb_base * ao_col
              + diff_w * warm_col * (0.36 + baked_ao * 0.64)
              + diff_c * cool_col * (0.32 + baked_ao * 0.68)
              + warm_col * spec_w
              + cool_col * spec_c
              + mix(cool_col, warm_col, 0.48) * peach_fuzz * 0.50;

    // Subtle warm ember luminance radiating from lingering touch trail
    color += vec3<f32>(0.96, 0.38, 0.28) * (total_heat * 0.12 * (0.5 + lit_w * 0.5));

    // Slight veil dimming when Hybrid Veil overlays luminous particles
    color *= u.rim_cool.w;

    // Filmic ACES tone mapping for rich cinematic contrast & silky shadow roll-off
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    color = clamp((color * (a * color + b)) / (color * (c * color + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));

    return vec4<f32>(color, 1.0);
}
