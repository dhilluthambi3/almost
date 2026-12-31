#!/usr/bin/env python3
"""
Bakes MakeHuman hm08 CC0 body geometry (`g body` + eye globes) and Female/Male/Athletic
macro morph targets into a compact binary file `assets/anatomy/hm08_body.bin` (~950 KB)
embedded directly into the standalone Omarchy Rust binary.

Binary format (little-endian):
  Magic: b"ALMOST01" (8 bytes)
  u32 vertex_count
  u32 quad_count
  u32 tri_count (for any non-quad faces)
  For each vertex (vertex_count):
    f32x3 female_pos  (normalized height ~1.72, centered y=0, facing +Z)
    f32x3 male_pos
    f32x3 female_sculpt_delta (athletic/curvy refinement)
    f32x3 male_sculpt_delta   (athletic/muscular refinement)
    f32x2 uv
    u8    part_tag (0=body, 1=eye_globe)
    u8[3] pad
  Quads: u32x4 * quad_count
  Tris:  u32x3 * tri_count
"""

import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ANAT = ROOT / "assets" / "anatomy"


def load_obj(path: Path):
    verts = []
    uvs = []
    faces = []  # list of (group_name, [(v_idx, vt_idx), ...])
    cur_group = "none"
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            if line.startswith("g "):
                cur_group = line[2:].strip()
            elif line.startswith("v "):
                parts = line.split()
                verts.append([float(parts[1]), float(parts[2]), float(parts[3])])
            elif line.startswith("vt "):
                parts = line.split()
                uvs.append([float(parts[1]), float(parts[2])])
            elif line.startswith("f "):
                if cur_group in ("body", "helper-l-eye", "helper-r-eye"):
                    tokens = line.split()[1:]
                    poly = []
                    for tok in tokens:
                        sp = tok.split("/")
                        vi = int(sp[0]) - 1
                        vti = int(sp[1]) - 1 if len(sp) > 1 and sp[1] else 0
                        poly.append((vi, vti))
                    faces.append((cur_group, poly))
    return verts, uvs, faces


def load_target(path: Path, n_verts: int):
    deltas = [[0.0, 0.0, 0.0] for _ in range(n_verts)]
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split()
            if len(parts) >= 4:
                idx = int(parts[0])
                if 0 <= idx < n_verts:
                    deltas[idx] = [float(parts[1]), float(parts[2]), float(parts[3])]
    return deltas


def add_weighted(base, target_list):
    out = [[v[0], v[1], v[2]] for v in base]
    for deltas, weight in target_list:
        for i, d in enumerate(deltas):
            out[i][0] += d[0] * weight
            out[i][1] += d[1] * weight
            out[i][2] += d[2] * weight
    return out


def main():
    base_v, uvs, faces = load_obj(ANAT / "base.obj")
    n = len(base_v)

    # Universal young adult Female & Male blended smoothly from MakeHuman's 3 CC0 macro targets
    f_cauc = load_target(ANAT / "female_base.target", n)
    f_af = load_target(ANAT / "female_af.target", n)
    f_as = load_target(ANAT / "female_as.target", n)
    f_ath = load_target(ANAT / "female_athletic.target", n)

    m_cauc = load_target(ANAT / "male_base.target", n)
    m_af = load_target(ANAT / "male_af.target", n)
    m_as = load_target(ANAT / "male_as.target", n)
    m_ath = load_target(ANAT / "male_athletic.target", n)

    female_v = add_weighted(base_v, [(f_cauc, 0.45), (f_as, 0.30), (f_af, 0.25)])
    male_v = add_weighted(base_v, [(m_cauc, 0.45), (m_as, 0.30), (m_af, 0.25)])

    # Compact only referenced vertices (g body + eye globes)
    remap = {}
    new_verts = []  # (orig_v, vt, part_tag)
    quads = []
    tris = []

    for grp, poly in faces:
        tag = 0 if grp == "body" else 1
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

    # Compute normalization from Female body bounds (height = 1.72 units, centered at y=0, z centered)
    ys = [female_v[vi][1] for vi, _, tag in new_verts if tag == 0]
    zs = [female_v[vi][2] for vi, _, tag in new_verts if tag == 0]
    y_min, y_max = min(ys), max(ys)
    y_mid = 0.5 * (y_min + y_max)
    z_mid = 0.5 * (min(zs) + max(zs))
    scale = 1.72 / max(1e-5, y_max - y_min)

    # Align Male soles to the exact same floor y_min so Male stands slightly taller naturally (~1.81)
    m_ys = [male_v[vi][1] for vi, _, tag in new_verts if tag == 0]
    m_y_min = min(m_ys)
    m_y_offset = (y_min - m_y_min)

    def norm_pt(v, extra_y=0.0):
        return [
            v[0] * scale,
            (v[1] + extra_y - y_mid) * scale,
            (v[2] - z_mid) * scale,
        ]

    def norm_delta(d):
        return [d[0] * scale, d[1] * scale, d[2] * scale]

    out_path = ANAT / "hm08_body.bin"
    with out_path.open("wb") as out:
        out.write(b"ALMOST01")
        out.write(struct.pack("<III", len(new_verts), len(quads), len(tris)))
        for vi, vti, tag in new_verts:
            fp = norm_pt(female_v[vi])
            mp = norm_pt(male_v[vi], m_y_offset)
            fd = norm_delta(f_ath[vi])
            md = norm_delta(m_ath[vi])
            uv = uvs[vti] if 0 <= vti < len(uvs) else [0.5, 0.5]
            out.write(
                struct.pack(
                    "<3f3f3f3f2fB3x",
                    fp[0], fp[1], fp[2],
                    mp[0], mp[1], mp[2],
                    fd[0], fd[1], fd[2],
                    md[0], md[1], md[2],
                    uv[0], uv[1],
                    tag,
                )
            )
        for q in quads:
            out.write(struct.pack("<4I", q[0], q[1], q[2], q[3]))
        for t in tris:
            out.write(struct.pack("<3I", t[0], t[1], t[2]))

    print(
        f"Baked {out_path.name}: {len(new_verts)} verts, {len(quads)} quads, {len(tris)} tris "
        f"({out_path.stat().st_size / 1024:.1f} KB), scale={scale:.5f}"
    )


if __name__ == "__main__":
    main()
