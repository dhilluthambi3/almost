struct TargetParticle {
    pos_breath: vec4<f32>,   // xyz rest position, w = breath weight
    normal_curv: vec4<f32>,  // xyz surface normal, w = curvature/landmark
    color_size: vec4<f32>,   // rgb tint, a = base size
};

struct SimParticle {
    pos_warmth: vec4<f32>,   // xyz current position, w = lingering body-heat warmth
    vel_phase: vec4<f32>,    // xyz velocity, w = deterministic phase 0..1
    prev_pos: vec4<f32>,     // xyz morph origin, w = ripple energy
};

struct SimUniforms {
    touch_pos: vec4<f32>,    // xyz world point, w = active (1.0 or 0.0)
    touch_vel: vec4<f32>,    // xyz velocity, w = pressure (0..1)
    view_dir: vec4<f32>,     // xyz camera forward, w = reach radius
    params0: vec4<f32>,      // x = dt, y = time, z = morph_t (0..1), w = breath_level (0..1)
    params1: vec4<f32>,      // x = heart_pulse (0..1), y = linger_sec, z = warmth_global, w = reduced_motion
    flags: vec4<u32>,        // x = count, y = gesture (0..4), z = is_cloud (0/1), w = snapshot_morph (0/1)
};

@group(0) @binding(0) var<uniform> u: SimUniforms;
@group(0) @binding(1) var<storage, read> targets: array<TargetParticle>;
@group(0) @binding(2) var<storage, read_write> sims: array<SimParticle>;

@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= u.flags.x) {
        return;
    }

    var sp = sims[i];
    let tp = targets[i];

    // If a form/sex transition just began, snapshot current position so mid-flight reversals stay seamless
    if (u.flags.w == 1u) {
        sp.prev_pos = vec4<f32>(sp.pos_warmth.xyz, sp.prev_pos.w);
    }

    let dt = clamp(u.params0.x, 0.001, 0.033);
    let time = u.params0.y;
    let mt = clamp(u.params0.z, 0.0, 1.0);
    let breath = u.params0.w;
    let heart = u.params1.x;
    let linger = u.params1.y;
    let reduced = u.params1.w > 0.5;
    let is_cloud = u.flags.z == 1u;

    let phase = sp.vel_phase.w;
    let ease = select(1.0 - pow(-2.0 * mt + 2.0, 3.0) * 0.5, 4.0 * mt * mt * mt, mt < 0.5);

    // 1. Living breathing & subtle cardiac expansion along analytic surface normal
    let normal = tp.normal_curv.xyz;
    let breath_w = tp.pos_breath.w;
    let breath_disp = (breath - 0.5) * 0.022 * breath_w;
    let heart_disp = heart * 0.0045 * breath_w * (0.4 + u.params1.z * 0.8);
    var target_p = tp.pos_breath.xyz + normal * (breath_disp + heart_disp);

    // Gentle living micro-sway in air
    if (!reduced) {
        let sway_amp = select(0.0028, 0.034, is_cloud);
        let w = time * select(0.85, 0.45, is_cloud) + phase * 6.283185;
        target_p += vec3<f32>(
            sin(w) * sway_amp,
            cos(w * 0.78) * sway_amp * 0.75,
            sin(w * 0.62 + 1.3) * sway_amp
        );
    }

    // 2. Smooth ID-preserving curved depth-arc morph from prev_pos -> target_p
    var rest_p = target_p;
    if (mt < 0.999) {
        let arc_env = select(sin(mt * 3.14159265), 0.0, reduced);
        let arc_ang = phase * 6.283185 + time * 0.65;
        let arc_r = arc_env * (0.14 + phase * 0.24);
        let arc_off = vec3<f32>(cos(arc_ang) * arc_r, sin(arc_ang * 0.7) * arc_r * 0.35, sin(arc_ang) * arc_r);
        rest_p = mix(sp.prev_pos.xyz, target_p, ease) + arc_off;
    }

    var pos = sp.pos_warmth.xyz;
    var vel = sp.vel_phase.xyz;
    var warmth = sp.pos_warmth.w * exp(-0.24 * dt); // Body heat lingers softly for several seconds
    var ripple = sp.prev_pos.w * exp(-1.6 * dt);

    // 3. Apply tactile touch gesture forces
    let touching = u.touch_pos.w > 0.5 && u.flags.y < 4u;
    if (touching) {
        let tpos = u.touch_pos.xyz;
        let tvel = u.touch_vel.xyz;
        let pressure = u.touch_vel.w;
        let reach = max(0.08, u.view_dir.w);
        let inv_r2 = 1.0 / (reach * reach);

        let diff = pos - tpos;
        let dist2 = dot(diff, diff);
        let dist = sqrt(dist2) + 1e-5;

        if (dist2 < reach * reach * 6.25) {
            let falloff = exp(-dist2 * inv_r2 * 1.65);
            let speed = length(tvel);
            let gesture = u.flags.y;

            if (gesture == 0u) {
                // CARESS: Velvet elastic drag along stroke + gentle magnetic lean toward warmth + shiver ripple
                let slow_factor = clamp(1.0 - max(0.0, speed - 0.7) * 0.45, 0.15, 1.0);
                vel += tvel * falloff * (0.42 + pressure * 0.48) * 14.0 * dt;

                // Subtle indentation along camera view + tender lean at soft periphery
                let indent = (0.38 + min(speed, 1.4) * 0.18) * pressure * falloff;
                vel += u.view_dir.xyz * indent * 1.65 * dt;

                // When lingering still: soft radiating heartbeat / goosebump shiver wave
                if (linger > 0.18 && !reduced) {
                    let ring = sin(dist * 34.0 - time * 5.8);
                    let ring_env = exp(-dist2 * inv_r2 * 0.42) * min(1.0, linger * 0.65);
                    vel += normal * ring * ring_env * (0.28 + heart * 0.55) * dt;
                    ripple = max(ripple, ring_env * (0.3 + heart * 0.5));
                }

                // Body-heat warmth blooms richly under unhurried touch
                let heat_add = falloff * (0.65 + pressure * 0.65) * slow_factor * dt * 2.4;
                warmth = min(1.0, warmth + heat_add);
            } else if (gesture == 1u) {
                // PART: Opens luminous silk veil outward & apart in depth, leaving denser glowing rim
                let dir = diff / dist;
                let push = (1.0 - clamp(dist / (reach * 1.45), 0.0, 1.0)) * (3.8 + pressure * 3.4);
                let depth_split = select(-1.0, 1.0, phase > 0.5) * push * 0.34;
                vel += (dir * push + u.view_dir.xyz * depth_split) * dt * 4.5;
                warmth = min(1.0, warmth + falloff * dt * 2.2);
            } else if (gesture == 2u) {
                // DRAW IN: Pulls constellations tenderly toward the fingertip with slow orbital swirl
                let pull = falloff * (4.4 + pressure * 3.6);
                let swirl = cross(u.view_dir.xyz, diff) * falloff * 2.8;
                vel += (-diff * pull + swirl) * dt * 3.8;
                warmth = min(1.0, warmth + falloff * dt * 2.6);
            } else if (gesture == 3u) {
                // RIPPLE: Liquid silk tension wave radiating outward across the silhouette
                let wave = sin(dist * 24.0 - time * 7.2);
                let wave_env = exp(-dist2 * inv_r2 * 0.28);
                vel += (normal * wave * 1.85 + tvel * falloff * 0.35) * wave_env * (0.6 + pressure * 0.7) * dt * 4.0;
                ripple = max(ripple, wave_env * abs(wave) * 0.85);
                warmth = min(1.0, warmth + wave_env * dt * 1.4);
            }
        }
    }

    // 4. Critically-damped viscoelastic spring back to live resting anatomical position
    let spring_k = select(22.0, 4.2, is_cloud);
    let damp = select(8.6, 3.4, is_cloud);
    let disp = pos - rest_p;

    vel += (-disp * spring_k - vel * damp) * dt;
    pos += vel * dt;

    // Clamp runaway velocities during extreme window-resize / lag spikes
    let vlen = length(vel);
    if (vlen > 6.5) {
        vel = vel * (6.5 / vlen);
    }

    sp.pos_warmth = vec4<f32>(pos, select(warmth, 0.0, warmth < 0.002));
    sp.vel_phase = vec4<f32>(vel, phase);
    sp.prev_pos.w = select(ripple, 0.0, ripple < 0.002);
    sims[i] = sp;
}
