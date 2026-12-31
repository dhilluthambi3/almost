#!/usr/bin/env python3
"""
Bakes MakeHuman hm08 CC0 body geometry + eye globes + eyelashes into `assets/anatomy/hm08_body.bin`
(`ALMOST02` format) with:
  1. Graceful natural contrapposto arm & head posing (replaces robotic 45° A-pose!)
  2. True hemispherical Ambient Occlusion (AO) & signed mean curvature (cavity) per vertex
  3. Exact topology-locked anatomical detail masks (lips, areola/nipple, brows/lashline,
     fingernails/toenails, inner-mouth cavity culling) shared across Female <-> Male morphing!

Binary format `ALMOST02` (little-endian):
  Magic: b"ALMOST02" (8 bytes)
  u32 vertex_count
  u32 quad_count
  u32 tri_count
  For each vertex (76 bytes):
    f32x3 female_pos
    f32x3 male_pos
    f32x3 female_sculpt_delta
    f32x3 male_sculpt_delta
    f32x2 uv
    f32   ao          (0.0 deep shadow .. 1.0 fully exposed)
    f32   cavity      (-1.0 deep crease .. +1.0 ridge)
    u8    part_tag    (0=body, 1=eye_globe, 2=upper_eyelashes — strictly disconnected components!)
    u8    lip_mask    (0..255)
    u8    areola_mask (0..255)
    u8    detail_mask (0..255: low nibble=brow_lash 0..15, high nibble=nail 0..15)
    u8    ao_male     (0..255 male AO for seamless morphing)
    u8    flags       (bit 0 = inner_mouth_cavity, hidden in particles only)
    u8[2] pad
  Quads: u32x4 * quad_count
  Tris:  u32x3 * tri_count
"""

import math
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = Path("/tmp/mh_bake")
OUT = ROOT / "assets" / "anatomy" / "hm08_body.bin"


def v_add(a, b): return (a[0]+b[0], a[1]+b[1], a[2]+b[2])
def v_sub(a, b): return (a[0]-b[0], a[1]-b[1], a[2]-b[2])
def v_mul(a, s): return (a[0]*s, a[1]*s, a[2]*s)
def v_dot(a, b): return a[0]*b[0] + a[1]*b[1] + a[2]*b[2]
def v_cross(a, b):
    return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])
def v_len(a): return math.sqrt(v_dot(a, a))
def v_norm(a):
    l = v_len(a)
    return (a[0]/l, a[1]/l, a[2]/l) if l > 1e-8 else (0.0, 0.0, 1.0)
def clamp(x, lo, hi): return max(lo, min(hi, x))
def smoothstep(e0, e1, x):
    denom = e1 - e0
    if abs(denom) < 1e-8:
        return 0.0
    t = clamp((x - e0) / denom, 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def rot_axis(p, origin, axis, angle):
    """Rodrigues rotation of point p around origin along unit axis."""
    if abs(angle) < 1e-6:
        return p
    v = v_sub(p, origin)
    c = math.cos(angle)
    s = math.sin(angle)
    kdv = v_dot(axis, v)
    kxv = v_cross(axis, v)
    r = (
        v[0]*c + kxv[0]*s + axis[0]*kdv*(1.0 - c),
        v[1]*c + kxv[1]*s + axis[1]*kdv*(1.0 - c),
        v[2]*c + kxv[2]*s + axis[2]*kdv*(1.0 - c),
    )
    return v_add(origin, r)


def load_obj(path: Path):
    verts = []
    uvs = []
    faces = []
    joints = {}
    cur_group = "none"
    keep_groups = {
        "body": 0,
        "helper-l-eye": 1,
        "helper-r-eye": 1,
        # Upper eyelashes only — lower lashes are rendered via delicate soft lid-root shading
        # so the eyes look natural and tender rather than heavy solid-black lower eyeliner.
        "helper-l-eyelashes-2": 2,
        "helper-r-eyelashes-2": 2,
    }
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            if line.startswith("g "):
                cur_group = line[2:].strip()
            elif line.startswith("v "):
                parts = line.split()
                verts.append((float(parts[1]), float(parts[2]), float(parts[3])))
            elif line.startswith("vt "):
                parts = line.split()
                uvs.append((float(parts[1]), float(parts[2])))
            elif line.startswith("f "):
                tokens = line.split()[1:]
                if cur_group.startswith("joint-"):
                    s = joints.setdefault(cur_group, set())
                    for tok in tokens:
                        s.add(int(tok.split("/")[0]) - 1)
                elif cur_group in keep_groups:
                    poly = []
                    for tok in tokens:
                        sp = tok.split("/")
                        vi = int(sp[0]) - 1
                        vti = int(sp[1]) - 1 if len(sp) > 1 and sp[1] else 0
                        poly.append((vi, vti))
                    faces.append((keep_groups[cur_group], poly))
    return verts, uvs, faces, joints


def load_target(path: Path, n_verts: int):
    deltas = [(0.0, 0.0, 0.0)] * n_verts
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split()
            if len(parts) >= 4:
                idx = int(parts[0])
                if 0 <= idx < n_verts:
                    deltas[idx] = (float(parts[1]), float(parts[2]), float(parts[3]))
    return deltas


def add_weighted(base, target_list):
    out = list(base)
    for deltas, weight in target_list:
        for i, d in enumerate(deltas):
            if d[0] != 0.0 or d[1] != 0.0 or d[2] != 0.0:
                v = out[i]
                out[i] = (v[0] + d[0]*weight, v[1] + d[1]*weight, v[2] + d[2]*weight)
    return out


def joint_center(verts, joint_set):
    pts = [verts[i] for i in joint_set]
    n = len(pts)
    return (
        sum(p[0] for p in pts) / n,
        sum(p[1] for p in pts) / n,
        sum(p[2] for p in pts) / n,
    )


def dist_point_segment(p, a, b):
    ab = v_sub(b, a)
    ap = v_sub(p, a)
    denom = v_dot(ab, ab)
    if denom < 1e-10:
        return v_len(ap)
    t = clamp(v_dot(ap, ab) / denom, 0.0, 1.0)
    closest = v_add(a, v_mul(ab, t))
    return v_len(v_sub(p, closest))


def dist_to_arm_chain(p, sh, el, hand, tip):
    d1 = dist_point_segment(p, sh, el)
    d2 = dist_point_segment(p, el, hand)
    d3 = dist_point_segment(p, hand, tip)
    # Slightly wider capture radius around hand/thumb so all 5 fingers move 100% rigidly
    d_hand = v_len(v_sub(p, hand)) * 0.72
    return min(d1, d2, d3, d_hand)


def apply_natural_pose(pts, sh_l, sh_r, el_l, el_r, hd_l, hd_r, tip_l, tip_r, neck, is_female):
    """
    Smoothly relaxes the stiff 45-degree A-pose into an organic, sensual standing poise:
    - Isolates left & right arms strictly by distance to the 3-segment arm skeleton
      (shoulder -> elbow -> hand -> fingertip) so ZERO hip, thigh, or ribcage vertices ever move!
    - Subtle contrapposto head turn (~5.5 deg) & tender chin tilt
    """
    out = []
    l_arm_dir = v_norm(v_sub(el_l, sh_l))
    r_arm_dir = v_norm(v_sub(el_r, sh_r))
    l_upper_len = v_len(v_sub(el_l, sh_l))
    r_upper_len = v_len(v_sub(el_r, sh_r))

    arm_drop = 0.42 if is_female else 0.37  # graceful relaxed downward poise
    el_bend_l = 0.16                        # gentle forward curve at elbow
    el_bend_r = 0.24                        # slight asymmetric poise on right arm

    el_l_rot = rot_axis(el_l, sh_l, (0.0, 0.0, 1.0), -arm_drop)
    el_r_rot = rot_axis(el_r, sh_r, (0.0, 0.0, 1.0), arm_drop)

    hip_moved = 0
    for p in pts:
        q = p

        # Left arm (+X side): strictly bound to the arm skeleton chain!
        if p[0] > sh_l[0] - 0.025 and p[1] > 0.02:
            d_arm = dist_to_arm_chain(p, sh_l, el_l, hd_l, tip_l)
            if d_arm < 0.125:
                rel = v_sub(p, sh_l)
                along = v_dot(rel, l_arm_dir)
                w_chain = smoothstep(0.125, 0.088, d_arm)
                w_sh = (
                    w_chain
                    * smoothstep(-0.012, 0.078, along)
                    * smoothstep(sh_l[0] - 0.012, sh_l[0] + 0.055, p[0])
                )
                if w_sh > 1e-4:
                    if p[1] < 0.22 and p[0] < 0.26:
                        hip_moved += 1
                    q = rot_axis(q, sh_l, (0.0, 0.0, 1.0), -arm_drop * w_sh)
                    q = rot_axis(q, sh_l, (0.0, 1.0, 0.0), 0.06 * w_sh)
                    w_el = smoothstep(l_upper_len - 0.045, l_upper_len + 0.050, along) * w_sh
                    if w_el > 1e-4:
                        q = rot_axis(q, el_l_rot, (1.0, 0.0, 0.0), -el_bend_l * w_el)
                        q = rot_axis(q, el_l_rot, (0.0, 0.0, 1.0), -0.06 * w_el)

        # Right arm (-X side): strictly bound to the arm skeleton chain!
        elif p[0] < sh_r[0] + 0.025 and p[1] > 0.02:
            d_arm = dist_to_arm_chain(p, sh_r, el_r, hd_r, tip_r)
            if d_arm < 0.125:
                rel = v_sub(p, sh_r)
                along = v_dot(rel, r_arm_dir)
                w_chain = smoothstep(0.125, 0.088, d_arm)
                w_sh = (
                    w_chain
                    * smoothstep(-0.012, 0.078, along)
                    * smoothstep(-sh_r[0] - 0.012, -sh_r[0] + 0.055, -p[0])
                )
                if w_sh > 1e-4:
                    if p[1] < 0.22 and p[0] > -0.26:
                        hip_moved += 1
                    q = rot_axis(q, sh_r, (0.0, 0.0, 1.0), arm_drop * w_sh)
                    q = rot_axis(q, sh_r, (0.0, 1.0, 0.0), -0.06 * w_sh)
                    w_el = smoothstep(r_upper_len - 0.045, r_upper_len + 0.050, along) * w_sh
                    if w_el > 1e-4:
                        q = rot_axis(q, el_r_rot, (1.0, 0.0, 0.0), -el_bend_r * w_el)
                        q = rot_axis(q, el_r_rot, (0.0, 0.0, 1.0), 0.08 * w_el)

        # Subtle tender head tilt & gaze turn (~5.5 deg)
        w_head = smoothstep(neck[1] - 0.018, neck[1] + 0.072, p[1])
        if w_head > 1e-4:
            yaw = -0.095 if is_female else 0.075
            tilt = 0.045 if is_female else -0.028
            pitch = 0.040
            q = rot_axis(q, neck, (0.0, 1.0, 0.0), yaw * w_head)
            q = rot_axis(q, neck, (0.0, 0.0, 1.0), tilt * w_head)
            q = rot_axis(q, neck, (1.0, 0.0, 0.0), pitch * w_head)

        out.append(q)
    assert hip_moved == 0, f"Arm pose leaked onto {hip_moved} torso/hip vertices!"
    return out


def compute_normals_ao_cavity(pts, quads, tris, tags):
    """
    Computes smooth vertex normals, signed mean curvature (cavity), and spatial-grid
    hemispherical Ambient Occlusion (AO) for authentic velvet shadowing inside every crease!
    """
    n = len(pts)
    normals = [[0.0, 0.0, 0.0] for _ in range(n)]
    adj = [set() for _ in range(n)]

    def acc_tri(i0, i1, i2):
        e1 = v_sub(pts[i1], pts[i0])
        e2 = v_sub(pts[i2], pts[i0])
        fn = v_cross(e1, e2)
        for idx in (i0, i1, i2):
            normals[idx][0] += fn[0]
            normals[idx][1] += fn[1]
            normals[idx][2] += fn[2]

    for q in quads:
        acc_tri(q[0], q[1], q[2])
        acc_tri(q[0], q[2], q[3])
        for k in range(4):
            a, b = q[k], q[(k + 1) % 4]
            adj[a].add(b)
            adj[b].add(a)
    for t in tris:
        acc_tri(t[0], t[1], t[2])
        for k in range(3):
            a, b = t[k], t[(k + 1) % 3]
            adj[a].add(b)
            adj[b].add(a)

    unit_n = [v_norm(tuple(nm)) for nm in normals]

    # Signed mean curvature (Laplacian projection onto normal):
    # positive = convex ridge (clavicle, nose bridge, brow, lips), negative = concave crease (under-breast, spine, navel)
    cavities = [0.0] * n
    for i in range(n):
        nb = adj[i]
        if not nb:
            continue
        inv = 1.0 / len(nb)
        avg = (
            sum(pts[j][0] for j in nb) * inv,
            sum(pts[j][1] for j in nb) * inv,
            sum(pts[j][2] for j in nb) * inv,
        )
        lap = v_sub(pts[i], avg)
        signed_curv = v_dot(lap, unit_n[i])
        cavities[i] = clamp(signed_curv * 260.0, -1.0, 1.0)

    # Spatial hash grid for fast hemispherical Ambient Occlusion (cell size = 0.045m)
    cell = 0.045
    grid = {}
    for i in range(n):
        if tags[i] != 0:
            continue
        p = pts[i]
        key = (int(math.floor(p[0] / cell)), int(math.floor(p[1] / cell)), int(math.floor(p[2] / cell)))
        grid.setdefault(key, []).append(i)

    ao = [1.0] * n
    max_r = 0.085
    max_r2 = max_r * max_r

    for i in range(n):
        if tags[i] != 0:
            ao[i] = 0.92
            continue
        p = pts[i]
        ni = unit_n[i]
        gx = int(math.floor(p[0] / cell))
        gy = int(math.floor(p[1] / cell))
        gz = int(math.floor(p[2] / cell))

        occ = 0.0
        for dx in (-2, -1, 0, 1, 2):
            for dy in (-2, -1, 0, 1, 2):
                for dz in (-2, -1, 0, 1, 2):
                    bucket = grid.get((gx + dx, gy + dy, gz + dz))
                    if not bucket:
                        continue
                    for j in bucket:
                        if j == i:
                            continue
                        d = v_sub(pts[j], p)
                        d2 = v_dot(d, d)
                        if d2 < 1e-7 or d2 > max_r2:
                            continue
                        dist = math.sqrt(d2)
                        cos_theta = v_dot(d, ni) / dist
                        if cos_theta > 0.14:
                            # Soft solid-angle occlusion weighted by distance falloff
                            falloff = (1.0 - dist / max_r) ** 1.6
                            occ += (cos_theta - 0.14) * falloff * 0.022

        # Combine hemispherical self-occlusion + local concave crease darkening
        concave_ao = max(0.0, -cavities[i]) * 0.24
        ao[i] = clamp(1.0 - min(0.76, occ * 0.85 + concave_ao), 0.22, 1.0)

    # Smooth AO slightly over 1-ring neighbors for silky noise-free shading
    ao_smooth = [0.0] * n
    for i in range(n):
        nb = adj[i]
        if not nb:
            ao_smooth[i] = ao[i]
        else:
            ao_smooth[i] = 0.55 * ao[i] + 0.45 * (sum(ao[j] for j in nb) / len(nb))

    return unit_n, ao_smooth, cavities


def main():
    base_v, uvs, faces, joints = load_obj(SRC / "base.obj")
    n_orig = len(base_v)

    f_cauc = load_target(SRC / "female_base.target", n_orig)
    f_af = load_target(SRC / "female_af.target", n_orig)
    f_as = load_target(SRC / "female_as.target", n_orig)
    f_ath = load_target(SRC / "female_athletic.target", n_orig)

    m_cauc = load_target(SRC / "male_base.target", n_orig)
    m_af = load_target(SRC / "male_af.target", n_orig)
    m_as = load_target(SRC / "male_as.target", n_orig)
    m_ath = load_target(SRC / "male_athletic.target", n_orig)

    female_raw = add_weighted(base_v, [(f_cauc, 0.45), (f_as, 0.30), (f_af, 0.25)])
    male_raw = add_weighted(base_v, [(m_cauc, 0.45), (m_as, 0.30), (m_af, 0.25)])

    # Compact referenced vertices (body, eye globes, eyelashes)
    remap = {}
    new_verts = []  # (orig_v, vt, part_tag)
    quads = []
    tris = []

    for tag, poly in faces:
        indices = []
        for vi, vti in poly:
            key = (vi, tag)
            if key not in remap:
                remap[key] = len(new_verts)
                new_verts.append((vi, vti, tag))
            indices.append(remap[key])
        if len(indices) == 4:
            quads.append(indices)
        elif len(indices) == 3:
            tris.append(indices)
        elif len(indices) > 4:
            for k in range(1, len(indices) - 1):
                tris.append([indices[0], indices[k], indices[k + 1]])

    # Normalization transform from Female body bounds (height = 1.72m, centered)
    ys = [female_raw[vi][1] for vi, _, tag in new_verts if tag == 0]
    zs = [female_raw[vi][2] for vi, _, tag in new_verts if tag == 0]
    y_min, y_max = min(ys), max(ys)
    y_mid = 0.5 * (y_min + y_max)
    z_mid = 0.5 * (min(zs) + max(zs))
    scale = 1.72 / max(1e-5, y_max - y_min)

    m_ys = [male_raw[vi][1] for vi, _, tag in new_verts if tag == 0]
    m_y_offset = y_min - min(m_ys)

    def norm_pt(v, extra_y=0.0):
        return (v[0] * scale, (v[1] + extra_y - y_mid) * scale, (v[2] - z_mid) * scale)

    def norm_delta(d):
        return (d[0] * scale, d[1] * scale, d[2] * scale)

    # Canonical unposed normalized coordinates (used to compute exact topology anatomical landmark masks!)
    f_canon = [norm_pt(female_raw[vi]) for vi, _, _ in new_verts]
    m_canon = [norm_pt(male_raw[vi], m_y_offset) for vi, _, _ in new_verts]
    tags = [tag for _, _, tag in new_verts]

    # Locate exact canonical Female anatomical landmarks for millimeter-accurate mask painting
    # 1. Exact breast / nipple peak on Left (+X) side of Female body
    chest_candidates = [
        (i, p) for i, p in enumerate(f_canon)
        if tags[i] == 0 and 0.34 <= p[1] <= 0.48 and 0.05 <= p[0] <= 0.14
    ]
    nip_l = max(chest_candidates, key=lambda ip: ip[1][2])[1]
    nip_r = (-nip_l[0], nip_l[1], nip_l[2])

    # 2. Exact nose tip & lip center on Female head
    nose_candidates = [
        p for i, p in enumerate(f_canon)
        if tags[i] == 0 and 0.695 <= p[1] <= 0.745 and abs(p[0]) <= 0.015
    ]
    nose_tip = max(nose_candidates, key=lambda p: p[2])

    lip_y_center = nose_tip[1] - 0.036
    lip_z_front = nose_tip[2] - 0.014

    # 3. Exact eye centers from helper-l-eye / helper-r-eye
    eye_pts_l = [f_canon[i] for i, t in enumerate(tags) if t == 1 and f_canon[i][0] > 0]
    eye_l = (
        sum(p[0] for p in eye_pts_l) / len(eye_pts_l),
        sum(p[1] for p in eye_pts_l) / len(eye_pts_l),
        sum(p[2] for p in eye_pts_l) / len(eye_pts_l),
    )

    # 4. Exact upper-eyelash cloud + exact fingertip/toetip joints for millimeter-accurate nails!
    lash_pts = [f_canon[i] for i, t in enumerate(tags) if t == 2]
    finger_tips = [
        norm_pt(joint_center(female_raw, joints[jn]))
        for jn in joints
        if jn.startswith(("joint-l-finger-", "joint-r-finger-")) and jn.endswith("-4")
    ]
    toe_tips = [
        norm_pt(joint_center(female_raw, joints[jn]))
        for jn in joints
        if jn.startswith(("joint-l-toe-", "joint-r-toe-")) and jn.endswith(("-3", "-4"))
    ]

    # Build adjacency + unposed normals for silky smoothed masks and accurate cavity checks
    f_unposed_n, _, _ = compute_normals_ao_cavity(f_canon, quads, tris, tags)
    adj_mask = [set() for _ in range(len(new_verts))]
    for q in quads:
        for k in range(4):
            a, b = q[k], q[(k + 1) % 4]
            adj_mask[a].add(b)
            adj_mask[b].add(a)
    for t in tris:
        for k in range(3):
            a, b = t[k], t[(k + 1) % 3]
            adj_mask[a].add(b)
            adj_mask[b].add(a)

    # Paint exact per-vertex anatomical masks on canonical Female topology (shared 1:1 with Male!)
    # CRITICAL: `tags` NEVER changes from {0=body, 1=eye, 2=upper_lashes}!
    # Inner mouth cavity flag is stored cleanly in separate `flags` byte so GPU vertex interpolation
    # can NEVER fabricate phantom eye/lash seams across cheeks or neck!
    flags = [0] * len(new_verts)
    lip_masks = [0] * len(new_verts)
    areola_masks = [0] * len(new_verts)
    brow_raw = [0.0] * len(new_verts)
    nail_raw = [0.0] * len(new_verts)

    for i, p in enumerate(f_canon):
        if tags[i] != 0:
            continue
        ax = abs(p[0])
        py, pz = p[1], p[2]
        nrm = f_unposed_n[i]

        # Strictly detect hidden interior mouth cavity bag behind the closed lips (for particle culling only)
        if (
            lip_y_center - 0.018 <= py <= lip_y_center + 0.026
            and ax < 0.032
            and pz < lip_z_front - 0.012
            and pz > lip_z_front - 0.056
        ):
            flags[i] = 1
            continue

        # 1. Outer sculpted lips (almond-shaped feathered vermilion mask around mouth)
        if pz > lip_z_front - 0.022 and ax < 0.036:
            dx = ax / 0.026
            dy = (py - lip_y_center) / (0.0132 * max(0.25, 1.0 - dx * dx * 0.56))
            d_lip = math.sqrt(dx * dx + dy * dy)
            if d_lip < 1.15 and nrm[2] > 0.15:
                m_val = smoothstep(1.15, 0.52, d_lip)
                lip_masks[i] = int(clamp(m_val * 255.0, 0.0, 255.0))

        # 2. Natural feathered areola / nipple pigment centered on exact anatomical breast tip
        dl = v_len(v_sub(p, nip_l))
        dr = v_len(v_sub(p, nip_r))
        dn = min(dl, dr)
        if dn < 0.026 and nrm[2] > 0.1:
            a_val = smoothstep(0.026, 0.008, dn)
            areola_masks[i] = int(clamp(a_val * 255.0, 0.0, 255.0))

        # 3. Feathered Eyebrow Arch + Soft Upper/Lower Lashline Shadow
        brow_val = 0.0
        # Eyebrow arch sits ~0.021m above eye center, tapering naturally toward temples
        t_arch = clamp((ax - 0.012) / 0.044, 0.0, 1.0)
        brow_y = eye_l[1] + 0.0205 + 0.0042 * math.sin(t_arch * math.pi)
        if 0.010 <= ax <= 0.058 and pz > eye_l[2] - 0.004 and nrm[2] > 0.28:
            half_h = 0.0048 * (1.0 - 0.45 * clamp((ax - 0.036) / 0.022, 0.0, 1.0))
            dy_b = abs(py - brow_y) / max(0.0018, half_h)
            edge_x = smoothstep(0.010, 0.018, ax) * smoothstep(0.058, 0.046, ax)
            if dy_b < 1.2:
                brow_val = max(brow_val, smoothstep(1.2, 0.25, dy_b) * edge_x * 0.85)

        # Delicate upper lash-root shadow right where upper eyelashes meet skin
        if 0.013 < ax < 0.052 and abs(py - eye_l[1]) < 0.015 and pz > eye_l[2] - 0.003:
            min_lash = min(v_len(v_sub(p, lp)) for lp in lash_pts)
            if min_lash < 0.0040:
                brow_val = max(brow_val, smoothstep(0.0040, 0.0010, min_lash) * 0.78)
        brow_raw[i] = brow_val

        # 4. Exact Fingernails & Toenails using MakeHuman's distal finger/toe tip joints!
        nail_val = 0.0
        if ax > 0.36 and 0.02 < py < 0.25:
            min_ft = min(v_len(v_sub(p, ft)) for ft in finger_tips)
            # Dorsal surface of distal phalanx near fingertip
            if min_ft < 0.0135 and (nrm[1] > 0.15 or nrm[2] < -0.15 or nrm[0] * (1.0 if p[0] > 0 else -1.0) > 0.25):
                nail_val = max(nail_val, smoothstep(0.0135, 0.0055, min_ft))
        if py < -0.81 and pz > 0.04 and nrm[1] > 0.35:
            min_tt = min(v_len(v_sub(p, tt)) for tt in toe_tips)
            if min_tt < 0.015:
                nail_val = max(nail_val, smoothstep(0.015, 0.0055, min_tt))
        nail_raw[i] = nail_val

    # Smooth brow/lash mask over 1-ring neighbors (2 passes) for silky zero-jagged feathering
    for _ in range(2):
        nxt = list(brow_raw)
        for i in range(len(new_verts)):
            if tags[i] != 0 or not adj_mask[i]:
                continue
            avg_nb = sum(brow_raw[j] for j in adj_mask[i]) / len(adj_mask[i])
            nxt[i] = 0.58 * brow_raw[i] + 0.42 * avg_nb
        brow_raw = nxt

    detail_masks = [0] * len(new_verts)
    for i in range(len(new_verts)):
        lo_nib = int(clamp(brow_raw[i] * 15.0, 0.0, 15.0))
        hi_nib = int(clamp(nail_raw[i] * 15.0, 0.0, 15.0))
        detail_masks[i] = (hi_nib << 4) | lo_nib

    # Extract exact normalized arm & head joints for Female & Male and apply graceful natural posing!
    sh_l_f = norm_pt(joint_center(female_raw, joints["joint-l-shoulder"]))
    sh_r_f = norm_pt(joint_center(female_raw, joints["joint-r-shoulder"]))
    el_l_f = norm_pt(joint_center(female_raw, joints["joint-l-elbow"]))
    el_r_f = norm_pt(joint_center(female_raw, joints["joint-r-elbow"]))
    hd_l_f = norm_pt(joint_center(female_raw, joints["joint-l-hand"]))
    hd_r_f = norm_pt(joint_center(female_raw, joints["joint-r-hand"]))
    tp_l_f = norm_pt(joint_center(female_raw, joints["joint-l-finger-3-4"]))
    tp_r_f = norm_pt(joint_center(female_raw, joints["joint-r-finger-3-4"]))
    nk_f = norm_pt(joint_center(female_raw, joints["joint-neck"]))

    sh_l_m = norm_pt(joint_center(male_raw, joints["joint-l-shoulder"]), m_y_offset)
    sh_r_m = norm_pt(joint_center(male_raw, joints["joint-r-shoulder"]), m_y_offset)
    el_l_m = norm_pt(joint_center(male_raw, joints["joint-l-elbow"]), m_y_offset)
    el_r_m = norm_pt(joint_center(male_raw, joints["joint-r-elbow"]), m_y_offset)
    hd_l_m = norm_pt(joint_center(male_raw, joints["joint-l-hand"]), m_y_offset)
    hd_r_m = norm_pt(joint_center(male_raw, joints["joint-r-hand"]), m_y_offset)
    tp_l_m = norm_pt(joint_center(male_raw, joints["joint-l-finger-3-4"]), m_y_offset)
    tp_r_m = norm_pt(joint_center(male_raw, joints["joint-r-finger-3-4"]), m_y_offset)
    nk_m = norm_pt(joint_center(male_raw, joints["joint-neck"]), m_y_offset)

    f_posed = apply_natural_pose(f_canon, sh_l_f, sh_r_f, el_l_f, el_r_f, hd_l_f, hd_r_f, tp_l_f, tp_r_f, nk_f, True)
    m_posed = apply_natural_pose(m_canon, sh_l_m, sh_r_m, el_l_m, el_r_m, hd_l_m, hd_r_m, tp_l_m, tp_r_m, nk_m, False)

    # Print exact posed right & left hand centroids so FormKind::Hand camera frames the fingers cleanly!
    r_hand_posed = [f_posed[i] for i, p in enumerate(f_canon) if tags[i] == 0 and p[0] < -0.40 and 0.02 < p[1] < 0.24]
    l_hand_posed = [f_posed[i] for i, p in enumerate(f_canon) if tags[i] == 0 and p[0] > 0.40 and 0.02 < p[1] < 0.24]
    if r_hand_posed and l_hand_posed:
        rc = tuple(sum(p[k] for p in r_hand_posed) / len(r_hand_posed) for k in range(3))
        lc = tuple(sum(p[k] for p in l_hand_posed) / len(l_hand_posed) for k in range(3))
        print(f"Posed Female Right Hand center: ({rc[0]:+.4f}, {rc[1]:+.4f}, {rc[2]:+.4f}) | Left Hand: ({lc[0]:+.4f}, {lc[1]:+.4f}, {lc[2]:+.4f})")

    # Compute exact baked hemispherical AO & signed mean curvature on the POSED meshes!
    _, ao_f, cav_f = compute_normals_ao_cavity(f_posed, quads, tris, tags)
    _, ao_m, _ = compute_normals_ao_cavity(m_posed, quads, tris, tags)

    OUT.parent.mkdir(parents=True, exist_ok=True)
    with OUT.open("wb") as out:
        out.write(b"ALMOST02")
        out.write(struct.pack("<III", len(new_verts), len(quads), len(tris)))
        for idx, (vi, vti, _) in enumerate(new_verts):
            fp = f_posed[idx]
            mp = m_posed[idx]
            fd = norm_delta(f_ath[vi])
            md = norm_delta(m_ath[vi])
            uv = uvs[vti] if 0 <= vti < len(uvs) else (0.5, 0.5)
            out.write(
                struct.pack(
                    "<3f3f3f3f2fffBBBBBB2x",
                    fp[0], fp[1], fp[2],
                    mp[0], mp[1], mp[2],
                    fd[0], fd[1], fd[2],
                    md[0], md[1], md[2],
                    uv[0], uv[1],
                    ao_f[idx],
                    cav_f[idx],
                    tags[idx],
                    lip_masks[idx],
                    areola_masks[idx],
                    detail_masks[idx],
                    int(clamp(ao_m[idx] * 255.0, 0.0, 255.0)),
                    flags[idx],
                )
            )
        for q in quads:
            out.write(struct.pack("<4I", q[0], q[1], q[2], q[3]))
        for t in tris:
            out.write(struct.pack("<3I", t[0], t[1], t[2]))

    lip_cnt = sum(1 for x in lip_masks if x > 20)
    areola_cnt = sum(1 for x in areola_masks if x > 20)
    brow_cnt = sum(1 for x in detail_masks if (x & 0xF) > 2)
    nail_cnt = sum(1 for x in detail_masks if ((x >> 4) & 0xF) > 2)
    mouth_culled = sum(1 for x in flags if x == 1)
    print(
        f"Baked ALMOST02: {len(new_verts)} verts, {len(quads)} quads ({OUT.stat().st_size/1024:.1f} KB) | "
        f"lips={lip_cnt} areola={areola_cnt} brow/lash={brow_cnt} nails={nail_cnt} inner_mouth={mouth_culled} | "
        f"ao_range=[{min(ao_f):.2f}, {max(ao_f):.2f}]"
    )


if __name__ == "__main__":
    main()
