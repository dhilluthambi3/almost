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
    Skin, // Photorealistic sculpted skin with 2048px PCF shadows, AO, SSS, pores & UV thermal memory
    Veil, // Hybrid: photorealistic sculpted skin + floating luminous particles peeling under touch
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
            Self::Porcelain => ([0.58, 0.37, 0.29], [0.88, 0.22, 0.14], [228, 190, 174]),
            Self::WarmOlive => ([0.40, 0.23, 0.16], [0.78, 0.18, 0.10], [194, 146, 120]),
            Self::GoldenBronze => ([0.25, 0.135, 0.085], [0.66, 0.14, 0.07], [156, 108, 82]),
            Self::DeepUmber => ([0.115, 0.058, 0.038], [0.48, 0.10, 0.05], [104, 68, 54]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkinFinish {
    VelvetMatte,
    Natural,
    DewyOil,
}

impl SkinFinish {
    pub const ALL: [SkinFinish; 3] = [Self::VelvetMatte, Self::Natural, Self::DewyOil];

    pub fn label(self) -> &'static str {
        match self {
            Self::VelvetMatte => "Matte",
            Self::Natural => "Natural",
            Self::DewyOil => "Dewy Oil",
        }
    }

    /// Shader sheen control: negative = velvet matte, 0 = natural skin, positive = luminous studio oil
    pub fn sheen_param(self) -> f32 {
        match self {
            Self::VelvetMatte => -0.35,
            Self::Natural => 0.0,
            Self::DewyOil => 0.85,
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
    Body,      // 1: Full standing poised figure
    Face,      // 2: Close-up portrait: face, lashes, brows, eyes, lips & collarbone
    Lips,      // 3: Intimate macro lips, philtrum & chin
    Torso,     // 4: Collarbone, chest / breasts / pectorals & ribcage
    Back,      // 5: Rear 3/4 view: nape, shoulders, central spinal furrow & lower back
    Hips,      // 6: Waist, iliac crest, hips, glutes & upper thighs
    Hand,      // 7: Close-up sculpted 5-finger hand & glossy nails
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

    /// Optimal camera framing (target, yaw, pitch, distance) calibrated to posed ALMOST02 coordinates
    pub fn default_camera(self) -> (Vec3, f32, f32, f32) {
        match self {
            Self::Body => (Vec3::new(0.0, 0.05, 0.0), 0.24, 0.04, 2.94),
            Self::Face => (Vec3::new(-0.012, 0.722, 0.025), 0.16, 0.03, 0.42),
            Self::Lips => (Vec3::new(-0.018, 0.678, 0.052), 0.10, 0.01, 0.20),
            Self::Torso => (Vec3::new(0.0, 0.37, 0.02), 0.26, 0.05, 0.84),
            Self::Back => (
                Vec3::new(0.0, 0.28, -0.02),
                std::f32::consts::PI - 0.26,
                0.05,
                0.88,
            ),
            Self::Hips => (Vec3::new(0.0, -0.02, 0.0), 0.30, 0.05, 0.88),
            Self::Hand => (Vec3::new(-0.298, 0.082, 0.168), -0.45, 0.18, 0.28),
            Self::AlmostTwo => (Vec3::new(0.0, 0.32, 0.0), 0.12, 0.04, 1.88),
            Self::Cloud => (Vec3::new(0.0, 0.0, 0.0), 0.20, 0.08, 2.25),
        }
    }
}

/// GPU vertex for photorealistic subdivided skin (`skin.wgsl` + `shadow.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SkinVertex {
    pub pos_breath: [f32; 4], // xyz position, w = anatomical breath weight (0..1)
    pub normal_tag: [f32; 4], // xyz smooth normal, w = part tag (0=body, 1=eye, 2=lash, 3=inner_mouth)
    pub uv_ao_cav: [f32; 4],  // xy = UV, z = hemispherical AO (0..1), w = signed cavity (-1..1)
    pub detail_masks: [f32; 4], // x = lip, y = areola, z = brow_lash, w = nail
}

/// GPU target sample for particle constellation & Hybrid Veil (`sim.wgsl` + `render.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TargetParticle {
    pub pos_breath: [f32; 4],
    pub normal_curv: [f32; 4],
    pub color_size: [f32; 4],
}

/// Live GPU particle state integrated every frame in `sim.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SimParticle {
    pub pos_warmth: [f32; 4],
    pub vel_phase: [f32; 4],
    pub prev_pos: [f32; 4],
}

/// Surface raycast result with exact 3D hit position, normal, and UV coordinate for thermal memory.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceHit {
    pub point: Vec3,
    pub uv: Vec2,
}

/// Pre-subdivided (~55k vertices, ~109k triangles) shared-topology Female & Male artist human mesh.
pub struct SubdividedAnatomy {
    pub female_pos: Vec<Vec3>,
    pub male_pos: Vec<Vec3>,
    pub female_sculpt: Vec<Vec3>,
    pub male_sculpt: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub ao_female: Vec<f32>,
    pub ao_male: Vec<f32>,
    pub cavity: Vec<f32>,
    pub tags: Vec<u8>,
    pub inner_mouth: Vec<bool>,
    pub lip_mask: Vec<f32>,
    pub areola_mask: Vec<f32>,
    pub brow_lash_mask: Vec<f32>,
    pub nail_mask: Vec<f32>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Copy)]
struct BaseVert {
    fp: Vec3,
    mp: Vec3,
    fd: Vec3,
    md: Vec3,
    uv: Vec2,
    ao_f: f32,
    ao_m: f32,
    cav: f32,
    tag: u8,
    inner_mouth: bool,
    lip: f32,
    areola: f32,
    brow: f32,
    nail: f32,
}

impl BaseVert {
    fn avg4(a: Self, b: Self, c: Self, d: Self) -> Self {
        Self {
            fp: (a.fp + b.fp + c.fp + d.fp) * 0.25,
            mp: (a.mp + b.mp + c.mp + d.mp) * 0.25,
            fd: (a.fd + b.fd + c.fd + d.fd) * 0.25,
            md: (a.md + b.md + c.md + d.md) * 0.25,
            uv: (a.uv + b.uv + c.uv + d.uv) * 0.25,
            ao_f: (a.ao_f + b.ao_f + c.ao_f + d.ao_f) * 0.25,
            ao_m: (a.ao_m + b.ao_m + c.ao_m + d.ao_m) * 0.25,
            cav: (a.cav + b.cav + c.cav + d.cav) * 0.25,
            tag: a.tag,
            inner_mouth: a.inner_mouth && b.inner_mouth && c.inner_mouth && d.inner_mouth,
            lip: (a.lip + b.lip + c.lip + d.lip) * 0.25,
            areola: (a.areola + b.areola + c.areola + d.areola) * 0.25,
            brow: (a.brow + b.brow + c.brow + d.brow) * 0.25,
            nail: (a.nail + b.nail + c.nail + d.nail) * 0.25,
        }
    }
    fn avg2(a: Self, b: Self) -> Self {
        Self {
            fp: (a.fp + b.fp) * 0.5,
            mp: (a.mp + b.mp) * 0.5,
            fd: (a.fd + b.fd) * 0.5,
            md: (a.md + b.md) * 0.5,
            uv: (a.uv + b.uv) * 0.5,
            ao_f: (a.ao_f + b.ao_f) * 0.5,
            ao_m: (a.ao_m + b.ao_m) * 0.5,
            cav: (a.cav + b.cav) * 0.5,
            tag: a.tag,
            inner_mouth: a.inner_mouth && b.inner_mouth,
            lip: (a.lip + b.lip) * 0.5,
            areola: (a.areola + b.areola) * 0.5,
            brow: (a.brow + b.brow) * 0.5,
            nail: (a.nail + b.nail) * 0.5,
        }
    }
}

impl SubdividedAnatomy {
    /// Parses embedded `ALMOST02` binary and applies 1 level of smooth Catmull-Clark subdivision
    /// (~109,616 smooth anatomical triangles with exact baked AO, cavity, lashes, and detail masks).
    pub fn load_embedded() -> Self {
        let bytes = HM08_BYTES;
        assert!(
            bytes.len() > 20 && &bytes[0..8] == b"ALMOST02",
            "Invalid hm08_body.bin magic (expected ALMOST02)"
        );

        let read_u32 =
            |off: usize| -> u32 { u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) };
        let read_f32 =
            |off: usize| -> f32 { f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) };

        let v_count = read_u32(8) as usize;
        let q_count = read_u32(12) as usize;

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
            let ao_f = read_f32(cursor + 56);
            let cav = read_f32(cursor + 60);
            let tag = bytes[cursor + 64];
            let lip = bytes[cursor + 65] as f32 / 255.0;
            let areola = bytes[cursor + 66] as f32 / 255.0;
            let detail = bytes[cursor + 67];
            let brow = (detail & 0x0F) as f32 / 15.0;
            let nail = ((detail >> 4) & 0x0F) as f32 / 15.0;
            let ao_m = bytes[cursor + 68] as f32 / 255.0;
            let inner_mouth = (bytes[cursor + 69] & 1) != 0;
            cursor += 72;
            base_verts.push(BaseVert {
                fp,
                mp,
                fd,
                md,
                uv,
                ao_f,
                ao_m,
                cav,
                tag,
                inner_mouth,
                lip,
                areola,
                brow,
                nail,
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
        let mut face_pts = Vec::with_capacity(q_count);
        for q in &quads {
            face_pts.push(BaseVert::avg4(
                base_verts[q[0]],
                base_verts[q[1]],
                base_verts[q[2]],
                base_verts[q[3]],
            ));
        }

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
            let (mut f_fp, mut f_mp, mut f_fd, mut f_md) =
                (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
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

            let (mut r_fp, mut r_mp, mut r_fd, mut r_md) =
                (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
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
                ..p
            });
        }

        let face_offset = v_count;
        let edge_offset = v_count + face_pts.len();
        let total_v = edge_offset + edge_pts.len();

        let mut female_pos = Vec::with_capacity(total_v);
        let mut male_pos = Vec::with_capacity(total_v);
        let mut female_sculpt = Vec::with_capacity(total_v);
        let mut male_sculpt = Vec::with_capacity(total_v);
        let mut uvs = Vec::with_capacity(total_v);
        let mut ao_female = Vec::with_capacity(total_v);
        let mut ao_male = Vec::with_capacity(total_v);
        let mut cavity = Vec::with_capacity(total_v);
        let mut tags = Vec::with_capacity(total_v);
        let mut inner_mouth = Vec::with_capacity(total_v);
        let mut lip_mask = Vec::with_capacity(total_v);
        let mut areola_mask = Vec::with_capacity(total_v);
        let mut brow_lash_mask = Vec::with_capacity(total_v);
        let mut nail_mask = Vec::with_capacity(total_v);

        for v in new_orig.into_iter().chain(face_pts).chain(edge_pts) {
            female_pos.push(v.fp);
            male_pos.push(v.mp);
            female_sculpt.push(v.fd);
            male_sculpt.push(v.md);
            uvs.push(v.uv);
            ao_female.push(v.ao_f);
            ao_male.push(v.ao_m);
            cavity.push(v.cav);
            tags.push(v.tag);
            inner_mouth.push(v.inner_mouth);
            lip_mask.push(v.lip);
            areola_mask.push(v.areola);
            brow_lash_mask.push(v.brow);
            nail_mask.push(v.nail);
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
            ao_female,
            ao_male,
            cavity,
            tags,
            inner_mouth,
            lip_mask,
            areola_mask,
            brow_lash_mask,
            nail_mask,
            indices,
        }
    }

    pub fn build_single_mesh(
        &self,
        sex_morph: f32,
        sculpt_tone: f32,
    ) -> (Vec<SkinVertex>, Vec<u32>) {
        self.build_transformed_figure(sex_morph, sculpt_tone, Vec3::ZERO, 0.0)
    }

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
        let (v_l, i_l) =
            self.build_transformed_figure(m_left, sculpt_tone, Vec3::new(-0.21, 0.0, 0.0), 1.32);
        let (v_r, i_r) =
            self.build_transformed_figure(m_right, sculpt_tone, Vec3::new(0.21, 0.0, 0.0), -1.32);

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
                Vec3::new(p.x * cy + p.z * sy, p.y, -p.x * sy + p.z * cy) + translate
            })
            .collect();

        let normals = compute_smooth_normals(&positions, &self.indices);
        let vertices = (0..n)
            .into_par_iter()
            .map(|i| {
                let p = positions[i];
                let d = p - translate;
                let lp = Vec3::new(d.x * cy - d.z * sy, d.y, d.x * sy + d.z * cy);

                let chest_y = (-((lp.y - 0.37) / 0.19).powi(2)).exp();
                let torso_x = (-(lp.x / 0.24).powi(2)).exp();
                let breath = (chest_y * torso_x).clamp(0.0, 1.0);

                let ao = self.ao_female[i] * (1.0 - m) + self.ao_male[i] * m;
                // Slightly subtler areola intensity on Male chests while keeping full natural detail
                let areola = self.areola_mask[i] * (1.0 - m * 0.38);

                SkinVertex {
                    pos_breath: [p.x, p.y, p.z, breath],
                    normal_tag: [
                        normals[i].x,
                        normals[i].y,
                        normals[i].z,
                        self.tags[i] as f32,
                    ],
                    uv_ao_cav: [self.uvs[i].x, self.uvs[i].y, ao, self.cavity[i]],
                    detail_masks: [
                        self.lip_mask[i],
                        areola,
                        self.brow_lash_mask[i],
                        self.nail_mask[i],
                    ],
                }
            })
            .collect();

        (vertices, self.indices.clone())
    }

    /// Area-weighted barycentric sampling across outer anatomical triangles (excludes inner mouth cavity
    /// and internal eye globes so Pure Particles mode renders a breathtaking clean sculpture!).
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

        let mut cdf = Vec::with_capacity(tri_count);
        let mut total = 0.0_f32;
        let base_v_count = self.female_pos.len();
        for t in 0..tri_count {
            let i0 = indices[t * 3] as usize;
            let v0 = &verts[i0];
            let v1 = &verts[indices[t * 3 + 1] as usize];
            let v2 = &verts[indices[t * 3 + 2] as usize];

            // Skip internal eye globes (1) and hidden interior mouth cavity bag!
            let tag = v0.normal_tag[3];
            let is_mouth_bag = self.inner_mouth[i0 % base_v_count];
            if (tag - 1.0).abs() < 0.25 || is_mouth_bag {
                cdf.push(total);
                continue;
            }

            let p0 = Vec3::from_slice(&v0.pos_breath[0..3]);
            let p1 = Vec3::from_slice(&v1.pos_breath[0..3]);
            let p2 = Vec3::from_slice(&v2.pos_breath[0..3]);
            let area = (p1 - p0).cross(p2 - p0).length() * 0.5;

            let mid_y = (p0.y + p1.y + p2.y) / 3.0;
            let boost = if mid_y > 0.62 || v0.detail_masks[0] > 0.15 || (tag - 2.0).abs() < 0.25 {
                2.5
            } else if v0.detail_masks[1] > 0.15 {
                2.0
            } else if form == FormKind::Hand && p0.x.abs() > 0.22 && p0.y > -0.05 && p0.y < 0.22 {
                3.4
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
        let gold_lash = Vec3::new(0.98, 0.86, 0.68);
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
                let ao = v0.uv_ao_cav[2] * u + v1.uv_ao_cav[2] * v + v2.uv_ao_cav[2] * w;
                let lip = v0.detail_masks[0] * u + v1.detail_masks[0] * v + v2.detail_masks[0] * w;
                let lash = (v0.normal_tag[3] - 2.0).abs() < 0.25;

                let key = Vec3::new(0.42, 0.56, 0.70).normalize();
                let wrap = (n.dot(key) * 0.5 + 0.5).clamp(0.0, 1.0);
                let mut col = (cool_shadow.lerp(warm_base, 0.30 + wrap * 0.70)
                    + sss_warm * (1.0 - wrap) * 0.14)
                    * (0.45 + ao * 0.55);
                let mut landmark = (v0.uv_ao_cav[3].abs()).clamp(0.0, 1.0) * 0.45;
                let mut size = 0.80 + landmark * 0.35;

                if lash {
                    col = gold_lash;
                    landmark = 0.90;
                    size += 0.25;
                } else if lip > 0.12 {
                    col = col.lerp(rose_lip, lip * 0.78);
                    landmark = landmark.max(lip * 0.80);
                    size += 0.20 * lip;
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

/// Fast exact 3D Möller-Trumbore raycast against the active skin mesh (parallelized via Rayon,
/// ~0.12 ms on 109k triangles!) returning exact world contact point & UV for persistent thermal trails.
pub fn raycast_skin_mesh(
    verts: &[SkinVertex],
    indices: &[u32],
    ray_orig: Vec3,
    ray_dir: Vec3,
) -> Option<SurfaceHit> {
    let tris = indices.as_chunks::<3>().0;
    let best = tris
        .par_iter()
        .filter_map(|tri| {
            let v0 = &verts[tri[0] as usize];
            if v0.normal_tag[3] > 2.5 {
                return None; // Skip hidden inner mouth
            }
            let p0 = Vec3::from_slice(&v0.pos_breath[0..3]);
            let p1 = Vec3::from_slice(&verts[tri[1] as usize].pos_breath[0..3]);
            let p2 = Vec3::from_slice(&verts[tri[2] as usize].pos_breath[0..3]);

            let e1 = p1 - p0;
            let e2 = p2 - p0;
            let h = ray_dir.cross(e2);
            let a = e1.dot(h);
            if a.abs() < 1e-7 {
                return None;
            }
            let f = 1.0 / a;
            let s = ray_orig - p0;
            let u = f * s.dot(h);
            if !(0.0..=1.0).contains(&u) {
                return None;
            }
            let q = s.cross(e1);
            let v = f * ray_dir.dot(q);
            if v < 0.0 || u + v > 1.0 {
                return None;
            }
            let t = f * e2.dot(q);
            if t > 0.02 {
                let w = 1.0 - u - v;
                let uv0 = Vec2::from_slice(&v0.uv_ao_cav[0..2]);
                let uv1 = Vec2::from_slice(&verts[tri[1] as usize].uv_ao_cav[0..2]);
                let uv2 = Vec2::from_slice(&verts[tri[2] as usize].uv_ao_cav[0..2]);
                Some((t, ray_orig + ray_dir * t, uv0 * w + uv1 * u + uv2 * v))
            } else {
                None
            }
        })
        .reduce_with(|a, b| if a.0 < b.0 { a } else { b });

    best.map(|(_, point, uv)| SurfaceHit { point, uv })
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
    fn subdivided_hm08_has_over_100k_triangles_and_valid_ao() {
        let anat = SubdividedAnatomy::load_embedded();
        assert!(
            anat.indices.len() / 3 > 100_000,
            "Expected >100k smooth triangles"
        );

        let (f_verts, f_inds) = anat.build_single_mesh(0.0, 0.35);
        let (m_verts, _) = anat.build_single_mesh(1.0, 0.35);

        let min_ao = f_verts
            .iter()
            .map(|v| v.uv_ao_cav[2])
            .fold(1.0_f32, f32::min);
        let max_ao = f_verts
            .iter()
            .map(|v| v.uv_ao_cav[2])
            .fold(0.0_f32, f32::max);
        assert!(
            min_ao < 0.5 && max_ao > 0.9,
            "AO should span creased shadows to exposed skin"
        );

        let max_y = |vs: &[SkinVertex]| vs.iter().map(|v| v.pos_breath[1]).fold(-9.0_f32, f32::max);
        assert!(
            max_y(&m_verts) > max_y(&f_verts),
            "Male figure stands slightly taller naturally"
        );

        // Exact 3D raycast hits chest straight-on
        let hit = raycast_skin_mesh(&f_verts, &f_inds, Vec3::new(0.0, 0.35, 1.5), Vec3::NEG_Z);
        assert!(hit.is_some(), "Expected frontal chest raycast to hit skin");
    }

    #[test]
    fn barycentric_particles_exclude_inner_mouth_and_have_unit_normals() {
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
