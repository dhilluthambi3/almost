# Changelog

All notable changes to **almost** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.0] - 2026-12-31

### Added
- **Real-Time 2048×2048 PCF Soft Self-Shadows (`shadow.wgsl`):** Full key-light shadow depth map pass with 9-tap Poisson-disk PCF softening, interactive key-light azimuth sweeping (`Alt + Drag` on canvas, `L` key, or Studio slider), configurable shadow softness, and living warm candlelight flicker.
- **Baked Hemispherical Ambient Occlusion & Signed Curvature (`ALMOST02`):** Upgraded embedded anatomy format with baked per-vertex AO (separate Female & Male AO for seamless morphing) and signed mean curvature to deepen velvet shadows inside the spinal furrow, under-breasts, collarbone hollows, navel, lip parting line, and knuckle creases.
- **Persistent 512×512 GPU UV Thermal & Sheen Memory (`thermal.wgsl` + Möller-Trumbore Raycasting):** Exact parallel 3D surface raycasting (`raycast_skin_mesh`) paints lingering body-heat blush, moisture sheen, and slow-touch goosebump micro-relief directly onto the figure's UV skin map (~10s smooth cooling, toggleable and clearable with `C`).
- **Natural Relaxed Standing Poise & Anatomical Micro-Details:**
  - Replaced stiff 45° A-pose with an organic contrapposto arm & head pose strictly isolated to the 3-segment arm skeleton (zero torso/hip distortion).
  - Topology-locked per-body-part details across Female ↔ Male morphing: radial-fiber hazel-amber eyes with collarette & limbal ring, real upper eyelash geometry, feathered arched eyebrows, vermilion lips with micro-creases, scattered cheek/shoulder freckles, natural feathered areolae & nipples, and millimeter-exact translucent glossy fingernails & toenails.
- **Sensual Skin Finish Presets (`O`):** Added **Matte**, **Natural**, and **Dewy Oil** surface finishes (plus `--finish <matte|natural|oil>` and `--light <rad>` CLI preview flags).

## [0.3.0] - 2026-12-31

### Added
- **Artist-Sculpted CC0 Human Anatomy (`hm08`):** Replaced procedural SDF primitives with Catmull-Clark subdivided MakeHuman `hm08` geometry (`108,144` smooth triangles) supporting continuous **Female ↔ Male** and **Sculpt / Tone** morphing across full bodies, faces, lips, hands, and feet.
- **Three Rendering Modes (`M`):**
  - `Skin`: Physically-based skin with pre-integrated Subsurface Scattering (SSS), multi-octave procedural micro-pores & dermis variation, sclera/iris/pupil eye shading, 4 realistic skin tone presets (*Ivory*, *Olive*, *Bronze*, *Umber*), and real-time GPU tactile skin indentation, tangential drag, breathing, and lingering thermal flush.
  - `Veil` *(default)*: Hybrid realistic sculpted skin draped in 200k+ depth-tested GPU stardust particles that lift smoothly off the skin under touch.
  - `Particles`: Pure high-density GPU constellation (**120k / 200k / 320k**) sampled area-weighted across the subdivided anatomical surface.
- **Editorial Glass UI & Typography:** Redesigned interface with frosted dark-glass floating capsules, real system fonts (`NotoSans`, `NotoSerifDisplay-Italic`, `CaskaydiaMonoNerdFont`), single-row bottom dock, floating **Studio** card (`Tab`), and 4 lighting atmospheres (*Blue Hour*, *Candlelight*, *Moonlit*, *Omarchy Live*).
- **Software Release Lifecycle:** Added `build.rs` compile-time version/git-hash metadata, `-V`/`--version` & `-h`/`--help` CLI flags, `scripts/release.sh`, `CONTRIBUTING.md`, `LICENSE`, and GitHub Actions CI/Release workflows.

### Fixed
- **Wayland Exit Crash (`SIGSEGV` in `libwayland-client.so.0` / `libEGL_mesa.so.0`):** Fixed surface destruction order so `wgpu::Surface` is dropped strictly before `Window` in `CloseRequested`, `KeyQ`, and `ApplicationHandler::exiting`, and pinned desktop backend selection to pure `wgpu::Backends::VULKAN`.
- Improved full-body and paired (`Almost`) camera framing so heads and feet remain comfortably inside the viewport.

## [0.2.0] - 2026-12-31

### Added
- Native **Rust + Vulkan (`wgpu`)** Omarchy desktop application with WGSL GPU compute simulation, bokeh point-sprite rendering, offline `cpal` procedural friction/room/breath audio, Omarchy live theme reading, and desktop launcher installation (`~/.local/bin/almost`, `.desktop`, `.svg`).
- Distinct **Female** and **Male** figures plus 9 sculptural focus views (`Body`, `Face`, `Lips`, `Torso`, `Back`, `Hips`, `Hand`, `Almost`, `Cloud`) and 5 tactile gestures (`Caress`, `Part`, `Draw in`, `Ripple`, `Turn`).
- Headless Vulkan offscreen preview renderer (`--render-preview`).

## [0.1.0] - 2026-12-31

### Added
- Initial architecture, contact solver invariants (zero slip at rest, withdrawal fresh-input latch, optional visual resistance cap), and native Godot 4 / Blender port specification (`docs/GODOT_PORT_SPEC.md`).

[Unreleased]: https://github.com/dhilluthambi3/almost/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/dhilluthambi3/almost/releases/tag/v0.4.0
[0.3.0]: https://github.com/dhilluthambi3/almost/releases/tag/v0.3.0
[0.2.0]: https://github.com/dhilluthambi3/almost/releases/tag/v0.2.0
[0.1.0]: https://github.com/dhilluthambi3/almost/releases/tag/v0.1.0
