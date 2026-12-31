// 512x512 Persistent UV Body-Heat, Sheen & Goosebump Memory Buffer
// r = lingering body-heat thermal flush (cools gently over ~10s)
// g = subtle warm glistening sheen / moisture trail
// b = delicate goosebump / shiver micro-ripple energy
struct ThermalUniforms {
    uv_touch: vec4<f32>,   // xy = hit UV (0..1), z = radius_uv, w = active (1/0)
    params: vec4<f32>,     // x = dt, y = pressure (0..1), z = linger_sec, w = speed
    dims: vec4<u32>,       // x = width (512), y = height (512), z = clear_flag, w = pad
};

@group(0) @binding(0) var<uniform> t: ThermalUniforms;
@group(0) @binding(1) var<storage, read_write> heat_buf: array<vec4<f32>>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = t.dims.x;
    let h = t.dims.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;

    if (t.dims.z == 1u) {
        heat_buf[idx] = vec4<f32>(0.0);
        return;
    }

    let dt = clamp(t.params.x, 0.001, 0.05);
    var val = heat_buf[idx];

    // Body heat lingers tenderly (~10 seconds), sheen lingers slightly longer, shiver fades in ~2.5s
    val.x *= exp(-0.11 * dt);
    val.y *= exp(-0.08 * dt);
    val.z *= exp(-0.55 * dt);

    if (t.uv_touch.w > 0.5) {
        let uv = vec2<f32>((f32(gid.x) + 0.5) / f32(w), (f32(gid.y) + 0.5) / f32(h));
        let d = uv - t.uv_touch.xy;
        let rad = max(0.012, t.uv_touch.z);
        let d2 = dot(d, d);
        if (d2 < rad * rad * 9.0) {
            let falloff = exp(-d2 / (rad * rad * 1.4));
            let pressure = t.params.y;
            let linger = t.params.z;
            let tenderness = clamp(1.0 - max(0.0, t.params.w - 0.65) * 0.45, 0.2, 1.0);

            val.x = min(1.0, val.x + falloff * (0.65 + pressure * 0.65) * tenderness * dt * 2.2);
            val.y = min(1.0, val.y + falloff * (0.45 + pressure * 0.55) * dt * 1.6);
            // Linger or tender slow stroke triggers subtle goosebump shimmer around periphery
            let ring = exp(-pow(sqrt(d2) / rad - 1.15, 2.0) * 2.2);
            let shiver_drive = (min(1.0, linger * 0.7) * 0.7 + tenderness * 0.35);
            val.z = min(1.0, val.z + (falloff * 0.5 + ring * 0.8) * shiver_drive * dt * 1.8);
        }
    }

    val.x = select(val.x, 0.0, val.x < 0.002);
    val.y = select(val.y, 0.0, val.y < 0.002);
    val.z = select(val.z, 0.0, val.z < 0.002);
    heat_buf[idx] = val;
}
