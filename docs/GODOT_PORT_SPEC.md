# *almost* — Native Godot 4 & Blender Port Specification

This document maps the playable WebGL2 / TypeScript architecture in `src/` directly onto a native Linux **Godot 4.4+** application with **Blender 4.x** authored characters, matching Pages 7, 8, and 15 of the design brief.

---

## 1. Module-to-Node Mapping (1:1 Architecture)

| WebGL2 / TypeScript (`src/`) | Native Godot 4 Equivalent | Notes |
|---|---|---|
| `core/types.ts` (`ContactEvent`) | `res://core/contact_event.gd` (`RefCounted` / `Resource`) | Single immutable-per-tick event published by `ContactSolver` and read by Hand IK, Surface Deformer, Audio, Character Director, Particle Mode, and Haptics. |
| `core/inputAdapter.ts` | `res://core/input_adapter.gd` (`Node`) | Reads `InputEventMouseMotion`, `InputEventMouseButton` (`pressure` & `tilt` for Linux Wayland/X11 stylus tablets via Godot Pen Pressure), and `Input.get_joy_axis` / `Input.start_joy_vibration` (brief 35–45 ms fold-giveaway pulses only). |
| `core/characterDirector.gd` | `res://core/character_director.gd` (`Node`) | Drives `AnimationTree` layers independently: breathing cycle, blinking (`eye_no_contact` proximity pre-blink), gaze `LookAtModifier3D`, head yaw/pitch blend, subtle smile decay, and withdrawal latch. |
| `core/contactSolver.ts` | `res://core/contact_solver.gd` (optional C++ GDExtension if >1.2 ms/tick) | Runs in `_physics_process` at `120 Hz` (2 fixed substeps per 60 Hz frame, Page 8). Implements LuGre stick-slip, relative slip = `|v_hand - v_surface|`, optional `≤ 8%` / `2 mm` visual resistance cap, and fresh-input withdrawal latch. |
| `scene/surfaceMesh.ts` | `res://scene/deformable_surface.gd` + `MeshDataTool` / Compute Shader | Acquires triangle index + barycentric weights `(u, v, w)` once on raycast; evaluates posed vertex positions via `Skeleton3D` skinning each physics tick even at zero input. |
| `scene/handRig.ts` | `res://scene/hand_rig.gd` + `SkeletonIK3D` / `SkeletonModifier3D` | Full shoulder→elbow→wrist IK (`TwoBoneIK` / `SkeletonModifier3D`), wrist normal roll, sequential finger settle (`Space` / LB), "Still Hand" head-turn follow (`0..8°`) and progressive finger opening (`8..20°`), plus a `Decal` node for proximity fingertip shadow. |
| `particles/particleSystem.ts` | `res://particles/constellation.gd` + `RenderingDevice` Compute Shader | 36,000+ GPU particles bound to posed surface triangles by area-weighted CDF + barycentric weights; ID-preserving depth-arc transitions and shared boundary gate. |
| `audio/sensoryAudio.ts` | `res://audio/sensory_audio.gd` + `AudioStreamPlayer3D` | Slip-gated dry satin/knit/skin loop or `AudioStreamGenerator` procedural grain + `AudioEffectBandPassFilter`, 3D-positioned window room tone, passing street ambience, and independent breath. |

---

## 2. Blender Authoring & Export Checklist (`.glb` / glTF 2.0)

1. **Rigging (`Character` & `PlayerArm`):**
   - Author an original adult head and body with separate eye meshes, eyelid bones/blend shapes (`blink_L`, `blink_R`, `smile_soft`, `cheek_raise`), jaw bone, neck/head chain, and ribcage breathing bone.
   - Author the player's arm with a complete `shoulder -> upper_arm -> forearm -> wrist -> 5x3 finger phalanges` chain.
2. **Continuous Painted Attribute Maps (Page 5):**
   - Paint 3 vertex color attributes (or packed RGBA texture `contact_maps.png`) directly in Blender so transitions across regions never hit an invisible seam:
     - **R (`softness`)**: `0.15` bony brow/temple/jaw/knee → `0.90` cheek/outer thigh.
     - **G (`grip`)**: `0.25` satin → `0.68` skin → `0.88` ribbed knit.
     - **B (`region_id`)**: Quantized region channel (`0 = eye_no_contact`, `1 = cheek_temple`, `2 = jaw_neck`, `3 = collarbone_knit`, `4 = forearm_skin`, `5 = satin_thigh`, `6 = hands_wrist`).
     - **A (`material_id`)**: `0.0 = skin`, `0.5 = knit`, `1.0 = satin`.
3. **Cloth Patch & Painterly Shading:**
   - Separate the contacted satin thigh drape and ribbed knit sleeve panel as dedicated sub-meshes with clean quad topology (~4k–8k quads each) so only the contacted cloth panel + neighboring seams run local XPBD / viscoelastic deformation while the rest stays pinned to skeletal animation (Page 8).
   - Export as `.glb` with vertex colors, tangents, and `Y-up` enabled. You can drop any intermediate Blender export directly into the **Sensory Lab → Custom `.glb` Slot** in the WebGL2 studio to test contact feel immediately!

---

## 3. Native Linux / Omarchy Integration Notes (Page 7 & 10)

- **Windowing:** Forward+ Vulkan renderer, resizable window + borderless fullscreen (`DisplayServer.WINDOW_MODE_FULLSCREEN`), `max_fps = 60` or display refresh, `physics_ticks_per_second = 120`.
- **Focus Loss & Safety:** Connect `NOTIFICATION_APPLICATION_FOCUS_OUT` and `NOTIFICATION_WM_WINDOW_FOCUS_OUT` in `main.gd` to immediately call `contact_solver.force_release(true)`, `Input.stop_joy_vibration(0)`, mute the `Friction` audio bus, hide the 3D viewport behind an opaque `ColorRect` Pause menu (never showing the last frame), and require explicit `Resume`.
- **Zero Telemetry / Local Settings Only:** Persist only `user://settings.cfg` (`ConfigFile`); disable all networking, webcam, and recording modules.
- **When to add a C++ GDExtension:** Profile `deformable_surface.gd` on the target Linux laptop first. Only move the local XPBD cage solver into a small C++ GDExtension (`godot-cpp`) if single-frame contact + deformation time exceeds `2.5 ms` at 60 fps.
