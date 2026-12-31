# almost — a study of touch

> *What happens when you stop moving your hand?*

A native Linux **Rust + Vulkan (`wgpu`)** desktop application for Omarchy exploring tactile contact, body-heat warmth, breath, and realistic human anatomy through **108,144 Catmull-Clark subdivided skin triangles**, **120k–320k GPU-computed stardust particles**, and offline procedural audio.

## Install for Omarchy

```bash
./scripts/install.sh
```

Builds the optimized release binary and installs:
- `~/.local/bin/almost`
- `~/.local/share/applications/almost.desktop`
- `~/.local/share/icons/hicolor/scalable/apps/almost.svg`

Launch **Almost** from the Omarchy app launcher (`Super + Space`), or run `almost` directly from your terminal.

## Rendering Modes (`M` to cycle)

- **`Skin`** — Realistic sculpted 3D human anatomy with pre-integrated Subsurface Scattering (SSS), multi-octave procedural skin pores & dermis variation, warm rose blush & lip shading, expressive eyes, 4 skin tone presets (*Ivory*, *Olive*, *Bronze*, *Umber*), and real-time GPU tactile skin indentation, tangential drag, breathing, and thermal flush.
- **`Veil`** *(Default)* — Hybrid sculpted realistic skin draped in a living constellation of **200,000+ GPU particles** that lift off the skin into lingering rose-gold embers everywhere you caress, part, or linger.
- **`Particles`** — Pure high-density GPU constellation (**120k / 200k / 320k**) sampled area-weighted across the subdivided anatomical surface with Fresnel blue-hour moonlight rim lighting and thermal trails.

## Anatomy & Focus Views (`1`–`9`)

- **Female & Male** continuous morphing (`G` to toggle, or smooth slider in **Studio**) + **Sculpt / Tone** slider, built on the CC0 public-domain MakeHuman `hm08` artist-sculpted mesh (see [assets/anatomy/LICENSE-CC0.txt](assets/anatomy/LICENSE-CC0.txt)).
- **9 Curated Focus Views:** `1 Body` · `2 Face` · `3 Lips` · `4 Torso` · `5 Back` · `6 Hips` · `7 Hand` · `8 Almost` (two figures centimeters apart: `F + M`, `F + F`, or `M + M`) · `9 Cloud` (`Space` scatter/gather).

## Expressive Touch & Shortcuts

| Control | Action |
|---|---|
| `Left Drag` | Touch (`Caress`, `Part`, `Draw in`, `Ripple`, or `Turn`) |
| `Hold Still` | Linger — zero friction sound, builds body-heat warmth & cardiac pulse |
| `Scroll while touching` | Adjust contact weight (starts light on every fresh touch) |
| `Right Drag` / `Scroll` | Orbit 360° / Zoom |
| `M` | Switch `Skin` ↔ `Veil` ↔ `Particles` |
| `G` | Toggle **Female ↔ Male** (or cycle `F+M / F+F / M+M` in `8 Almost`) |
| `1` – `9` | Switch anatomical focus view |
| `Space` | Scatter / Gather constellation cloud |
| `Tab` | Open / close floating frosted-glass **Studio** drawer |
| `H` | Pure gallery mode (hide all UI) |
| `F` / `F11` | Borderless fullscreen |
| `R` | Reset camera framing |
| `Esc` | Immediate contact release, audio mute & opaque privacy pause (`Q` to quit) |

## Headless Vulkan Preview CLI

```bash
almost --render-preview out.png --mode skin --sex female --form face --tone olive
almost --render-preview out.png --mode veil --pair fm --form almost --density 260000
almost --render-preview out.png --mode particles --sex male --form body --density 320000
```
