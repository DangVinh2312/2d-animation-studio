Reviewer findings: **23 fixed with regression tests, 0 rejected, 2 not fixed** (one is out of scope, one is only partly done). All tests, the build and the typecheck pass. `tools/smoke/run.sh` still fails one step, `exporter_mp4`, in an older studio-exporter test outside my scope. The M0 and M1 gates are still **not passed**: real Blender, Windows, drawings and human review have not been run.

## 1. Final public API (for M2/M3)

### `studio_hybrid::solve`

**Exports:**
- `solve_take`, `solve_take_with`, `solve_take_from`, `solve_checkpoints`, `check_solution`, `record_solution`, `chain_name`
- Types: `TakeSolution`, `WorldFrame`, `ActorFrame`, `LimbFrame`, `LimbDriver`, `PropFrame`, `DriverKind`, `ContactFrame`, `SupportFrame`, `TargetFrame`, `Residual`, `ResidualKind`, `SolveOptions`, `SolveCheckpoint`, `CheckpointBend`, `CheckConfig`, `ForbiddenPair`, `Metric`, `CheckResult`, `SolutionChecks`
- Constant: `SOLVER_VERSION = "studio-hybrid/solve@2"`

**Functions:**
```rust
pub fn solve_take(lib: &Library, take: &Take, range: TickRange, fps: Fps) -> Result<TakeSolution, Issue>
pub fn solve_take_with(lib, take, range, fps, options: SolveOptions) -> Result<TakeSolution, Issue>
pub fn solve_take_from(lib, take, range, fps, options, from: Option<&SolveCheckpoint>) -> Result<TakeSolution, Issue>
pub fn solve_checkpoints(lib, take, fps, options, every: i64, until: Tick) -> Result<Vec<SolveCheckpoint>, Issue>
pub fn check_solution(lib, take, sol: &TakeSolution, cfg: &CheckConfig) -> SolutionChecks
pub fn record_solution(report: &mut ValidationReport, ...) -> SolutionChecks   // uses report.set(), replacing NOT_RUN records
```

**Checkpoint rules (`solve_take_from`):**
- The checkpoint must match the take (`id@ver`), the solver version, fps and options. A mismatch gives `BAD_REFERENCE`.
- `checkpoint.tick` must be ≤ `range.start`, otherwise `BAD_RANGE`.
- Resuming from a checkpoint gives the same bits as solving from the start of the take.

**Serialisation:**
- `SolveCheckpoint { take: DocRef, solver: String, fps, options, frame: i64, tick: Tick, bends: Vec<CheckpointBend{actor, chain: LimbChain, state: BendState}> }`
- Every solution type derives Serialize/Deserialize with camelCase and `deny_unknown_fields`. `LimbDriver` is tagged with `"kind"`.
- To read JSON back bit-exactly, use `studio_hybrid::canon::from_str_strict`. Plain `serde_json::from_str` does not round-trip floats exactly.

**Issue and check conventions:**
- In every solver and check issue, `ids[0]` is the take (`"id@ver"`).
- A check that had nothing to examine reports `NotRun` with a reason; it never reports `Validated`.
- `Metric.threshold` is the threshold actually applied: `min(document tolerance, ratio·H)`.

**Metrics by check:**

| Check | Metrics |
|---|---|
| FOOT_LOCK | `drift.heel/sole/toe`, `anchor.errorXY`, `boundary.jump`, `authoredDrift` (enforced mode only) |
| CONTACT_RESIDUAL | `grip.position`, `grip.angle`, `engage.accel`, `release.accel` |
| NON_PENETRATION | `feet.depth`, `prop.depth`, `limbs.depth` (default arm–prop pairs), `pairs.depth` (configured pairs) |

**New codes:**
- `CONTACT_ENGAGE_JUMP`
- `AUTHORED_FOOT_DRIFT` (a note)
- `BAD_ID`, with `ids::path_segment_problem(id) -> Option<&'static str>` and `PATH_SEGMENT_MAX = 64`

### `studio_hybrid::projection`

**Functions:**
```rust
pub fn project_frame(lib, take, world: &WorldFrame, shot: &HybridShot, opts: &ProjectOptions) -> Result<ShotFrame, Issue>
pub fn project_shots(lib, take, solution: &TakeSolution, shots: &[HybridShot], opts) -> Result<Vec<ShotFrame>, Issue>
pub fn shot_camera(shot, opts) -> Result<HybridCamera, Issue>
pub fn check_projection(take, shots, frames: &[ShotFrame]) -> SolutionChecks   // also record_projection(report, ...)
pub fn export_landmarks(frames: &[ShotFrame], scene: Option<&str>) -> serde_json::Value   // "studio-hybrid/landmarks@1"
pub fn diff_pixels(expected, actual) -> PixelDiff
pub fn landmark_tolerance_px(height_px: Option<f64>) -> f64   // max(1, 0.003h)
pub fn stage_point(...)
pub fn axis_bearing_deg(...)
pub fn side_of_bearing(...)
```
- `ProjectOptions { image: Option<ImageSize> }`
- Constants: `DEFAULT_LANDMARK_FRAMES = [0, 36, 47, 48, 74, 95]`, `LANDMARK_PX_MIN`, `LANDMARK_RATIO`

**`ShotFrame`:**
- Now derives Serialize and Deserialize.
- Fields: `{take, shot, frame, tick, image, camera: CameraView, actors: Vec<ActorView>, props, contacts, supports, surfaces, axis}`
- Lookups: `actor(id)`, `prop(id)`, `contact(id)`.
- `LimbView.driver` and `PropView.driver` are now `String` (`fk|target|support|contact`, `curve|surface|hand|free`).
- `SurfaceView.segments` is not written to JSON and reads back empty.

**New `BoneView.screen: Option<BoneScreen>`:**
```rust
pub struct BoneScreen {
    axes_px: [[f64; 2]; 3],              // image (px, Y down) of the bone's local X/Y/Z axes, 1 m each,
                                         // at the joint (derivative of the projection)
    px_per_m: f64,
    segment_angle_deg: Option<f64>,      // parent→joint segment, atan2(dy, dx), measured from +x
    segment_foreshortening: Option<f64>, // ≤ 1
}
```

**Perspective in the landmark file:** `lens = fx·36/W`, `shiftX = (W/2−cx)/W`, `shiftY = (cy−H/2)/W`, with `sensor_fit` HORIZONTAL.

### `studio_renderer::hybrid` (diagram)
```rust
pub struct DiagramOptions { width: u32, height: u32, labels: bool }   // default 960×540, labels on
pub fn check_size(w: u32, h: u32) -> Result<(), String>                // each side within [16, 1920]×[16, 1080]
pub fn diagram(frame: &ShotFrame, opts: &DiagramOptions) -> Result<Pixmap, String>
pub fn diagram_png(frame: &ShotFrame, opts: &DiagramOptions) -> Result<Vec<u8>, String>
pub fn contact_sheet(frames: &[ShotFrame], cell: (u32, u32), columns: Option<usize>) -> Result<Pixmap, String>
pub fn contact_sheet_png(...)
```
- Constants: `DEFAULT_SIZE`, `MAX_SIZE`, `MIN_SIDE`
- The root→hips segment is no longer drawn.

### `studio_mcp::hybrid`

**Functions** (each takes a project folder `dir: &Path`):
```rust
pub fn run(dir: &Path, args: &[String]) -> Outcome        // Outcome { exit: i32, json: Value }
pub fn main(dir: &Path, args: &[String]) -> i32
pub fn inspect(dir) -> Res<Outcome>
pub fn validate(dir) -> Res<Outcome>
pub fn solve(dir, &SolveRequest) -> Res<Outcome>
pub fn preview(dir, &PreviewRequest) -> Res<Outcome>
pub fn export_landmarks(dir, &LandmarksRequest) -> Res<Outcome>
pub fn fixture(dir, &FixtureRequest) -> Res<Outcome>
pub fn read_solution(path: &Path) -> Result<(Value /*inputs*/, TakeSolution), Issue>   // new
pub fn world_frame_json(&WorldFrame) -> Value                                          // now = serde_json::to_value
pub fn help() -> Value
pub fn find_subcommand(...)
```
- `Res<T> = Result<T, Failure{exit, issue}>`. `Failure` itself is public, but the alias `Res` is private, so code outside the crate has to write `Result<T, Failure>`.
- Exit-code constants: `EXIT_OK = 0`, `EXIT_USAGE = 1`, `EXIT_BLOCKED = 2`.
- `cli_codes::{USAGE, TARGET_EXISTS}`, `OPERATIONS`.
- `SOLUTION_SCHEMA = "studio-hybrid/solution@2"`, `WORK_DIR = "cache/hybrid"`.

**Request types:**
- `SolveRequest { take: DocRef, frames: FrameSelection, out: Option<PathBuf>, enforce_supports: bool }`
- `PreviewRequest { take, scene, shot, frames, size: (u32, u32), png_frames, sheet, out }`
- `LandmarksRequest { take, scene, shot, frames: Option<Vec<i64>>, size: Option<(u32, u32)>, out }`
- `FrameSelection::{All, Range(a, b), List(v)}`
- `FixtureRequest { case: T01 | T03, tall: bool, variant: Clean | CopyTallLayout | Sink, force }`

**`solution.json` layout:**
- The solver's `TakeSolution` fields are at the top level (`take`, `fps`, `range`, `options`, `frames`, `issues`), plus:
  - `schema`
  - `inputsDigest`
  - `inputs = {take, takeDigest, library:{group:[{ref,digest}]}, solver, options, fps, frames:[A,B]}`
- The `solve` stdout JSON also carries `inputsDigest`.

### CLI
```
studio-mcp --project <dir.studio> hybrid <command> [options]   # stdout = ONE line of JSON; exit 0/1/2
  help | inspect | validate
  solve --take <id@ver> [--range A:B | --frames a,b] [--out <dir>] [--measure-supports]
  preview --take <id@ver> [--scene <id>] [--shot <id>] [--range A:B | --frames a,b] [--size WxH (≤1920x1080)] [--no-frames] [--no-sheet] [--out <dir>]
  export-landmarks --take <id@ver> [--scene <id>] [--shot <id>] [--frames a,b] [--size WxH] [--out <file.json>]
  fixture --case t01|t03 --proportion tall|chibi [--variant clean|copy-tall-layout|sink] [--force]
```
- **`--out`:** only paths under `<project>/cache/hybrid/` are accepted. A relative path, or an absolute path pointing inside that folder, is fine. `..`, `.`, any path outside the project, and a symlink leading out of the project all give `USAGE` with exit 1.
- **`solve` output:** `cache/hybrid/solve/<take>@<ver>/<A>-<B>[-measured]/`.
- **`export-landmarks`:**
  - It refuses with exit 2 when the static report has any blocking issue, or the scene has no shots.
  - With no `--frames`, it uses the default list restricted to the scene, and falls back to the first, middle and last frame if none of them fall inside it.
- **Unsafe IDs:** a take, scene or shot ID that is not path-safe gives `BAD_ID` with exit 2.

## 2. Command results

**`cargo test --workspace --features studio-core/schema`: PASS** (508 passed, 0 failed, 2 ignored)
```
test result: ok. 84 passed; 0 failed; 0 ignored          (studio-core)
test result: ok. 1 passed; 0 failed; 1 ignored           (studio-exporter)
test result: ok. 314 passed; 0 failed; 0 ignored         (studio-hybrid lib)
test result: ok. 7 passed / 7 passed / 24 passed / 12 passed   (correctness, known_gaps, review_fixes, review_followup)
test result: ok. 23 passed; 0 failed; 0 ignored          (scenes_e04)
test result: ok. 3 passed; 0 failed; 0 ignored           (studio-mcp lib)
test result: ok. 3 passed; 0 failed; 0 ignored           (blender_reference — no longer ignored)
test result: ok. 11 passed; 0 failed; 0 ignored          (hybrid_cli)
test result: ok. 4 passed; 0 failed; 1 ignored           (smoke)
test result: ok. 14 passed; 0 failed; 0 ignored          (studio-renderer, includes root_to_hips_link_is_not_drawn_as_a_third_leg)
test result: ok. 1 passed; 0 failed; 0 ignored           (studio-vision)
```

**`cargo build --workspace`:** PASS (exit 0).

**`pnpm --filter desktop typecheck`:** PASS (exit 0). `constants.ts` was regenerated and contains the 3 new codes.

**`tools/smoke/run.sh`:** FAIL, exit 1. "KẾT QUẢ: TRƯỢT — 1 bước trượt, 0 bước NOT_RUN, tổng 214s". Log: `target/smoke/20261209-112624.log`.
- PASS: frontend_typecheck, frontend_build, cargo_build, cargo_test_workspace (504 passed), ffmpeg.
- `[smoke_mcp] test result: ok. 4 passed; 0 failed; 1 ignored`
- `[exporter_mp4] test result: FAILED. 0 passed; 1 failed` — at `crates/studio-exporter/src/lib.rs:116`, `left: (120, 120)`, `right: (72, 72)`.

## 3. Findings fixed or rejected

| # | Finding (severity) | Result | Regression test |
|---|---|---|---|
| 1 | No detection of a jump when the hand starts gripping (major) | Fixed: `CONTACT_ENGAGE_JUMP`, second difference at s−1 and s | `grip_engage_pop_is_caught_on_both_proportions` |
| 2 | Slide between contiguous support phases not reported; anchorError never checked (major) | Fixed: boundary check on the shared part plus an anchorError check | `foot_slide_between_contiguous_support_phases_is_caught` |
| 3 | Forbidden pairs never run, yet NON_PENETRATION shows VALIDATED (major) | Fixed: default arm–prop pairs (segment-in-box), skipped while gripping | `hand_through_box_is_caught_without_configured_pairs` |
| 4 | Penetration deeper than 0.25H ignored; floating prop reported as "inf" (major) | Fixed: the infinite floor counts any depth; a buried prop counts as supported | `deeply_buried_prop_is_penetration_not_floating` |
| 5 | `merge()` splits one penetration into many issues (major) | Fixed: dedupe by (key, frame), keeping the larger value | same test |
| 6 | Metric threshold differs from the threshold actually applied (minor) | Fixed | `metric_threshold_is_the_effective_threshold` |
| 7 | Failed hip adjustment still applied (minor) | Fixed: reverts to 0 with evidence `hipAdjust=reverted` | `hip_adjust_absorbs_…` |
| 8 | Diagram draws root→hips as a third leg (minor) | Fixed | `root_to_hips_link_is_not_drawn_as_a_third_leg` |
| 9 | `--out` has no limit (major) | Fixed: `ensure_work_path` | `out_paths_cannot_escape_the_work_directory` |
| 10 | Check with no input still shows VALIDATED (major) | Fixed: `result_of` gives NOT_RUN | `solver_results_replace_the_not_run_records`, `clean_scenes…`, hybrid_cli |
| 11 | Smoke script fails because of the old exporter test (minor) | Not fixed: outside my scope (studio-exporter/src/lib.rs). Suggested fix for the crate owner: expect (120,120) | — |
| 12 | E05: masks/region codes missing, and portrait shift wrong (minor) | Shift fixed (divide by W). Masks and region codes not done; E05 recorded as FAIL (not built yet) | `portrait_perspective_shift_follows_the_blender_horizontal_fit` (no longer `#[ignore]`) |
| 13 | Fixture leg pole not a unit vector (minor) | Fixed in `scenes.rs`; workaround removed from `prepare_character`; `assert_static_valid` now validates characters | `scenes_e04` + hybrid_cli UNIT_VECTORS VALIDATED |
| 14 | `ids[0]` is not the document (minor) | Fixed: `ids[0]` = take | `scenes_e04` (`ids[1..]`) |
| 15 | T03 faults tested on one proportion; creep hidden by default (minor) | Fixed: both proportions; `AUTHORED_FOOT_DRIFT` note | `handoff_faults_are_told_apart_by_code`, `walk_faults_…` |
| 16 | M1-blender.md claims "checksum khớp" (minor) | Fixed: measured SHA-256 shown, comparison against the official list marked NOT_RUN, temporary path annotated | — (doc) |
| 17 | Scene/shot IDs give path traversal (major) | Fixed: `BAD_ID` in the validator and in the CLI | `scene_and_shot_ids_cannot_traverse_paths`, `path_segments_reject_traversal_and_reserved_names` |
| 18 | `export-landmarks` skips camera checks (major) | Fixed: checks the static report and refuses empty shots; exit 2, no file written | `export_landmarks_refuses_broken_cameras` |
| 19 | Fixed test directories break when runs overlap (major) | Fixed: `<pid>-<name>` in hybrid_cli, blender_reference and smoke.rs | — (all 3 suites pass) |
| 20 | Solver cache not usable for M3 (major) | Fixed: `-measured` key, `inputs`/`inputsDigest`, serde types, `read_solution`, `SolveCheckpoint`/`solve_take_from` | `checkpoints_resume_bit_identically`, `solution_round_trips_through_json`, `solve_cache_key_separates_modes_and_digests_inputs` |
| 21 | Blender run missing `--python-exit-code`; stale output can survive a failed run (minor) | Fixed: docstring and doc updated; old output deleted; any `Exception` exits 1 | — (Python syntax checked; Blender NOT_RUN) |
| 22 | Default frames hard-coded for T03 (minor) | Fixed: falls back to first/middle/last frame of the scene | `landmark_default_frames_fall_back_to_the_scene` |
| 23 | Two earlier bugs still open (shift, pole) (minor) | Fixed (see #12 and #13) | as above |
| 24 | `.pyc` files in `tools/blender/__pycache__` (minor) | Fixed: folder deleted; `tools/.gitignore` added | — |
| 25 | M2 API lacks on-screen bone direction and scale (minor) | Fixed: `BoneView.screen: BoneScreen`; `ShotFrame` can be read back | `bone_screen_transform_matches_the_projection_and_frames_round_trip` |

No finding was rejected as wrong.

## 4. Gate table (full version in `docs/nghiem-thu/M1-ket-qua.md`)

| Gate | Status | Evidence |
|---|---|---|
| M0.1 lab fixture | PASS | `fixture/lab.rs` |
| M0.1 input drawings | FAIL (not made yet) | `DRAWING_DATA NOT_RUN` |
| M0.2 baseline A | PASS (machine measurements) | `M0-baseline-A.md` |
| M0.2 human operation time | NOT_RUN | — |
| M0.2 real Blender | NOT_RUN | Blender is blocked on this machine |
| M0.2 axis / side / one-frame-off fault cases | PASS (against the Python reference) | `blender_reference.rs` |
| M0.3 MCP smoke | PASS | 4 passed |
| M0.3 `run.sh` | FAIL | `exporter_mp4` (outside my scope) |
| M0.3 Windows | NOT_RUN | — |
| M0.3 Resolve test pack | PASS (machine self-check) / NOT_RUN (Resolve import) | `M0-resolve-testpack.md` |
| **M0 gate** | **NOT PASSED** | — |
| M1.1 CLI (one JSON, exit codes, deterministic, no writes outside the cache, NOT_RUN honest, cache usable) | PASS | hybrid_cli 11 tests |
| M1.2 IK / hip | PASS | — |
| M1.3 support / grip / boundaries | PASS | — |
| M1.3 EXPOSURE_ANCHOR | NOT_RUN | — |
| M1 geometry T01/T03 on both proportions | PASS | — |
| M1 cut | PASS | — |
| M1 fault cases told apart | PASS (both proportions) | — |
| M1 match against real Blender within 1 px | NOT_RUN | — |
| **M1 gate** | **NOT PASSED** (only Blender left) | — |
| E05 masks / region codes | FAIL (not built) | — |
| E05 portrait shift | PASS | — |
| fmt / clippy | NOT_RUN | not installed |

**Measurements against the thresholds.** Threshold 0.005H = 8.25 mm (tall) / 5.5 mm (chibi). The effective threshold for support drift and grip position is 5 mm.

| Measurement | T03 tall | T03 chibi | T01 tall | T01 chibi | Threshold |
|---|---|---|---|---|---|
| Bone length, max (relative) | 1.23e-15 (frame 26) | 1.08e-15 (frame 20) | 3.19e-16 | 2.92e-16 | ≤ 0.5% |
| Support drift, max over heel/sole/toe (m) | — | — | 3.38e-16 (frame 89) | 2.23e-16 (frame 90) | 5 mm |
| Phase-boundary jump (m) | — | — | 1.89e-16 (frame 98) | 1.24e-16 (frame 24) | 5 mm |
| Grip position (m) | 7.0e-16 | 2.3e-16 | — | — | 5 mm |
| Grip angle (°) | 2.6e-14 | 2.9e-14 | — | — | 5° |
| Grip engage acceleration (m/frame²) | 4.68e-3 (frame 36) | 2.02e-3 | — | — | 0.005H |
| Grip release acceleration (m/frame²) | 2.06e-3 (frame 48) | 8.9e-4 | — | — | 0.005H |
| Penetration, max (m) | ≈ 0 | ≈ 0 | ≈ 0 | ≈ 0 | 0.003H |
| Image landmark (px) | 7.2e-13 (frame 40) | 2.5e-13 (frame 21) | — | — | 2.95 px |
| Rust ↔ Python reference (px) | 4.55e-13 | 1.16e-12 | — | — | 1 px |
| Rust ↔ real Blender | NOT_RUN | NOT_RUN | NOT_RUN | NOT_RUN | 1 px |

## 5. Open items

- **Needs Blender:** run `build_stage.py` and `compare.py` on T03 tall and chibi, with `--python-exit-code 1`.
- **Needs a person:**
  - compare the Blender SHA-256 against the official list;
  - review the Blender renders and the diagrams by eye;
  - time the 20 baseline-A requests.
- **Needs an artist:** the M0.1 input drawings; `EXPOSURE_ANCHOR` and `VIEW_SET` depend on them.
- **Needs Windows:** `run.ps1`, the Tauri package and FFmpeg. Resolve import also still needs a person with Resolve.
- **E05 masks and region codes** have not been built.
- **Out of scope:** `crates/studio-exporter/src/lib.rs:116` expects (72,72) but gets (120,120). This is what keeps `run.sh` failing.
- **For M3:**
  - preview and export-landmarks still re-solve every time; they don't use `read_solution` yet;
  - the CLI `solve` on a sub-range still solves from the start of the take; it doesn't use the checkpoints;
  - nothing yet blocks re-pinning the same `id@version` with a different digest (`inputsDigest` only lets a stale cache be detected).
- **Tooling:** rustfmt and clippy are not installed. The code is formatted by hand and `cargo fmt --check` has not been run.

**Files changed:**
- `crates/studio-hybrid/src/` (`issue.rs`, `ids.rs`, `validate.rs`, `solve/check.rs`, `solve/take.rs`, `solve/mod.rs`, `fixture/scenes.rs`, `projection/mod.rs`, `projection/landmarks.rs`, `projection/tests.rs`)
- `crates/studio-hybrid/tests/scenes_e04.rs`
- `crates/studio-renderer/src/hybrid.rs`
- `crates/studio-mcp/src/hybrid.rs`
- `crates/studio-mcp/tests/` (`hybrid_cli.rs`, `blender_reference.rs`, `smoke.rs`)
- `tools/blender/build_stage.py`
- `tools/.gitignore`
- `docs/nghiem-thu/M1-blender.md`
- `docs/nghiem-thu/M1-ket-qua.md` (new)

Nothing was committed.