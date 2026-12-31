# Contributing & Release Lifecycle

**almost** follows [Semantic Versioning 2.0.0](https://semver.org/), [Conventional Commits](https://www.conventionalcommits.org/), and a clean trunk-based branching model.

## Branching Model

- **`main`** — Always green, releasable, and tagged with `vX.Y.Z` for each release.
- **`feat/<topic>`** — New features or artistic/shader additions (merged via PR once CI passes).
- **`fix/<topic>`** — Bug fixes, crash fixes, and anatomical/UI polish.
- **`release/vX.Y.Z`** — Optional stabilization branch for larger minor/major releases.

## Commit Convention

Use concise Conventional Commit messages:

- `feat(anatomy): add contrapposto pose blending`
- `fix(wayland): destroy wgpu surface before window close`
- `perf(sim): reduce workgroup register pressure in sim.wgsl`
- `docs(readme): document keyboard shortcuts`
- `chore(release): v0.4.0`

## Local Pre-Commit / Pre-PR Verification

Run the same checks enforced by GitHub Actions CI before pushing:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

To inspect visual changes to shaders or anatomy without opening a window:

```bash
./target/release/almost --render-preview /tmp/check.png --mode veil --sex female --form body
```

## Cutting a Release (SemVer)

1. Move completed items in `CHANGELOG.md` under `## [Unreleased]`.
2. Run the release helper from a clean `main` branch:

```bash
./scripts/release.sh patch   # 0.3.0 -> 0.3.1
./scripts/release.sh minor   # 0.3.0 -> 0.4.0
./scripts/release.sh major   # 0.3.0 -> 1.0.0
# or an explicit version:
./scripts/release.sh 0.4.0
```

3. Push the release commit and annotated tag:

```bash
git push origin main --follow-tags
```

Pushing a `v*.*.*` tag automatically triggers `.github/workflows/release.yml`, which compiles the stripped Linux x86_64 release binary, builds `almost-vX.Y.Z-linux-x86_64.tar.gz` + `.sha256`, and publishes the GitHub Release.

4. Reinstall locally for Omarchy:

```bash
./scripts/install.sh
almost --version
```
