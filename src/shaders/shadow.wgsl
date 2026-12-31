struct ShadowUniforms {
    light_view_proj: mat4x4<f32>,
    breath_heart: vec4<f32>,  // x = breath_level, y = heart_pulse, z = warmth_global, w = pad
    touch_pos: vec4<f32>,     // xyz world touch, w = active
    touch_vel: vec4<f32>,     // xyz vel, w = pressure
    touch_extra: vec4<f32>,   // x = reach
};

@group(0) @binding(0) var<uniform> s: ShadowUniforms;

struct VsIn {
    @location(0) pos_breath: vec4<f32>,
    @location(1) normal_tag: vec4<f32>,
    @location(2) uv_ao_cav: vec4<f32>,
    @location(3) detail_masks: vec4<f32>,
};

@vertex
fn vs_main(v: VsIn) -> @builtin(position) vec4<f32> {
    var pos = v.pos_breath.xyz;
    let breath_w = v.pos_breath.w;
    let norm = normalize(v.normal_tag.xyz);

    let breath_disp = (s.breath_heart.x - 0.5) * 0.011 * breath_w;
    let heart_disp = s.breath_heart.y * 0.0022 * breath_w * (0.35 + s.breath_heart.z * 0.85);
    pos += norm * (breath_disp + heart_disp);

    if (s.touch_pos.w > 0.5) {
        let reach = max(0.05, s.touch_extra.x * 0.40);
        let diff = pos - s.touch_pos.xyz;
        let dist2 = dot(diff, diff);
        if (dist2 < reach * reach * 5.0) {
            let rnorm = sqrt(dist2) / reach;
            let gauss = exp(-rnorm * rnorm * 1.45);
            let rim = exp(-pow(rnorm - 1.35, 2.0) * 2.4) * 0.22;
            pos += norm * ((-gauss + rim) * s.touch_vel.w * 0.0085);
        }
    }

    return s.light_view_proj * vec4<f32>(pos, 1.0);
}
