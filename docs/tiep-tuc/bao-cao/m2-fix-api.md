# M2: verified findings fixed, acceptance report written

All four checks pass, but the **M2 gate still does not pass**. T02 fails on all three combinations other than tall 3/4, and T03 has not been shown from two genuinely different view directions. The human-viewer check, the artist checks and Windows are NOT_RUN.

The acceptance report is written: `docs/nghiem-thu/M2-ket-qua.md`. The evidence README is corrected: `docs/nghiem-thu/M2-anh/README.md`. Nothing was committed, stashed, checked out or reset. All art is "tranh thử do dự án sở hữu, chưa duyệt mỹ thuật" and no artist or viewer took part.

## Command results
| Command | Result |
|---|---|
| `cargo test --workspace --features studio-core/schema` | 657 passed, 0 failed |
| `cargo build --workspace` | Builds. Only warnings are 5 ts-rs "failed to parse serde attribute" from `alias` in studio-core, which I did not touch; no new warnings |
| `pnpm --filter desktop typecheck` | `tsc --noEmit` passes. Binding change: `ArtSetIndex.importIssues?: Array<Issue>` |
| `bash tools/smoke/run.sh` | `KẾT QUẢ: ĐẠT — mọi bước đã chạy và đạt, tổng 346s` (log `target/smoke/20261209-174807.log`) |

## Behaviour changes you will notice
- **Measuring landmarks on the deformed mesh exposed real errors in clean chibi T02.** The elbow is off by 2.23 px (3/4) and 2.28 px (side) at deep bend, against a 1.76–1.80 px tolerance. This is now IMAGE_ANCHOR_ERROR (block). I updated the affected tests to assert this outcome, limited to elbow.R in frames where the mesh flips, rather than hide it.
- **MESH_FLIP is now a block**, per SPEC line 464 ("Đảo dấu ngoài chuyển hình được phép là lỗi"). An approved exception downgrades it. As a result T02 tall side is now FAILED: 35 triangles of `lan.legs.q` flip.
- **Unapproved correctives:** in preview they are applied with a note (CORRECTIVE_NOT_APPROVED). In export they are not applied, and a review issue says so.
- **The box view pitch domain is now [−15°, 15°].** high-camera therefore produces 7 tickets instead of 6, adding one for the box.

## Gate table
| Condition | Status | Evidence |
|---|---|---|
| T02 on the final image, 2 cameras × 2 proportions | **FAIL** | tall 3q REVIEW; tall side FAILED (MESH_FLIP on legs); chibi 3q FAILED (MESH_FLIP @20/28, IMAGE_ANCHOR_ERROR 2.23 px @28); chibi side FAILED (BEND_SIDE_MISMATCH 27–33, MESH_FLIP, IMAGE_ANCHOR_ERROR 2.28 px) |
| T03 on the final image, 2 cameras × 2 proportions | **FAIL (not proven)** | 0 blockers in 4/4 (3 REVIEW not yet reviewed by anyone, chibi s02 VALIDATED). s01 and s02 look from the same direction. The `q-camera` variant (30°/15°) exists but its final image has not been rendered |
| Recognise people, pose, box handover with sound off | **NOT_RUN** | Needs human viewers; procedure in section 5 of the report |
| Intentional open stroke accepted | PASS | `declared_open_stroke_is_accepted_as_note` (now with `ink.openGrowthW` and INK_OPEN_TOO_WIDE) |
| Exposed joint caught | PASS (review) | `exposed_joint_…`, `joint_ring_…`, `alpha_hole_…`, OPEN_END_UNDECLARED |
| Ticket for out-of-domain view | PASS | `back_camera_…`, `high_camera_…` (7 tickets), `review_m2_drawing_domain_narrower_than_view_needs_drawing` |
| E02 import / approval / rights | PASS | `art_import.rs` (17 tests), `review_m2_import_hardening`, `review_m2_render_gates_…` |
| E06 selection / mirror / correctives / finger layers | PASS; 12-pose test sheet **NOT_RUN** | `view_select.rs` (26), `select::tests` (2) |
| E07 output, determinism, anchor on mesh, jitter in joint band | PASS; EXPOSURE_ANCHOR **NOT_RUN** | `hybrid_final_m2.rs` (13); 243 PNGs byte-identical across two `--no-cache` runs |
| Windows; rustfmt/clippy | NOT_RUN | Need a Windows machine; the tools are not installed here |

## Measurements (release, 960×540)
- **Image landmark error (`landmark.imagePx`, max / worst frame):** tall T02 0.58 @22 (3q) and 0.80 @28 (side); chibi T02 2.23 @28 and 2.28 @32 (both FAIL); T03 at or below 0.95 tall and 1.07 chibi, all VALIDATED. Tolerance is max(1 px, 0.003h), where h is the rig's height on the image: 1.47–3.24 px.
- **Grip point after deformation:** at most 3.6e‑13 px against 0.005H ≈ 2.45 px. The check is shown to be sensitive by the vertex-shift test.
- **Ink continuity:**
  - `ink.gapW` is 0 in every case.
  - Tangent deviation reaches 168–179.6° at the inner-elbow joints of the `straight` drawings (INK_TANGENT, review).
  - `ink.widthJump` is 0 everywhere.
- **Jitter (`ink.boilW`, now including the joint band):** at most 0.015w tall and 0.10w chibi, against a 0.5w threshold.
- **Render time for 2 s (48 frames) at 540p, T02 3q:**

| Proportion | Cold total | Warm total | Cold pixel time | Warm pixel time |
|---|---|---|---|---|
| tall | 3.66–3.76 s | 1.18–1.26 s | 2.57–2.65 s | 69–72 ms |
| chibi | 3.78–3.84 s | 1.16–1.31 s | 2.60–2.76 s | 66–73 ms |

- The evidence images in `docs/nghiem-thu/M2-anh/` are still byte-identical after the fixes. I checked T02 tall and chibi 3/4 with `cmp`.

## Findings: fixed or rejected
| Finding | Result | Regression test |
|---|---|---|
| R1‑1, R3‑M2, R2‑m1: IMAGE_ANCHOR always ≈0 by construction | Fixed. Measured on the deformed mesh (`mesh_landmarks`) and maxed with the analytic position. New static check LANDMARK_SCALE (review) when landmark distance exceeds rig distance by more than 15%. Shortening is not checked, because SPEC 463 allows foreshortening | `review_m2_vertex_offset_corrective_is_caught_on_the_mesh`, `review_m2_static_faults_are_caught` (grip +20/+40), `assert_chibi_elbow_anchor_only` |
| R1‑2: mirrored drawing does not flip `bendSign` | Fixed: `want = -sign` when mirrored, plus hysteresis | `mirrored_drawing_expects_flipped_bend_side` |
| R1‑3: MESH_FLIP only review, T02 not passing | Fixed: MESH_FLIP is now a block. The T02 gate is recorded honestly as FAIL | `mirrored_forearm_frame_flips_mesh` |
| R1‑4, R2‑m1: INK_STABILITY skips the joint band | Fixed: leave-one-out local affine over ±3 samples | `boil_measures_joint_band_samples_with_local_affine` |
| R1‑5: sub-range differs when the first frame is degenerate | Fixed: `pose_frames_from` with warm-up from the start of the shot; the cache key holds the degenerate frames' `image_u`. The test covers only a clean sub-range, not a degenerate one | `review_m2_render_gates_…` (frame 28 alone is byte-identical to the full shot) |
| R1‑6: layer rule sanctions by entity; cache key lacks the rule | Fixed: matched per layer/region/surface via `order::matches`; `layerOrder` is in the cache key | `review_m2_layer_rule_only_sanctions_its_own_layers` |
| R1‑7, R2‑M3, R3‑C2: corrective window inconsistent; unapproved correctives applied | Fixed: selection uses `corrective_weight > 0`, the same rule as the deformer; export does not apply unapproved ones. **Partly rejected:** holding k = 1 beyond a1 holds the authored sample (bounded delta), not extrapolation; outside the sampled region, the drawing's `domain.poses` already gives NEED_DRAWING(pose). Effect-radius limiting is not done | `review_m2_plan_correctives_match_deformer_weight` |
| R1‑8: NaN counted as passing | Fixed: comparisons are `!(v <= tol)`; a non-finite sample gives BAD_VALUE (block) and is always the worst | `non_finite_samples_fail_and_are_worst` |
| R1‑9: render thread panic swallowed | Fixed: RENDER_FAILED (block, with frame). **No panic-injection test** | — |
| R1‑10, R3‑C6: FIFO hangs import; no size cap | Fixed: `is_file` check, byte cap before and during the read, per-drawing pixel budget | `review_m2_import_hardening` (mkfifo, SVG over 4 MiB) |
| R1‑11: `--out` deletes any directory | Fixed: deletes only an empty directory or one holding render.json render@1; reserved directories are refused | `review_m2_render_gates_…` |
| R1‑12: `request_id` collisions | Fixed: 8-hex hash suffix when an id is truncated or characters are replaced | `request_ids_never_collide_when_truncated_or_cleaned` |
| R1‑13: box at high camera off by 87 px | Fixed: box pitch domain [−15, 15] → NEED_DRAWING | `high_camera_writes_contract_tickets…` (7 tickets) |
| R1‑14: no hysteresis on thresholds | Fixed: finger front/behind hysteresis and bend-side margin. No dedicated flicker test | (existing tests still pass) |
| R1‑15, R2‑m2: export render skips RIGHTS_PURPOSE | Fixed: `check_report_for(CommercialFilm)` refuses before rendering | `review_m2_render_gates_…` |
| R2‑M1: render drops solve checks | Fixed: `record_solution` and `record_projection` added to the report | `review_m2_render_gates_…` (IK_REACH, FOOT_LOCK, PROJECTION not NOT_RUN) |
| R2‑M2: NEED_DRAWING masks FAILED | Fixed: FAILED takes precedence; `next` lists the other blockers | `t02_fixture_with_art_…` (status FAILED, `next` contains IMAGE_ANCHOR_ERROR) |
| R2‑M4: cross-region joins not checked | Fixed for static checks (BAD_REFERENCE). Measured on the final image, but the test art has no such joins, so there are no samples yet. JOINT_EXPOSURE across two drawings not done | `review_m2_static_faults_are_caught` |
| R2‑M5, R3‑M6: the "two cameras" are weak | Partly: `--variant q-camera` added. **The gate stays FAIL.** Both actors cannot be 3/4-front for one camera | `q_camera_gives_the_second_shot_a_different_view_direction` |
| R2‑M6: hair-over-hand does nothing in chibi | Fixed: a long hair lock on `hair.front` | `review_m2_hair_over_hand_fault_works_on_chibi_too` |
| R2‑M7: lower-bound metric reported as upper bound | Fixed: `sheet.inkDeficitPx25 = 0.5 − w25`. The README's "0.61 px" corrected to 0.361 px | (`assert_metrics_recorded`) |
| R2‑m3: H vs h confusion | Fixed in the README and in the test (uses the metric's own threshold) | `grip_corrective_moves_grip_landmark_and_is_caught` |
| R2‑m4: no upper bound on intentional gaps | Fixed: `ink.openGrowthW` and INK_OPEN_TOO_WIDE (review) | `declared_open_stroke_is_accepted_as_note` |
| R2‑m5: tolerances loosened silently | Fixed: STYLE_TOLERANCE_LOOSENED (review) | `review_m2_static_faults_are_caught` (gapW = 50) |
| R2‑m6: exposure cadence not done | Recorded as NOT_RUN in the gate table | — |
| R2‑m7, R3‑C8: pole flip reported only as missing art | Fixed: POSE_FLIP_SUSPECT note when the arm frame differs from the body frame by more than 90° | `pole_flip_and_back_camera_…` |
| R2‑m8: M2 report missing | Done: `M2-ket-qua.md`. 12-pose test sheet NOT_RUN | — |
| R2‑m9: flat-image hints are only heuristic | **Rejected for M2:** already labelled heuristic; image segmentation deferred to M3/M4 | — |
| R3‑M1: free stroke ends never checked | Fixed: OPEN_END_UNDECLARED (review) when ends touch (≤1w), or are ≤4w apart with tangent deviation ≤45° | `review_m2_static_faults_are_caught` (3 cases) |
| R3‑M3: drawing's own domain ignored | Fixed: filtered by the drawing's domain, with yaw reflected through the mirror pair | `review_m2_drawing_domain_…`, `mirror_yaw_reflects_through_the_view_pair` |
| R3‑M4: palm/fingers surface swap not caught | Fixed: GRIP_LAYER_MISMATCH (block, static) | `review_m2_static_faults_are_caught` |
| R3‑M5: self-declared approval passes export | Fixed: import forces draft and emits ART_APPROVAL_RESET | `review_m2_import_hardening` |
| R3‑C1: import review issues lost | Fixed: `importIssues` replayed under ART_OBJECTS | `review_m2_alpha_hole_survives_import` |
| R3‑C3: IDs and regions unconstrained | Fixed: BAD_ID; region must be in `visible` | `review_m2_import_hardening` |
| R3‑C4: `<?xml-stylesheet` accepted | Fixed | `svg_syntax_errors_carry_a_position` |
| R3‑C5: asset digest depends on folder name | Fixed: `source = "artset"` | `review_m2_import_hardening`, `asset_digest_is_index_digest` |
| R3‑C7: frame cache trusted without checks | Fixed: `digests.json` with SHA-256 of each file; `render-checks@2` in the key | `review_m2_render_gates_…` (corrupt one PNG → 1 frame re-rendered, output byte-identical) |
| R3‑C9: issue attributes | Fixed: mesh BAD_REFERENCE names the missing landmark; select issues carry `[take, shot, …]` plus the drawing. **Rejected** the claim that VIEW_DOMAIN_COVERAGE/LAYER_PLAN lack max/p95/worst: `regionSwitchesInWindow`, `needDrawingRegions` and `layersPerFrame` all have them (visible in any render JSON) | — |

## Public M2 API for M3/M4
- **`studio_hybrid::art::artset`**
  - `ArtSource::open`, `plan_import`, `apply_import`, `ImportPlan`, `safe_join`, `file_byte_cap`.
  - Constants: `ARTSET_MAX_BYTES`, `PNG_FILE_MAX_BYTES`, `DRAWING_MAX_PIXELS`, `REPLAYED_IMPORT_CODES`.
  - Import always forces approval to draft.
- **`art::select`**
  - Selection: `select_frame`, `select_frames`, `SelectOptions{purpose: RenderPurpose}`, `SelectionState`.
  - Types: `RegionChoice`, `NeedSample`, `NeedKind`, `ChoiceReason`.
  - Pose helpers: `joint_angles`, `bend_angles`, `bend_signs`, `grip_states`.
  - Constants: `BEND_SIGN_MIN_DEG`, `POSE_FLIP_YAW_DEG`, `FLICKER_WINDOW_FRAMES`.
- **`art::plan`:** `plan_view`, `plan_view_raw`, `plan_start_frame`, `ViewPlan::restricted`, `plan_checks`, `record_plan`.
- **`art::order`:** `order_frame`, `check_order`, `matches`, `LayerSlot`, `FingerRule`.
- **`art::request`:** `group_needs`, `build_requests`, `request_id` (collision-free), `yaw_band`.
- **`art::deform`**
  - `prepare`, `pose_drawing(…, prev, active: Option<&[String]>)`, `deform`, `corrective_weight`, `image_point`, `Affine2`.
  - `DeformedDrawing` now has `mesh_landmarks`.
- **`art::posed`:** `pose_frame`, `vector_checks`, `anchor_points`, `frame_landmarks`, `PosedFrame`.
- **`art::check`:** `RenderLedger` (non-finite → BAD_VALUE), `render_results`, `record_render`, `exempt`.
- **`art::ink`:** `measure_joins` (`JoinMeasure.rest_gap_w`), `deformed_tip`, `boil`, `BOIL_WINDOW`.
- **`art::svg` / `art::png`:** `parse_strokes`, `write_strokes`, `probe_png`, `decode_rgba8`, `encode_rgba8`.
- **`validate`:** `validate_bundle_for(…, purpose)`, `check_of`.
- **`store`:** `HybridStore::check_report_for`, `art_object_issues` (replays import issues).
- **`studio_renderer::hybrid_final`**
  - Posing: `prepare_art`, `pose_frames`, `pose_frames_from(lib, take, warmup, items, art)`.
  - Rendering: `render_many`, `render_frame`, `apply_events`, `PixelEvent`, `FrameImages`, `Legend`.
  - Contact sheets: `sheet`.
  - Constants: `FINAL_RENDER_VERSION = "hybrid-final@2"`, `PLACEHOLDER_ID`, `PLACEHOLDER_RGB`.
- **`studio_mcp::hybrid`**
  - CLI: `render` (statuses FAILED > NEED_DRAWING, `--out` guard, export rights gate, `digests.json` cache), `drawing_request`, `import_drawing`.
  - Fixture variants include `q-camera`.
  - `RENDER_CHECK_LOGIC = "render-checks@2"`; `RENDER_SCHEMA`.
- **New issue codes:** CORRECTIVE_NOT_APPROVED, POSE_FLIP_SUSPECT, GRIP_LAYER_MISMATCH, LANDMARK_SCALE, STYLE_TOLERANCE_LOOSENED, ART_APPROVAL_RESET, ART_FILE_TOO_LARGE, INK_OPEN_TOO_WIDE, RENDER_FAILED, plus OPEN_END_UNDECLARED. All are mapped in `check_of`.

## Not tested or not done
- RENDER_FAILED has no panic-injection test.
- Flicker around thresholds has no dedicated test.
- The sub-range fix is not tested on a degenerate frame.
- Cross-region joins have no samples, because the test art has none.
- Corrective effect radius is not limited.
- A T02 camera that genuinely uses side drawings has not been added.
- rustfmt and clippy were not run (not installed).
