use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;

static HM08_BYTES: &[u8] = include_bytes!("../assets/anatomy/hm08_body.bin");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FigureSex {
    Female,
    Male,
}

impl FigureSex {
    pub fn label(self) -> &'static str {
        match self {
            Self::Female => "Female",
            Self::Male => "Male",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PairMode {
    FemaleMale,
    FemaleFemale,
    MaleMale,
}

impl PairMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::FemaleMale => "F + M",
            Self::FemaleFemale => "F + F",
            Self::MaleMale => "M + M",
        }
    }

    pub fn morphs(self) -> (f32, f32) {
        match self {
            Self::FemaleMale => (0.0, 1.0),
            Self::FemaleFemale => (0.0, 0.0),
            Self::MaleMale => (1.0, 1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderMode {
    Skin,      // Realistic sculpted 3D skin with PBR + SSS + micro-pore texture & tactile dent
    Veil,      // Hybrid: realistic sculpted skin + floating luminous particles peeling under touch
    Particles, // Pure ultra-dense 120k–320k GPU particle constellation
}

impl RenderMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Skin => "Skin",
            Self::Veil => "Veil",
            Self::Particles => "Particles",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkinTone {
    Porcelain,
    WarmOlive,
    GoldenBronze,
    DeepUmber,
}

impl SkinTone {
    pub const ALL: [SkinTone; 4] = [
        Self::Porcelain,
        Self::WarmOlive,
        Self::GoldenBronze,
        Self::DeepUmber,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Porcelain => "Ivory",
            Self::WarmOlive => "Olive",
            Self::GoldenBronze => "Bronze",
            Self::DeepUmber => "Umber",
        }
    }

    /// Returns (albedo_linear, subsurface_tint_linear, preview_srgb)
    pub fn colors(self) -> ([f32; 3], [f32; 3], [u8; 3]) {
        match self {
            Self::Porcelain => ([0.62, 0.42, 0.34], [0.85, 0.24, 0.17], [228, 190, 174]),
            Self::WarmOlive => ([0.44, 0.27, 0.19], [0.76, 0.20, 0.12], [194, 146, 120]),
            Self::GoldenBronze => ([0.29, 0.16, 0.10], [0.64, 0.16, 0.08], [156, 108, 82]),
            Self::DeepUmber => ([0.14, 0.075, 0.052], [0.46, 0.11, 0.06], [104, 68, 54]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DensityPreset {
    Whisper, // 120,000 particles
    Velvet,  // 200,000 particles
    Marble,  // 320,000 particles
}

impl DensityPreset {
    pub fn count(self) -> usize {
        match self {
            Self::Whisper => 120_000,
            Self::Velvet => 200_000,
            Self::Marble => 320_000,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Whisper => "120k",
            Self::Velvet => "200k",
            Self::Marble => "320k",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormKind {
    Body,      // 1: Full standing figure
    Face,      // 2: Close-up portrait: face, eyelids, lips, jaw & collarbone
    Lips,      // 3: Macro lips & chin study
    Torso,     // 4: Collarbone, chest / breasts / pectorals & waist
    Back,      // 5: Rear 3/4 view: nape, scapulae, spinal furrow & lower back
    Hips,      // 6: Waist, iliac crest, hips, glutes & upper thighs
    Hand,      // 7: Close-up sculpted 5-finger hand & wrist
    AlmostTwo, // 8: Two complete figures facing each other centimeters apart
    Cloud,     // 9: Loose drifting spiral galaxy
}

impl FormKind {
    pub const ALL: [FormKind; 9] = [
        Self::Body,
        Self::Face,
        Self::Lips,
        Self::Torso,
        Self::Back,
        Self::Hips,
        Self::Hand,
        Self::AlmostTwo,
        Self::Cloud,
    ];

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Body => "Body",
            Self::Face => "Face",
            Self::Lips => "Lips",
            Self::Torso => "Torso",
            Self::Back => "Back",
            Self::Hips => "Hips",
            Self::Hand => "Hand",
            Self::AlmostTwo => "Almost",
            Self::Cloud => "Cloud",
        }
    }

    /// Optimal camera framing (target, yaw, pitch, distance) calibrated directly to hm08 normalized coordinates
    /// (hm08 spans y in [-0.86, +0.86]: head ~0.73, chest ~0.41, waist ~0.22, hips ~0.0, hands ~(-0.47, -0.02, 0.04))
    pub fn default_camera(self) -> (Vec3, f32, f32, f32) {
        match self {
            Self::Body => (Vec3::new(0.0, 0.03, 0.0), 0.24, 0.04, 2.86),
            Self::Face => (Vec3::new(0.0, 0.72, 0.03), 0.22, 0.04, 0.50),
            Self::Lips => (Vec3::new(0.0, 0.682, 0.085), 0.16, 0.02, 0.24),
            Self::Torso => (Vec3::new(0.0, 0.36, 0.02), 0.28, 0.06, 0.90),
            Self::Back => (
                Vec3::new(0.0, 0.28, -0.02),
                std::f32::consts::PI - 0.26,
                0.05,
                0.94,
            ),
            Self::Hips => (Vec3::new(0.0, -0.02, 0.0), 0.32, 0.06, 0.94),
            Self::Hand => (Vec3::new(-0.46, -0.01, 0.02), -0.18, 0.22, 0.38),
            Self::AlmostTwo => (Vec3::new(0.0, 0.34, 0.0), 0.14, 0.04, 1.98),
            Self::Cloud => (Vec3::new(0.0, 0.0, 0.0), 0.20, 0.08, 2.25),
        }
    }
}

/// GPU vertex for the realistic subdivided skin mesh (`skin.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SkinVertex {
    pub pos_breath: [f32; 4], // xyz position, w = anatomical breath weight (0..1)
    pub normal_tag: [f32; 4], // xyz smooth normal, w = part tag (0=skin, 1=eye, 2=lip_factor)
    pub uv_extra: [f32; 4],   // xy uv, z = curvature/cavity, w = local softness
}

/// GPU target sample for particle constellation & Hybrid Veil (`sim.wgsl` + `render.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TargetParticle {
    pub pos_breath: [f32; 4],  // xyz rest position, w = breath weight
    pub normal_curv: [f32; 4], // xyz exact surface normal, w = landmark accent
    pub color_size: [f32; 4],  // rgb base tint, a = base point size
}

/// Live GPU particle state integrated every frame in `sim.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SimParticle {
    pub pos_warmth: [f32; 4], // xyz current world position, w = lingering body-heat warmth
    pub vel_phase: [f32; 4],  // xyz velocity, w = deterministic phase 0..1
    pub prev_pos: [f32; 4],   // xyz morph origin snapshot, w = ripple energy
}

/// Pre-subdivided (~54k vertices, ~108k triangles) shared-topology Female & Male artist human mesh.
pub struct SubdividedAnatomy {
    pub female_pos: Vec<Vec3>,
    pub male_pos: Vec<Vec3>,
    pub female_sculpt: Vec<Vec3>,
    pub male_sculpt: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub tags: Vec<u8>, // 0 = skin body, 1 = eye globe
    pub indices: Vec<u32>,
}

#[derive(Clone, Copy)]
struct BaseVert {
    fp: Vec3,
    mp: Vec3,
    fd: Vec3,
    md: Vec3,
    uv: Vec2,
    tag: u8,
}

impl BaseVert {
    fn avg4(a: Self, b: Self, c: Self, d: Self) -> Self {
        Self {
            fp: (a.fp + b.fp + c.fp + d.fp) * 0.25,
            mp: (a.mp + b.mp + c.mp + d.mp) * 0.25,
            fd: (a.fd + b.fd + c.fd + d.fd) * 0.25,
            md: (a.md + b.md + c.md + d.md) * 0.25,
            uv: (a.uv + b.uv + c.uv + d.uv) * 0.25,
            tag: a.tag,
        }
    }
    fn avg2(a: Self, b: Self) -> Self {
        Self {
            fp: (a.fp + b.fp) * 0.5,
            mp: (a.mp + b.mp) * 0.5,
            fd: (a.fd + b.fd) * 0.5,
            md: (a.md + b.md) * 0.5,
            uv: (a.uv + b.uv) * 0.5,
            tag: a.tag,
        }
    }
}

impl SubdividedAnatomy {
    /// Parses embedded `hm08_body.bin` and applies 1 level of smooth Catmull-Clark subdivision
    /// (13,518 quads -> 54,072 silky smooth quads = 108,144 triangles) in ~12 ms.
    pub fn load_embedded() -> Self {
        let bytes = HM08_BYTES;
        assert!(
            bytes.len() > 20 && &bytes[0..8] == b"ALMOST01",
            "Invalid hm08_body.bin magic"
        );

        let read_u32 =
            |off: usize| -> u32 { u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) };
        let read_f32 =
            |off: usize| -> f32 { f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) };

        let v_count = read_u32(8) as usize;
        let q_count = read_u32(12) as usize;
        let _t_count = read_u32(16) as usize;

        let mut base_verts = Vec::with_capacity(v_count);
        let mut cursor = 20;
        for _ in 0..v_count {
            let fp = Vec3::new(read_f32(cursor), read_f32(cursor + 4), read_f32(cursor + 8));
            let mp = Vec3::new(
                read_f32(cursor + 12),
                read_f32(cursor + 16),
                read_f32(cursor + 20),
            );
            let fd = Vec3::new(
                read_f32(cursor + 24),
                read_f32(cursor + 28),
                read_f32(cursor + 32),
            );
            let md = Vec3::new(
                read_f32(cursor + 36),
                read_f32(cursor + 40),
                read_f32(cursor + 44),
            );
            let uv = Vec2::new(read_f32(cursor + 48), read_f32(cursor + 52));
            let tag = bytes[cursor + 56];
            cursor += 60;
            base_verts.push(BaseVert {
                fp,
                mp,
                fd,
                md,
                uv,
                tag,
            });
        }

        let mut quads = Vec::with_capacity(q_count);
        for _ in 0..q_count {
            let q = [
                read_u32(cursor) as usize,
                read_u32(cursor + 4) as usize,
                read_u32(cursor + 8) as usize,
                read_u32(cursor + 12) as usize,
            ];
            cursor += 16;
            quads.push(q);
        }

        // --- Catmull-Clark Subdivision (Level 1) ---
        // 1. Face points (one per quad)
        let mut face_pts = Vec::with_capacity(q_count);
        for q in &quads {
            face_pts.push(BaseVert::avg4(
                base_verts[q[0]],
                base_verts[q[1]],
                base_verts[q[2]],
                base_verts[q[3]],
            ));
        }

        // 2. Edge adjacency map: (min(a,b), max(a,b)) -> (edge_idx, face0, Option<face1>)
        let mut edge_map: HashMap<(usize, usize), (usize, usize, Option<usize>)> =
            HashMap::with_capacity(q_count * 2);
        let mut edges: Vec<(usize, usize, usize, Option<usize>)> = Vec::with_capacity(q_count * 2);
        let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); v_count];
        let mut vert_edges: Vec<Vec<usize>> = vec![Vec::new(); v_count];

        for (fi, q) in quads.iter().enumerate() {
            for k in 0..4 {
                let a = q[k];
                let b = q[(k + 1) % 4];
                vert_faces[a].push(fi);
                let key = if a < b { (a, b) } else { (b, a) };
                if let Some(entry) = edge_map.get_mut(&key) {
                    entry.2 = Some(fi);
                    edges[entry.0].3 = Some(fi);
                } else {
                    let ei = edges.len();
                    edge_map.insert(key, (ei, fi, None));
                    edges.push((key.0, key.1, fi, None));
                    vert_edges[key.0].push(ei);
                    vert_edges[key.1].push(ei);
                }
            }
        }

        // 3. Edge points
        let mut edge_pts = Vec::with_capacity(edges.len());
        for &(a, b, f0, f1_opt) in &edges {
            if let Some(f1) = f1_opt {
                edge_pts.push(BaseVert::avg4(
                    base_verts[a],
                    base_verts[b],
                    face_pts[f0],
                    face_pts[f1],
                ));
            } else {
                edge_pts.push(BaseVert::avg2(base_verts[a], base_verts[b]));
            }
        }

        // 4. Updated original vertices via Catmull-Clark stencil: (F + 2R + (n-3)P) / n
        let mut new_orig = Vec::with_capacity(v_count);
        for vi in 0..v_count {
            let p = base_verts[vi];
            let fs = &vert_faces[vi];
            let es = &vert_edges[vi];
            let is_boundary = es.iter().any(|&ei| edges[ei].3.is_none());

            if is_boundary || fs.len() < 3 || es.len() != fs.len() {
                new_orig.push(p);
                continue;
            }
            let n = fs.len() as f32;
            let mut f_fp = Vec3::ZERO;
            let mut f_mp = Vec3::ZERO;
            let mut f_fd = Vec3::ZERO;
            let mut f_md = Vec3::ZERO;
            for &fi in fs {
                f_fp += face_pts[fi].fp;
                f_mp += face_pts[fi].mp;
                f_fd += face_pts[fi].fd;
                f_md += face_pts[fi].md;
            }
            f_fp /= n;
            f_mp /= n;
            f_fd /= n;
            f_md /= n;

            let mut r_fp = Vec3::ZERO;
            let mut r_mp = Vec3::ZERO;
            let mut r_fd = Vec3::ZERO;
            let mut r_md = Vec3::ZERO;
            for &ei in es {
                let (ea, eb, _, _) = edges[ei];
                let mid = BaseVert::avg2(base_verts[ea], base_verts[eb]);
                r_fp += mid.fp;
                r_mp += mid.mp;
                r_fd += mid.fd;
                r_md += mid.md;
            }
            r_fp /= n;
            r_mp /= n;
            r_fd /= n;
            r_md /= n;

            new_orig.push(BaseVert {
                fp: (f_fp + 2.0 * r_fp + (n - 3.0) * p.fp) / n,
                mp: (f_mp + 2.0 * r_mp + (n - 3.0) * p.mp) / n,
                fd: (f_fd + 2.0 * r_fd + (n - 3.0) * p.fd) / n,
                md: (f_md + 2.0 * r_md + (n - 3.0) * p.md) / n,
                uv: p.uv,
                tag: p.tag,
            });
        }

        // 5. Assemble subdivided vertex arrays & triangulate every child quad cleanly
        let face_offset = v_count;
        let edge_offset = v_count + face_pts.len();
        let total_v = edge_offset + edge_pts.len();

        let mut female_pos = Vec::with_capacity(total_v);
        let mut male_pos = Vec::with_capacity(total_v);
        let mut female_sculpt = Vec::with_capacity(total_v);
        let mut male_sculpt = Vec::with_capacity(total_v);
        let mut uvs = Vec::with_capacity(total_v);
        let mut tags = Vec::with_capacity(total_v);

        for v in new_orig.into_iter().chain(face_pts).chain(edge_pts) {
            female_pos.push(v.fp);
            male_pos.push(v.mp);
            female_sculpt.push(v.fd);
            male_sculpt.push(v.md);
            uvs.push(v.uv);
            tags.push(v.tag);
        }

        let mut indices = Vec::with_capacity(q_count * 4 * 6);
        let edge_idx = |a: usize, b: usize| -> u32 {
            let key = if a < b { (a, b) } else { (b, a) };
            (edge_offset + edge_map[&key].0) as u32
        };

        for (fi, q) in quads.iter().enumerate() {
            let f_vi = (face_offset + fi) as u32;
            let v0 = q[0] as u32;
            let v1 = q[1] as u32;
            let v2 = q[2] as u32;
            let v3 = q[3] as u32;
            let e01 = edge_idx(q[0], q[1]);
            let e12 = edge_idx(q[1], q[2]);
            let e23 = edge_idx(q[2], q[3]);
            let e30 = edge_idx(q[3], q[0]);

            // 4 sub-quads -> 8 triangles with consistent outward CCW winding
            let sub_quads = [
                [v0, e01, f_vi, e30],
                [e01, v1, e12, f_vi],
                [f_vi, e12, v2, e23],
                [e30, f_vi, e23, v3],
            ];
            for sq in sub_quads {
                indices.extend_from_slice(&[sq[0], sq[1], sq[2], sq[0], sq[2], sq[3]]);
            }
        }

        Self {
            female_pos,
            male_pos,
            female_sculpt,
            male_sculpt,
            uvs,
            tags,
            indices,
        }
    }

    /// Evaluates blended vertex positions, smooth normals, and anatomical attributes for a single figure.
    /// `sex_morph`: 0.0 = Female .. 1.0 = Male
    /// `sculpt_tone`: 0.0 = soft .. 1.0 = sculpted/athletic
    pub fn build_single_mesh(
        &self,
        sex_morph: f32,
        sculpt_tone: f32,
    ) -> (Vec<SkinVertex>, Vec<u32>) {
        let m = sex_morph.clamp(0.0, 1.0);
        let t = sculpt_tone.clamp(0.0, 1.0) * 0.72;
        let n = self.female_pos.len();

        let positions: Vec<Vec3> = (0..n)
            .into_par_iter()
            .map(|i| {
                let fp = self.female_pos[i] + self.female_sculpt[i] * t;
                let mp = self.male_pos[i] + self.male_sculpt[i] * t;
                fp.lerp(mp, m)
            })
            .collect();

        let normals = compute_smooth_normals(&positions, &self.indices);
        let vertices =
            build_skin_vertices(&positions, &normals, &self.uvs, &self.tags, Vec3::ZERO, 0.0);
        (vertices, self.indices.clone())
    }

    /// Builds either a single figure or the intimate Two-Figure ("Almost") composition
    /// where two sculpted humans stand centimeters apart facing each other.
    pub fn build_scene_mesh(
        &self,
        form: FormKind,
        sex_morph: f32,
        sculpt_tone: f32,
        pair_mode: PairMode,
    ) -> (Vec<SkinVertex>, Vec<u32>) {
        if form != FormKind::AlmostTwo {
            return self.build_single_mesh(sex_morph, sculpt_tone);
        }

        let (m_left, m_right) = pair_mode.morphs();
        let (v_l, i_l) = self.build_transformed_figure(
            m_left,
            sculpt_tone,
            Vec3::new(-0.22, 0.0, 0.0),
            1.28, // Left figure faces gently right (+X) toward the right figure
        );
        let (v_r, i_r) = self.build_transformed_figure(
            m_right,
            sculpt_tone,
            Vec3::new(0.22, 0.0, 0.0),
            -1.28, // Right figure faces gently left (-X) toward the left figure
        );

        let offset = v_l.len() as u32;
        let mut verts = v_l;
        verts.extend(v_r);
        let mut inds = i_l;
        inds.extend(i_r.into_iter().map(|idx| idx + offset));
        (verts, inds)
    }

    fn build_transformed_figure(
        &self,
        sex_morph: f32,
        sculpt_tone: f32,
        translate: Vec3,
        yaw: f32,
    ) -> (Vec<SkinVertex>, Vec<u32>) {
        let m = sex_morph.clamp(0.0, 1.0);
        let t = sculpt_tone.clamp(0.0, 1.0) * 0.72;
        let (sy, cy) = yaw.sin_cos();
        let n = self.female_pos.len();

        let positions: Vec<Vec3> = (0..n)
            .into_par_iter()
            .map(|i| {
                let fp = self.female_pos[i] + self.female_sculpt[i] * t;
                let mp = self.male_pos[i] + self.male_sculpt[i] * t;
                let p = fp.lerp(mp, m);
                // Rotate around Y so +Z turns toward +X when yaw > 0
                Vec3::new(p.x * cy + p.z * sy, p.y, -p.x * sy + p.z * cy) + translate
            })
            .collect();

        let normals = compute_smooth_normals(&positions, &self.indices);
        let vertices =
            build_skin_vertices(&positions, &normals, &self.uvs, &self.tags, translate, yaw);
        (vertices, self.indices.clone())
    }

    /// Area-weighted barycentric sampling directly across all 108,144 smooth artist triangles!
    /// Produces realistic high-density constellations with exact anatomical contours, lips, eyes,
    /// clavicles, hands, and feet.
    pub fn sample_particles(
        &self,
        form: FormKind,
        sex_morph: f32,
        sculpt_tone: f32,
        pair_mode: PairMode,
        skin_tone: SkinTone,
        count: usize,
    ) -> Vec<TargetParticle> {
        if form == FormKind::Cloud {
            return generate_drift_cloud(count);
        }

        let (verts, indices) = self.build_scene_mesh(form, sex_morph, sculpt_tone, pair_mode);
        let tri_count = indices.len() / 3;
        let (albedo, sss, _) = skin_tone.colors();

        // Build cumulative area table, excluding hidden internal mouth cavity & eye globes
        // so Pure Constellation mode shows a clean, breathtaking external human sculpture!
        let mut cdf = Vec::with_capacity(tri_count);
        let mut total = 0.0_f32;
        for t in 0..tri_count {
            let v0 = &verts[indices[t * 3] as usize];
            let v1 = &verts[indices[t * 3 + 1] as usize];
            let v2 = &verts[indices[t * 3 + 2] as usize];

            // Skip internal eye globes & interior mouth-bag cavity (tagged as -1.0)
            if v0.normal_tag[3] < -0.5 || (v0.normal_tag[3] - 1.0).abs() < 0.25 {
                cdf.push(total);
                continue;
            }

            let p0 = Vec3::from_slice(&v0.pos_breath[0..3]);
            let p1 = Vec3::from_slice(&v1.pos_breath[0..3]);
            let p2 = Vec3::from_slice(&v2.pos_breath[0..3]);
            let area = (p1 - p0).cross(p2 - p0).length() * 0.5;

            let mid_y = (p0.y + p1.y + p2.y) / 3.0;
            let boost = if mid_y > 0.62 {
                2.2
            } else if v0.normal_tag[3] > 1.5 {
                2.6
            } else if form == FormKind::Hand && p0.x < -0.34 {
                3.5
            } else {
                1.0
            };

            total += area * boost;
            cdf.push(total);
        }

        let warm_base = Vec3::new(
            (albedo[0].powf(1.0 / 2.2) * 1.12).min(1.0),
            (albedo[1].powf(1.0 / 2.2) * 1.08).min(1.0),
            (albedo[2].powf(1.0 / 2.2) * 1.05).min(1.0),
        );
        let rose_lip = Vec3::new(0.98, 0.42, 0.50);
        let cool_shadow = Vec3::new(0.36, 0.48, 0.74);
        let sss_warm = Vec3::from_array(sss);

        (0..count)
            .into_par_iter()
            .map(|i| {
                let mut s = (i as u32)
                    .wrapping_mul(2654435761)
                    .wrapping_add(0x9e37_79b9);
                let mut rand = || -> f32 {
                    s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                    (s >> 8) as f32 * (1.0 / 16_777_216.0)
                };

                let target_a = rand() * total;
                let tri_idx = match cdf.binary_search_by(|a| {
                    a.partial_cmp(&target_a).unwrap_or(std::cmp::Ordering::Less)
                }) {
                    Ok(idx) | Err(idx) => idx.min(tri_count - 1),
                };

                let v0 = &verts[indices[tri_idx * 3] as usize];
                let v1 = &verts[indices[tri_idx * 3 + 1] as usize];
                let v2 = &verts[indices[tri_idx * 3 + 2] as usize];

                let r1 = rand().sqrt();
                let r2 = rand();
                let u = 1.0 - r1;
                let v = r1 * (1.0 - r2);
                let w = r1 * r2;

                let p = Vec3::from_slice(&v0.pos_breath[0..3]) * u
                    + Vec3::from_slice(&v1.pos_breath[0..3]) * v
                    + Vec3::from_slice(&v2.pos_breath[0..3]) * w;
                let n = (Vec3::from_slice(&v0.normal_tag[0..3]) * u
                    + Vec3::from_slice(&v1.normal_tag[0..3]) * v
                    + Vec3::from_slice(&v2.normal_tag[0..3]) * w)
                    .normalize_or_zero();

                let breath = v0.pos_breath[3] * u + v1.pos_breath[3] * v + v2.pos_breath[3] * w;
                let tag = v0.normal_tag[3];
                let curv = v0.uv_extra[2] * u + v1.uv_extra[2] * v + v2.uv_extra[2] * w;

                // Natural sculptural lighting tint
                let key = Vec3::new(0.42, 0.56, 0.70).normalize();
                let wrap = (n.dot(key) * 0.5 + 0.5).clamp(0.0, 1.0);
                let mut col = cool_shadow.lerp(warm_base, 0.30 + wrap * 0.70)
                    + sss_warm * (1.0 - wrap) * 0.14;
                let mut landmark = curv * 0.45;
                let mut size = 0.82 + curv * 0.35;

                if (tag - 1.0).abs() < 0.25 {
                    // Subtle luminous dark iris/eyelid shimmer
                    col = Vec3::new(0.86, 0.84, 0.90);
                    landmark = 0.55;
                } else if tag > 1.5 {
                    // Delicate rose-tinted lips
                    col = col.lerp(rose_lip, 0.65);
                    landmark = 0.78;
                    size += 0.22;
                }

                TargetParticle {
                    pos_breath: [p.x, p.y, p.z, breath],
                    normal_curv: [n.x, n.y, n.z, landmark],
                    color_size: [col.x, col.y, col.z, size],
                }
            })
            .collect()
    }
}

fn compute_smooth_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for tri in indices.as_chunks::<3>().0 {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        let n = (positions[i1] - positions[i0]).cross(positions[i2] - positions[i0]);
        normals[i0] += n;
        normals[i1] += n;
        normals[i2] += n;
    }
    for n in &mut normals {
        *n = n.normalize_or_zero();
    }
    normals
}

fn build_skin_vertices(
    positions: &[Vec3],
    normals: &[Vec3],
    uvs: &[Vec2],
    tags: &[u8],
    translate: Vec3,
    yaw: f32,
) -> Vec<SkinVertex> {
    let (sy, cy) = (-yaw).sin_cos();
    (0..positions.len())
        .into_par_iter()
        .map(|i| {
            let p = positions[i];
            let n = normals[i];
            // Un-transform back to canonical local body coords for exact anatomical landmarks
            let d = p - translate;
            let lp = Vec3::new(d.x * cy + d.z * sy, d.y, -d.x * sy + d.z * cy);

            // Breath weight strongest over chest, ribcage, clavicles & upper abdomen
            let chest_y = (-((lp.y - 0.37) / 0.19).powi(2)).exp();
            let torso_x = (-((lp.x) / 0.24).powi(2)).exp();
            let breath = (chest_y * torso_x).clamp(0.0, 1.0);

            // Detect hidden internal mouth-cavity bag (behind outer lips inside head)
            let n_local = Vec3::new(n.x * cy + n.z * sy, n.y, -n.x * sy + n.z * cy);
            let is_inner_mouth = tags[i] == 0
                && lp.y > 0.635
                && lp.y < 0.725
                && lp.x.abs() < 0.044
                && lp.z > -0.02
                && lp.z < 0.068
                && n_local.z < 0.15;

            // Identify outer sculpted lips in local hm08 head coordinates
            let is_lip = !is_inner_mouth
                && tags[i] == 0
                && lp.y > 0.668
                && lp.y < 0.706
                && lp.z > 0.062
                && lp.x.abs() < 0.032;

            let tag_f = if tags[i] == 1 {
                1.0
            } else if is_inner_mouth {
                -1.0
            } else if is_lip {
                2.0
            } else {
                0.0
            };

            // Local softness map (cheek/chest/belly/thigh softer, collarbone/brow/shins firmer)
            let softness = if lp.y > 0.56 {
                0.42
            } else if lp.y > 0.02 {
                0.78
            } else if lp.y > -0.35 {
                0.82
            } else {
                0.38
            };

            // Subtle upward/rim curvature cue
            let curv = (1.0 - n.y.abs() * 0.5).clamp(0.0, 1.0) * 0.4;

            SkinVertex {
                pos_breath: [p.x, p.y, p.z, breath],
                normal_tag: [n.x, n.y, n.z, tag_f],
                uv_extra: [uvs[i].x, uvs[i].y, curv, softness],
            }
        })
        .collect()
}

fn generate_drift_cloud(count: usize) -> Vec<TargetParticle> {
    (0..count)
        .into_par_iter()
        .map(|idx| {
            let mut s = (idx as u32).wrapping_mul(747796405) ^ 0x9999;
            let mut rand = || -> f32 {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (s >> 8) as f32 * (1.0 / 16_777_216.0)
            };
            let t = idx as f32 / count as f32;
            let arm = (idx % 3) as f32 * (std::f32::consts::TAU / 3.0);
            let angle = t * std::f32::consts::TAU * 2.8 + arm + (rand() * 2.0 - 1.0) * 0.65;
            let radius = 0.06 + rand().powf(0.72) * 0.96;

            let tx = angle.cos() * radius;
            let ty = (t - 0.5) * 1.55 + (rand() * 2.0 - 1.0) * 0.28;
            let tz = angle.sin() * radius * 0.72 + (rand() * 2.0 - 1.0) * 0.34;

            let x = tx * 0.78 + ty * 0.46;
            let y = -tx * 0.38 + ty * 0.84;
            let z = tz;
            let p = rand();
            let col = [0.68 + p * 0.26, 0.58 + p * 0.22, 0.72 + (1.0 - p) * 0.22];
            let n = Vec3::new(x, y, z).normalize_or_zero();
            TargetParticle {
                pos_breath: [x, y, z, 0.4],
                normal_curv: [n.x, n.y, n.z, p * 0.5],
                color_size: [col[0], col[1], col[2], 0.7 + p * 0.6],
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subdivided_hm08_has_over_100k_triangles_and_distinct_sex_proportions() {
        let anat = SubdividedAnatomy::load_embedded();
        assert!(
            anat.indices.len() / 3 > 100_000,
            "Expected >100k smooth triangles"
        );

        let (f_verts, _) = anat.build_single_mesh(0.0, 0.35);
        let (m_verts, _) = anat.build_single_mesh(1.0, 0.35);

        let max_y = |vs: &[SkinVertex]| vs.iter().map(|v| v.pos_breath[1]).fold(-9.0_f32, f32::max);
        let width_band = |vs: &[SkinVertex], y0: f32, y1: f32| {
            vs.iter()
                .filter(|v| v.pos_breath[1] >= y0 && v.pos_breath[1] <= y1)
                .map(|v| v.pos_breath[0].abs())
                .fold(0.0_f32, f32::max)
        };

        assert!(
            max_y(&m_verts) > max_y(&f_verts),
            "Male figure stands slightly taller naturally"
        );
        assert!(
            width_band(&m_verts, 0.42, 0.54) > width_band(&f_verts, 0.42, 0.54),
            "Male shoulders should be broader than Female"
        );
    }

    #[test]
    fn barycentric_particles_are_finite_with_unit_normals() {
        let anat = SubdividedAnatomy::load_embedded();
        let pts = anat.sample_particles(
            FormKind::Body,
            0.0,
            0.3,
            PairMode::FemaleMale,
            SkinTone::WarmOlive,
            4000,
        );
        assert_eq!(pts.len(), 4000);
        for p in &pts {
            assert!(p.pos_breath[0].is_finite() && p.pos_breath[1].is_finite());
            let n = Vec3::from_slice(&p.normal_curv[0..3]);
            assert!(n.length() > 0.5);
        }
    }
}
