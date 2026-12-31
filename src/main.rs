mod anatomy;
mod audio;
mod contact;
mod gpu;
mod theme;
mod ui;

use std::sync::Arc;
use std::time::Instant;

use glam::{Mat4, Vec2, Vec3, Vec4};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

#[cfg(target_os = "linux")]
use winit::platform::wayland::WindowAttributesExtWayland;
#[cfg(target_os = "linux")]
use winit::platform::x11::WindowAttributesExtX11;

use crate::anatomy::{
    raycast_skin_mesh, DensityPreset, FormKind, PairMode, RenderMode, SkinFinish, SkinTone,
    SkinVertex, SubdividedAnatomy,
};
use crate::audio::NativeAudio;
use crate::contact::{ContactState, TouchGesture};
use crate::gpu::{
    compute_key_light, render_offscreen_png, GpuContext, RenderUniforms, ShadowUniforms,
    SimUniforms, SkinUniforms, ThermalUniforms, THERMAL_MAP_SIZE,
};
use crate::theme::{AppPalette, PaletteMode};
use crate::ui::{apply_luxury_theme, draw_gallery_ui, install_typography, UiSnapshot};

struct AlmostApp {
    // CRITICAL DROP ORDER (fixes Wayland SIGSEGV on close):
    // `gpu` MUST drop BEFORE `egui_state` and `window` so `wgpu::Surface` is destroyed
    // while the Wayland wl_surface / wl_display are still valid!
    gpu: Option<GpuContext>,
    egui_state: Option<egui_winit::State>,
    window: Option<Arc<Window>>,
    egui_ctx: egui::Context,
    audio: NativeAudio,
    anatomy: SubdividedAnatomy,
    cached_skin_verts: Vec<SkinVertex>,
    cached_skin_indices: Vec<u32>,

    // Artistic & anatomical state
    render_mode: RenderMode,
    sex_morph: f32, // 0.0 = Female .. 1.0 = Male (continuous live morph!)
    sculpt_tone: f32,
    skin_tone: SkinTone,
    skin_finish: SkinFinish,
    skin_texture_detail: f32,
    pair_mode: PairMode,
    form: FormKind,
    pre_scatter_form: FormKind,
    density: DensityPreset,
    gesture: TouchGesture,
    palette_mode: PaletteMode,
    palette: AppPalette,
    light_angle: f32,
    shadow_softness: f32,
    candle_flicker: bool,
    thermal_memory: bool,
    pending_clear_thermal: bool,
    last_hit_uv: Option<Vec2>,

    // Camera state
    cam_target: Vec3,
    cam_desired_target: Vec3,
    cam_yaw: f32,
    cam_desired_yaw: f32,
    cam_pitch: f32,
    cam_desired_pitch: f32,
    cam_dist: f32,
    cam_desired_dist: f32,

    // Tactile & simulation state
    contact: ContactState,
    reach: f32,
    weight: f32,
    reduced_motion: bool,
    morph_t: f32,
    pending_morph_snapshot: bool,

    // Audio volumes
    master_vol: f32,
    friction_vol: f32,
    room_vol: f32,

    // Input tracking
    cursor_px: Vec2,
    lmb_down: bool,
    rmb_down: bool,
    modifiers: ModifiersState,
    pointer_over_ui: bool,

    // UI visibility & safety
    paused: bool,
    pause_reason: String,
    show_studio: bool,
    hide_hud: bool,
    show_opening: bool,
    fullscreen: bool,

    start_time: Instant,
    last_frame: Instant,
    fps_smooth: f32,
}

impl AlmostApp {
    fn new() -> Self {
        let anatomy = SubdividedAnatomy::load_embedded();
        let form = FormKind::Body;
        let (cached_skin_verts, cached_skin_indices) =
            anatomy.build_scene_mesh(form, 0.0, 0.35, PairMode::FemaleMale);
        let (target, yaw, pitch, dist) = form.default_camera();
        let palette_mode = PaletteMode::BlueHour;
        let palette = AppPalette::for_mode(palette_mode);

        Self {
            gpu: None,
            egui_state: None,
            window: None,
            egui_ctx: egui::Context::default(),
            audio: NativeAudio::try_start(),
            anatomy,
            cached_skin_verts,
            cached_skin_indices,

            // Default to Hybrid Veil (photorealistic shadowed SSS skin + 200k glowing living particles!)
            render_mode: RenderMode::Veil,
            sex_morph: 0.0, // Female
            sculpt_tone: 0.35,
            skin_tone: SkinTone::WarmOlive,
            skin_finish: SkinFinish::Natural,
            skin_texture_detail: 0.90,
            pair_mode: PairMode::FemaleMale,
            form,
            pre_scatter_form: FormKind::Body,
            density: DensityPreset::Velvet, // 200,000 GPU particles
            gesture: TouchGesture::Caress,
            palette_mode,
            palette,
            light_angle: 1.04,
            shadow_softness: 0.65,
            candle_flicker: true,
            thermal_memory: true,
            pending_clear_thermal: true,
            last_hit_uv: None,

            cam_target: target,
            cam_desired_target: target,
            cam_yaw: yaw,
            cam_desired_yaw: yaw,
            cam_pitch: pitch,
            cam_desired_pitch: pitch,
            cam_dist: dist,
            cam_desired_dist: dist,

            contact: ContactState::new(),
            reach: 0.30,
            weight: 0.42,
            reduced_motion: false,
            morph_t: 1.0,
            pending_morph_snapshot: false,

            master_vol: 0.68,
            friction_vol: 0.75,
            room_vol: 0.60,

            cursor_px: Vec2::ZERO,
            lmb_down: false,
            rmb_down: false,
            modifiers: ModifiersState::empty(),
            pointer_over_ui: false,

            paused: false,
            pause_reason: String::new(),
            show_studio: false,
            hide_hud: false,
            show_opening: true,
            fullscreen: false,

            start_time: Instant::now(),
            last_frame: Instant::now(),
            fps_smooth: 60.0,
        }
    }

    /// Cleanly tears down GPU/Vulkan surface BEFORE Wayland window/display closes (prevents SIGSEGV).
    fn shutdown_cleanly(&mut self) {
        self.audio.set_muted(true);
        self.gpu = None;
        self.egui_state = None;
        self.window = None;
    }

    fn rebuild_geometry(&mut self, reset_camera: bool, animate_particles: bool) {
        let (skin_verts, skin_indices) = self.anatomy.build_scene_mesh(
            self.form,
            self.sex_morph,
            self.sculpt_tone,
            self.pair_mode,
        );
        let targets = self.anatomy.sample_particles(
            self.form,
            self.sex_morph,
            self.sculpt_tone,
            self.pair_mode,
            self.skin_tone,
            self.density.count(),
        );

        if let Some(gpu) = &mut self.gpu {
            gpu.pipelines
                .upload_skin_mesh(&gpu.device, &gpu.queue, &skin_verts, &skin_indices);
            gpu.pipelines
                .upload_targets(&gpu.device, &gpu.queue, &targets);
        }
        self.cached_skin_verts = skin_verts;
        self.cached_skin_indices = skin_indices;

        if animate_particles && !self.reduced_motion {
            self.morph_t = 0.0;
            self.pending_morph_snapshot = true;
        } else {
            self.morph_t = 1.0;
        }

        if reset_camera {
            let (t, yaw, pitch, dist) = self.form.default_camera();
            self.cam_desired_target = t;
            self.cam_desired_yaw = yaw;
            self.cam_desired_pitch = pitch;
            self.cam_desired_dist = dist;
        }
    }

    fn set_form(&mut self, form: FormKind) {
        let prev_was_dual = self.form == FormKind::AlmostTwo || self.form == FormKind::Cloud;
        let next_is_dual = form == FormKind::AlmostTwo || form == FormKind::Cloud;

        if form != FormKind::Cloud {
            self.pre_scatter_form = form;
        }
        self.form = form;
        self.show_opening = false;

        if prev_was_dual || next_is_dual || form == FormKind::Hand {
            self.rebuild_geometry(true, true);
        } else {
            // Same full realistic sculpted human mesh — just glide camera smoothly to the chosen focus!
            let (t, yaw, pitch, dist) = form.default_camera();
            self.cam_desired_target = t;
            self.cam_desired_yaw = yaw;
            self.cam_desired_pitch = pitch;
            self.cam_desired_dist = dist;
        }
    }

    fn toggle_sex_or_pair(&mut self) {
        if self.form == FormKind::AlmostTwo {
            self.pair_mode = match self.pair_mode {
                PairMode::FemaleMale => PairMode::FemaleFemale,
                PairMode::FemaleFemale => PairMode::MaleMale,
                PairMode::MaleMale => PairMode::FemaleMale,
            };
        } else {
            self.sex_morph = if self.sex_morph < 0.5 { 1.0 } else { 0.0 };
        }
        self.rebuild_geometry(false, true);
    }

    fn cycle_render_mode(&mut self) {
        self.render_mode = match self.render_mode {
            RenderMode::Skin => RenderMode::Veil,
            RenderMode::Veil => RenderMode::Particles,
            RenderMode::Particles => RenderMode::Skin,
        };
    }

    fn toggle_scatter(&mut self) {
        if self.form == FormKind::Cloud {
            let restore = self.pre_scatter_form;
            self.set_form(restore);
        } else {
            self.pre_scatter_form = self.form;
            self.form = FormKind::Cloud;
            self.rebuild_geometry(false, true);
        }
    }

    fn pause(&mut self, reason: &str) {
        if self.paused {
            return;
        }
        self.paused = true;
        self.pause_reason = reason.to_string();
        self.lmb_down = false;
        self.rmb_down = false;
        self.contact.force_release(true);
        self.audio.set_muted(true);
    }

    fn resume(&mut self) {
        self.paused = false;
        self.audio.set_muted(false);
        self.last_frame = Instant::now();
    }

    fn camera_matrices(&self, width: f32, height: f32) -> (Vec3, Vec3, Vec3, Vec3, Mat4, Mat4) {
        let cp = self.cam_pitch.cos();
        let sp = self.cam_pitch.sin();
        let sy = self.cam_yaw.sin();
        let cy = self.cam_yaw.cos();
        let cam_pos = self.cam_target
            + Vec3::new(
                sy * cp * self.cam_dist,
                sp * self.cam_dist,
                cy * cp * self.cam_dist,
            );
        let fwd = (self.cam_target - cam_pos).normalize();
        let right = fwd.cross(Vec3::Y).normalize();
        let up = right.cross(fwd).normalize();
        let view = Mat4::look_at_rh(cam_pos, self.cam_target, Vec3::Y);
        let proj = Mat4::perspective_rh(
            38.0_f32.to_radians(),
            (width / height.max(1.0)).max(0.2),
            0.03,
            30.0,
        );
        (cam_pos, fwd, right, up, view, proj)
    }

    fn pointer_to_surface(
        &self,
        width: f32,
        height: f32,
        cam_pos: Vec3,
        view: Mat4,
        proj: Mat4,
        try_mesh_hit: bool,
    ) -> (Vec3, Option<Vec2>) {
        let ndc_x = (self.cursor_px.x / width.max(1.0)) * 2.0 - 1.0;
        let ndc_y = 1.0 - (self.cursor_px.y / height.max(1.0)) * 2.0;
        let inv_vp = (proj * view).inverse();
        let near = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let far = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let p0 = near.truncate() / near.w.max(1e-5);
        let p1 = far.truncate() / far.w.max(1e-5);
        let dir = (p1 - p0).normalize_or_zero();

        if try_mesh_hit && self.form != FormKind::Cloud {
            if let Some(hit) = raycast_skin_mesh(
                &self.cached_skin_verts,
                &self.cached_skin_indices,
                cam_pos,
                dir,
            ) {
                return (hit.point, Some(hit.uv));
            }
        }

        let plane_n = (cam_pos - self.cam_target).normalize_or_zero();
        let denom = dir.dot(plane_n);
        let pt = if denom.abs() > 1e-4 {
            let t = (self.cam_target - cam_pos).dot(plane_n) / denom;
            cam_pos + dir * t.max(0.08)
        } else {
            self.cam_target
        };
        (pt, None)
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
        self.last_frame = now;
        let elapsed = (now - self.start_time).as_secs_f32();
        self.fps_smooth = self.fps_smooth * 0.92 + (1.0 / dt) * 0.08;

        let Some(window) = self.window.clone() else {
            return;
        };
        let width = self
            .gpu
            .as_ref()
            .map(|g| g.config.width as f32)
            .unwrap_or(1280.0);
        let height = self
            .gpu
            .as_ref()
            .map(|g| g.config.height as f32)
            .unwrap_or(820.0);

        let cam_alpha = if self.reduced_motion {
            1.0
        } else {
            1.0 - (-8.5 * dt).exp()
        };
        self.cam_target = self.cam_target.lerp(self.cam_desired_target, cam_alpha);
        self.cam_yaw += (self.cam_desired_yaw - self.cam_yaw) * cam_alpha;
        self.cam_pitch += (self.cam_desired_pitch - self.cam_pitch) * cam_alpha;
        self.cam_dist += (self.cam_desired_dist - self.cam_dist) * cam_alpha;

        let (cam_pos, fwd, right, up, view_mat, proj_mat) = self.camera_matrices(width, height);

        if self.morph_t < 1.0 {
            let speed = if self.reduced_motion { 10.0 } else { 0.85 };
            self.morph_t = (self.morph_t + dt * speed).min(1.0);
        }

        let touching = !self.paused
            && self.lmb_down
            && !self.modifiers.alt_key()
            && !self.pointer_over_ui
            && self.gesture != TouchGesture::Turn;
        let (world_touch, hit_uv) =
            self.pointer_to_surface(width, height, cam_pos, view_mat, proj_mat, touching);
        self.last_hit_uv = if touching { hit_uv } else { None };
        self.contact
            .step(dt, touching, self.weight, world_touch, self.reduced_motion);

        let pan = ((self.cursor_px.x / width.max(1.0)) * 2.0 - 1.0) * 0.7;
        self.audio.update(
            if self.paused {
                0.0
            } else {
                self.contact.relative_slip
            },
            self.contact.pressure,
            self.contact.warmth_energy,
            self.contact.breath_phase,
            pan,
        );

        // Run refined gallery UI layout
        let raw_input = self.egui_state.as_mut().unwrap().take_egui_input(&window);
        let egui_ctx = self.egui_ctx.clone();
        apply_luxury_theme(&egui_ctx, &self.palette);

        let snap = UiSnapshot {
            paused: self.paused,
            pause_reason: self.pause_reason.clone(),
            show_opening: self.show_opening,
            show_studio: self.show_studio,
            hide_hud: self.hide_hud,
            render_mode: self.render_mode,
            sex_morph: self.sex_morph,
            sculpt_tone: self.sculpt_tone,
            skin_tone: self.skin_tone,
            skin_finish: self.skin_finish,
            skin_texture_detail: self.skin_texture_detail,
            pair_mode: self.pair_mode,
            form: self.form,
            density: self.density,
            gesture: self.gesture,
            palette_mode: self.palette_mode,
            light_angle: self.light_angle,
            shadow_softness: self.shadow_softness,
            candle_flicker: self.candle_flicker,
            thermal_memory: self.thermal_memory,
            reach: self.reach,
            weight: self.weight,
            reduced_motion: self.reduced_motion,
            master_vol: self.master_vol,
            friction_vol: self.friction_vol,
            room_vol: self.room_vol,
            phase_label: self.contact.phase.label(),
            heart_bpm: self.contact.heart_bpm,
            warmth: self.contact.warmth_energy,
            slip: self.contact.relative_slip,
            fps: self.fps_smooth,
        };

        let mut actions = ui::UiActions::default();
        let full_output = egui_ctx.run(raw_input, |ctx| {
            actions = draw_gallery_ui(ctx, &snap, &self.palette);
        });
        self.pointer_over_ui = egui_ctx.is_pointer_over_area();
        self.egui_state
            .as_mut()
            .unwrap()
            .handle_platform_output(&window, full_output.platform_output);

        // Apply UI actions cleanly
        if actions.quit {
            self.shutdown_cleanly();
            event_loop.exit();
            return;
        }
        if actions.resume {
            self.resume();
        }
        if actions.dismiss_opening {
            self.show_opening = false;
        }
        if let Some(m) = actions.set_render_mode {
            self.render_mode = m;
        }
        if let Some(sm) = actions.set_sex_morph {
            self.sex_morph = sm;
            self.rebuild_geometry(false, false);
        }
        if let Some(sc) = actions.set_sculpt_tone {
            self.sculpt_tone = sc;
            self.rebuild_geometry(false, false);
        }
        if let Some(st) = actions.set_skin_tone {
            self.skin_tone = st;
            self.rebuild_geometry(false, false);
        }
        if let Some(sf) = actions.set_skin_finish {
            self.skin_finish = sf;
        }
        if let Some(sd) = actions.set_skin_texture_detail {
            self.skin_texture_detail = sd;
        }
        if let Some(pm) = actions.set_pair_mode {
            self.pair_mode = pm;
            self.rebuild_geometry(false, true);
        }
        if let Some(f) = actions.set_form {
            self.set_form(f);
        }
        if let Some(d) = actions.set_density {
            self.density = d;
            self.rebuild_geometry(false, false);
        }
        if let Some(g) = actions.set_gesture {
            self.gesture = g;
        }
        if let Some(pal) = actions.set_palette_mode {
            self.palette_mode = pal;
            self.palette = AppPalette::for_mode(pal);
        }
        if let Some(la) = actions.set_light_angle {
            self.light_angle = la;
        }
        if let Some(ss) = actions.set_shadow_softness {
            self.shadow_softness = ss;
        }
        if let Some(cf) = actions.set_candle_flicker {
            self.candle_flicker = cf;
        }
        if let Some(tm) = actions.set_thermal_memory {
            self.thermal_memory = tm;
            if !tm {
                self.pending_clear_thermal = true;
            }
        }
        if actions.clear_thermal {
            self.pending_clear_thermal = true;
        }
        if let Some(r) = actions.set_reach {
            self.reach = r;
        }
        if let Some(w) = actions.set_weight {
            self.weight = w;
        }
        if let Some(rm) = actions.set_reduced_motion {
            self.reduced_motion = rm;
        }
        if let Some((mv, fv, rv)) = actions.set_volumes {
            self.master_vol = mv;
            self.friction_vol = fv;
            self.room_vol = rv;
            self.audio.set_volumes(mv, fv, rv);
        }
        if actions.toggle_studio {
            self.show_studio = !self.show_studio;
        }
        if actions.toggle_hud {
            self.hide_hud = !self.hide_hud;
        }
        if actions.reset_camera {
            let (t, yaw, pitch, dist) = self.form.default_camera();
            self.cam_desired_target = t;
            self.cam_desired_yaw = yaw;
            self.cam_desired_pitch = pitch;
            self.cam_desired_dist = dist;
        }

        let clipped_primitives =
            egui_ctx.tessellate(full_output.shapes, full_output.pixels_per_point);

        let Some(gpu) = &mut self.gpu else {
            return;
        };
        let frame = match gpu.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return;
            }
            Err(_) => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("almost_frame"),
            });

        let is_cloud = self.form == FormKind::Cloud;
        let run_particles = is_cloud || self.render_mode != RenderMode::Skin;

        if !self.paused && run_particles {
            let sim_u = SimUniforms {
                touch_pos: [
                    self.contact.point.x,
                    self.contact.point.y,
                    self.contact.point.z,
                    if self.contact.active { 1.0 } else { 0.0 },
                ],
                touch_vel: [
                    self.contact.velocity.x,
                    self.contact.velocity.y,
                    self.contact.velocity.z,
                    self.contact.pressure,
                ],
                view_dir: [
                    fwd.x,
                    fwd.y,
                    fwd.z,
                    self.reach * (self.cam_dist / 2.2).clamp(0.28, 1.3),
                ],
                params0: [dt, elapsed, self.morph_t, self.contact.breath_level],
                params1: [
                    self.contact.heart_pulse,
                    self.contact.linger_duration,
                    self.contact.warmth_energy,
                    if self.reduced_motion { 1.0 } else { 0.0 },
                ],
                flags: [
                    gpu.pipelines.particle_count as u32,
                    self.gesture.as_u32(),
                    if is_cloud { 1 } else { 0 },
                    if self.pending_morph_snapshot { 1 } else { 0 },
                ],
            };
            self.pending_morph_snapshot = false;
            gpu.pipelines
                .dispatch_compute(&mut encoder, &gpu.queue, &sim_u);
        }

        // Update 512x512 Persistent UV Body-Heat, Sheen & Goosebump Memory Buffer
        if !self.paused && !is_cloud {
            let (uvx, uvy, uv_active) = match self.last_hit_uv {
                Some(uv) if self.contact.active && self.thermal_memory => (uv.x, uv.y, 1.0),
                _ => (0.0, 0.0, 0.0),
            };
            let thermal_u = ThermalUniforms {
                uv_touch: [
                    uvx,
                    uvy,
                    (0.022 + self.reach * 0.055).clamp(0.015, 0.085),
                    uv_active,
                ],
                params: [
                    dt,
                    self.contact.pressure,
                    self.contact.linger_duration,
                    self.contact.relative_slip,
                ],
                dims: [
                    THERMAL_MAP_SIZE,
                    THERMAL_MAP_SIZE,
                    if self.pending_clear_thermal { 1 } else { 0 },
                    0,
                ],
            };
            self.pending_clear_thermal = false;
            gpu.pipelines
                .dispatch_thermal(&mut encoder, &gpu.queue, &thermal_u);
        }

        if !self.paused {
            let flicker = if self.candle_flicker && !self.reduced_motion {
                1.0 + (elapsed * 3.7).sin() * 0.032 + (elapsed * 7.3 + 1.1).sin() * 0.018
            } else {
                1.0
            };
            let light_yaw = self.light_angle
                + if self.candle_flicker && !self.reduced_motion {
                    (elapsed * 1.9).sin() * 0.025
                } else {
                    0.0
                };
            let (light_dir, light_vp) = compute_key_light(light_yaw, 0.44);
            let (albedo, sss, _) = self.skin_tone.colors();
            let veil_dim = if self.render_mode == RenderMode::Veil {
                0.78
            } else {
                1.0
            };
            let eff_reach = self.reach * (self.cam_dist / 2.2).clamp(0.26, 1.3);

            let shadow_u = ShadowUniforms {
                light_view_proj: light_vp.to_cols_array_2d(),
                breath_heart: [
                    self.contact.breath_level,
                    self.contact.heart_pulse,
                    self.contact.warmth_energy,
                    0.0,
                ],
                touch_pos: [
                    self.contact.point.x,
                    self.contact.point.y,
                    self.contact.point.z,
                    if self.contact.active { 1.0 } else { 0.0 },
                ],
                touch_vel: [
                    self.contact.velocity.x,
                    self.contact.velocity.y,
                    self.contact.velocity.z,
                    self.contact.pressure,
                ],
                touch_extra: [eff_reach, 0.0, 0.0, 0.0],
            };

            let skin_u = SkinUniforms {
                view_proj: (proj_mat * view_mat).to_cols_array_2d(),
                light_view_proj: light_vp.to_cols_array_2d(),
                cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, elapsed],
                light_dir: [light_dir.x, light_dir.y, light_dir.z, self.shadow_softness],
                albedo: [albedo[0], albedo[1], albedo[2], self.contact.breath_level],
                sss_color: [sss[0], sss[1], sss[2], self.contact.heart_pulse],
                rim_cool: [
                    self.palette.rim_cool[0],
                    self.palette.rim_cool[1],
                    self.palette.rim_cool[2],
                    veil_dim,
                ],
                warm_light: [
                    self.palette.warm_ember[0] * flicker,
                    self.palette.warm_ember[1] * flicker,
                    self.palette.warm_ember[2] * flicker,
                    self.contact.warmth_energy,
                ],
                touch_pos: [
                    self.contact.point.x,
                    self.contact.point.y,
                    self.contact.point.z,
                    if self.contact.active { 1.0 } else { 0.0 },
                ],
                touch_vel: [
                    self.contact.velocity.x,
                    self.contact.velocity.y,
                    self.contact.velocity.z,
                    self.contact.pressure,
                ],
                touch_extra: [
                    eff_reach,
                    self.skin_finish.sheen_param(),
                    self.skin_texture_detail,
                    if self.thermal_memory { 1.0 } else { 0.0 },
                ],
            };

            let density_scale = (200_000.0 / gpu.pipelines.particle_count as f32)
                .sqrt()
                .clamp(0.70, 1.25);
            let p_size = if self.render_mode == RenderMode::Veil {
                0.0020
            } else {
                0.0026
            };
            let p_alpha = if self.render_mode == RenderMode::Veil {
                0.20
            } else {
                0.34
            };
            let render_u = RenderUniforms {
                view_proj: (proj_mat * view_mat).to_cols_array_2d(),
                cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, width / height.max(1.0)],
                cam_right: [right.x, right.y, right.z, p_size * density_scale],
                cam_up: [up.x, up.y, up.z, self.contact.heart_pulse],
                rim_cool: [
                    self.palette.rim_cool[0],
                    self.palette.rim_cool[1],
                    self.palette.rim_cool[2],
                    p_alpha * density_scale,
                ],
                warm_ember: [
                    self.palette.warm_ember[0] * flicker,
                    self.palette.warm_ember[1] * flicker,
                    self.palette.warm_ember[2] * flicker,
                    elapsed,
                ],
            };

            gpu.pipelines.draw_scene(
                &mut encoder,
                &gpu.queue,
                &view,
                &gpu.depth_view,
                self.render_mode,
                self.palette.bg_linear(),
                &shadow_u,
                &skin_u,
                &render_u,
                is_cloud,
            );
        }

        // Egui overlay pass
        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [gpu.config.width, gpu.config.height],
            pixels_per_point: full_output.pixels_per_point,
        };
        for (id, delta) in &full_output.textures_delta.set {
            gpu.egui_renderer
                .update_texture(&gpu.device, &gpu.queue, *id, delta);
        }
        gpu.egui_renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &clipped_primitives,
            &screen_desc,
        );
        {
            let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if self.paused {
                            let bg = self.palette.bg_linear();
                            wgpu::LoadOp::Clear(wgpu::Color {
                                r: bg[0],
                                g: bg[1],
                                b: bg[2],
                                a: 1.0,
                            })
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let mut rpass_static = rpass.forget_lifetime();
            gpu.egui_renderer
                .render(&mut rpass_static, &clipped_primitives, &screen_desc);
        }
        for id in &full_output.textures_delta.free {
            gpu.egui_renderer.free_texture(id);
        }

        gpu.queue.submit(Some(encoder.finish()));
        frame.present();
        window.request_redraw();
    }
}

impl ApplicationHandler for AlmostApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        install_typography(&self.egui_ctx);

        #[allow(unused_mut)]
        let mut attrs = Window::default_attributes()
            .with_title("almost — a study of touch")
            .with_inner_size(LogicalSize::new(1340.0, 860.0));

        #[cfg(target_os = "linux")]
        {
            attrs = WindowAttributesExtWayland::with_name(attrs, "almost", "almost");
            attrs = WindowAttributesExtX11::with_name(attrs, "almost", "Almost");
        }

        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let initial_targets = self.anatomy.sample_particles(
            self.form,
            self.sex_morph,
            self.sculpt_tone,
            self.pair_mode,
            self.skin_tone,
            self.density.count(),
        );

        let gpu = GpuContext::new(
            Arc::clone(&window),
            &initial_targets,
            &self.cached_skin_verts,
            &self.cached_skin_indices,
        );
        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );

        self.gpu = Some(gpu);
        self.egui_state = Some(egui_state);
        self.window = Some(window);
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Ensures wgpu::Surface is always destroyed BEFORE Wayland display shuts down!
        self.shutdown_cleanly();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let (Some(window), Some(state)) = (&self.window, &mut self.egui_state) {
            let resp = state.on_window_event(window, &event);
            if resp.consumed
                && !matches!(
                    event,
                    WindowEvent::Focused(_) | WindowEvent::Resized(_) | WindowEvent::CloseRequested
                )
            {
                return;
            }
        }

        match event {
            WindowEvent::CloseRequested => {
                self.shutdown_cleanly();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => {
                if !self.show_opening {
                    self.pause("Window lost focus. Contact and audio paused immediately.");
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let next = Vec2::new(position.x as f32, position.y as f32);
                let delta = next - self.cursor_px;
                self.cursor_px = next;

                let light_sweep =
                    self.lmb_down && self.modifiers.alt_key() && !self.pointer_over_ui;
                let orbit_active = !light_sweep
                    && (self.rmb_down
                        || (self.lmb_down
                            && !self.pointer_over_ui
                            && self.gesture == TouchGesture::Turn));
                if light_sweep && !self.paused {
                    self.light_angle =
                        (self.light_angle + delta.x * 0.008).rem_euclid(std::f32::consts::TAU);
                    if self.light_angle > std::f32::consts::PI {
                        self.light_angle -= std::f32::consts::TAU;
                    }
                } else if orbit_active && !self.paused {
                    self.cam_desired_yaw -= delta.x * 0.0052;
                    self.cam_desired_pitch =
                        (self.cam_desired_pitch + delta.y * 0.0044).clamp(-1.15, 1.15);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => {
                        self.lmb_down = pressed;
                        if pressed && !self.pointer_over_ui && self.show_opening {
                            self.show_opening = false;
                        }
                        if pressed && !self.pointer_over_ui {
                            self.weight = 0.36;
                        }
                    }
                    MouseButton::Right => {
                        self.rmb_down = pressed;
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.paused || self.pointer_over_ui {
                    return;
                }
                let scroll_y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) * 0.02,
                };
                if self.lmb_down && self.gesture != TouchGesture::Turn {
                    self.weight = (self.weight + scroll_y * 0.07).clamp(0.16, 1.0);
                } else {
                    let zoom_step = (self.cam_desired_dist * 0.11).clamp(0.03, 0.22);
                    self.cam_desired_dist =
                        (self.cam_desired_dist - scroll_y * zoom_step).clamp(0.16, 4.2);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed || event.repeat {
                    return;
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    match code {
                        KeyCode::Escape => {
                            if self.paused {
                                self.resume();
                            } else {
                                self.pause("Paused. Contact and audio stopped immediately.");
                            }
                        }
                        KeyCode::KeyQ if self.paused => {
                            self.shutdown_cleanly();
                            event_loop.exit();
                        }
                        KeyCode::Enter if self.show_opening => {
                            self.show_opening = false;
                        }
                        KeyCode::Tab if !self.paused => {
                            self.show_studio = !self.show_studio;
                            self.hide_hud = false;
                        }
                        KeyCode::KeyH if !self.paused => {
                            self.hide_hud = !self.hide_hud;
                        }
                        KeyCode::KeyG if !self.paused => {
                            self.toggle_sex_or_pair();
                        }
                        KeyCode::KeyM if !self.paused => {
                            self.cycle_render_mode();
                        }
                        KeyCode::KeyO if !self.paused => {
                            self.skin_finish = match self.skin_finish {
                                SkinFinish::VelvetMatte => SkinFinish::Natural,
                                SkinFinish::Natural => SkinFinish::DewyOil,
                                SkinFinish::DewyOil => SkinFinish::VelvetMatte,
                            };
                        }
                        KeyCode::KeyC if !self.paused => {
                            self.pending_clear_thermal = true;
                        }
                        KeyCode::KeyL if !self.paused => {
                            self.light_angle += 0.42;
                            if self.light_angle > std::f32::consts::PI {
                                self.light_angle -= std::f32::consts::TAU;
                            }
                        }
                        KeyCode::Space if !self.paused => {
                            self.toggle_scatter();
                        }
                        KeyCode::KeyF | KeyCode::F11 => {
                            self.fullscreen = !self.fullscreen;
                            if let Some(win) = &self.window {
                                win.set_fullscreen(if self.fullscreen {
                                    Some(Fullscreen::Borderless(None))
                                } else {
                                    None
                                });
                            }
                        }
                        KeyCode::Digit1 if !self.paused => self.set_form(FormKind::Body),
                        KeyCode::Digit2 if !self.paused => self.set_form(FormKind::Face),
                        KeyCode::Digit3 if !self.paused => self.set_form(FormKind::Lips),
                        KeyCode::Digit4 if !self.paused => self.set_form(FormKind::Torso),
                        KeyCode::Digit5 if !self.paused => self.set_form(FormKind::Back),
                        KeyCode::Digit6 if !self.paused => self.set_form(FormKind::Hips),
                        KeyCode::Digit7 if !self.paused => self.set_form(FormKind::Hand),
                        KeyCode::Digit8 if !self.paused => self.set_form(FormKind::AlmostTwo),
                        KeyCode::Digit9 if !self.paused => self.set_form(FormKind::Cloud),
                        KeyCode::KeyR if !self.paused => {
                            let (t, yaw, pitch, dist) = self.form.default_camera();
                            self.cam_desired_target = t;
                            self.cam_desired_yaw = yaw;
                            self.cam_desired_pitch = pitch;
                            self.cam_desired_dist = dist;
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            _ => {}
        }
    }
}

fn try_run_cli_preview() -> Option<Result<(), String>> {
    let args: Vec<String> = std::env::args().collect();
    let idx = args.iter().position(|a| a == "--render-preview")?;
    let out_path = args
        .get(idx + 1)
        .cloned()
        .unwrap_or_else(|| "preview.png".to_string());

    let mut sex_morph = 0.0_f32;
    let mut form = FormKind::Body;
    let mut pair = PairMode::FemaleMale;
    let mut mode = RenderMode::Veil;
    let mut tone = SkinTone::WarmOlive;
    let mut finish = SkinFinish::Natural;
    let mut light_angle = 1.04_f32;
    let mut count = DensityPreset::Velvet.count();
    let mut yaw_override: Option<f32> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--sex" => {
                if let Some(v) = args.get(i + 1) {
                    sex_morph = if v == "male" { 1.0 } else { 0.0 };
                    i += 1;
                }
            }
            "--mode" => {
                if let Some(v) = args.get(i + 1) {
                    mode = match v.as_str() {
                        "skin" => RenderMode::Skin,
                        "particles" => RenderMode::Particles,
                        _ => RenderMode::Veil,
                    };
                    i += 1;
                }
            }
            "--tone" => {
                if let Some(v) = args.get(i + 1) {
                    tone = match v.as_str() {
                        "ivory" => SkinTone::Porcelain,
                        "bronze" => SkinTone::GoldenBronze,
                        "umber" => SkinTone::DeepUmber,
                        _ => SkinTone::WarmOlive,
                    };
                    i += 1;
                }
            }
            "--finish" => {
                if let Some(v) = args.get(i + 1) {
                    finish = match v.as_str() {
                        "matte" => SkinFinish::VelvetMatte,
                        "oil" => SkinFinish::DewyOil,
                        _ => SkinFinish::Natural,
                    };
                    i += 1;
                }
            }
            "--light" => {
                if let Some(v) = args.get(i + 1) {
                    light_angle = v.parse::<f32>().unwrap_or(light_angle);
                    i += 1;
                }
            }
            "--pair" => {
                if let Some(v) = args.get(i + 1) {
                    pair = match v.as_str() {
                        "ff" => PairMode::FemaleFemale,
                        "mm" => PairMode::MaleMale,
                        _ => PairMode::FemaleMale,
                    };
                    i += 1;
                }
            }
            "--form" => {
                if let Some(v) = args.get(i + 1) {
                    form = match v.as_str() {
                        "face" => FormKind::Face,
                        "lips" => FormKind::Lips,
                        "torso" => FormKind::Torso,
                        "back" => FormKind::Back,
                        "hips" => FormKind::Hips,
                        "hand" => FormKind::Hand,
                        "almost" => FormKind::AlmostTwo,
                        "cloud" => FormKind::Cloud,
                        _ => FormKind::Body,
                    };
                    i += 1;
                }
            }
            "--density" => {
                if let Some(v) = args.get(i + 1) {
                    count = v.parse::<usize>().unwrap_or(count).clamp(20_000, 360_000);
                    i += 1;
                }
            }
            "--yaw" => {
                if let Some(v) = args.get(i + 1) {
                    yaw_override = v.parse::<f32>().ok();
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    let anat = SubdividedAnatomy::load_embedded();
    let (skin_verts, skin_indices) = anat.build_scene_mesh(form, sex_morph, 0.35, pair);
    let targets = anat.sample_particles(form, sex_morph, 0.35, pair, tone, count);
    let (cam_target, default_yaw, pitch, dist) = form.default_camera();
    let yaw = yaw_override.unwrap_or(default_yaw);
    let palette = AppPalette::blue_hour();

    Some(render_offscreen_png(
        mode,
        &targets,
        &skin_verts,
        &skin_indices,
        tone,
        finish,
        light_angle,
        cam_target,
        yaw,
        pitch,
        dist,
        960,
        1080,
        &palette,
        form == FormKind::Cloud,
        &out_path,
    ))
}

fn print_version() {
    println!(
        "almost {} ({} built {})",
        env!("CARGO_PKG_VERSION"),
        env!("ALMOST_GIT_HASH"),
        env!("ALMOST_BUILD_DATE")
    );
}

fn print_help() {
    print_version();
    println!(
        "\nUsage: almost [OPTIONS]\n\n\
         Options:\n\
         \x20 -V, --version                  Print version and build metadata\n\
         \x20 -h, --help                     Print help information\n\
         \x20 --render-preview <OUT.PNG>     Render an offscreen Vulkan preview PNG\n\
         \x20   --mode <skin|veil|particles>   Rendering mode (default: veil)\n\
         \x20   --sex <female|male>            Figure anatomy (default: female)\n\
         \x20   --pair <fm|ff|mm>              Pair mode for --form almost (default: fm)\n\
         \x20   --form <body|face|lips|torso|back|hips|hand|almost|cloud>\n\
         \x20   --tone <ivory|olive|bronze|umber>\n\
         \x20   --finish <matte|natural|oil>   Skin finish (default: natural)\n\
         \x20   --light <RADIANS>              Key light azimuth angle\n\
         \x20   --density <20000..360000>      GPU particle count (default: 200000)\n\
         \x20   --yaw <RADIANS>                Override camera yaw angle"
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "-V" || a == "--version") {
        print_version();
        return;
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return;
    }

    if let Some(res) = try_run_cli_preview() {
        match res {
            Ok(()) => return,
            Err(e) => {
                eprintln!("Preview render failed: {e}");
                std::process::exit(1);
            }
        }
    }

    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = AlmostApp::new();
    event_loop.run_app(&mut app).expect("run app");
}
