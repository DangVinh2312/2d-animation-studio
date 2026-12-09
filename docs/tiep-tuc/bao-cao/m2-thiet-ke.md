# Thiết kế M2 — Tranh 2D đa góc và liền nét (E02, E06, E07)

Trạng thái: THIẾT KẾ (D0), chưa có dòng mã nào được viết. Mọi phép kiểm nêu ở đây là kế hoạch; khi
triển khai, phép nào chưa chạy phải ghi `NOT_RUN`. Tranh sinh bằng mã trong thiết kế này là
**"tranh thử do dự án sở hữu, chưa duyệt mỹ thuật"**; không bước nào được ghi là đã có họa sĩ hay người
xem duyệt.

## 0. Nguồn đã đọc (trích dòng)

| Nguồn | Dòng / mục | Dùng cho |
|---|---|---|
| `docs/lo-trinh-studio-hybrid-2d-3d.md` | 25–32 (kiến trúc), 52–58 (M2), 90–99 (chỉ tiêu) | phạm vi, ngưỡng, cổng |
| SPEC.md | 237 | cổ tay tính từ mốc lòng bàn tay (mốc `grip`) |
| SPEC.md | 300–318 | một vật nhiều điểm nắm; 311: "lòng tay phía sau, ngón phía trước"; 318: kiểm cả mặt nạ ảnh cuối |
| SPEC.md | 356–360, 369 | chiếu; góc nhìn theo hệ đầu/thân/tay; 358: vào nghiêng 60°, ra 50°; 360: vùng không có tranh; 369: cấm lật khi bất đối xứng |
| SPEC.md | 379–400 | nhập mẫu; 383 ảnh phẳng (gợi ý, bảng màu, vùng chưa thấy); 384 tranh nhiều lớp; 390–398 quy trình |
| SPEC.md | 408–424 | bộ tranh tối thiểu (414 tay: lòng/mu, lớp ngón trước; 415 hình bù khuỷu duỗi/vừa/sâu); 424 hai phong cách |
| SPEC.md | 436–452 | quy trình tay áo (438 tô liền vai→cổ tay; 440 hợp mặt nạ cùng bề mặt, giữ biên che tay gần; 442 C0/G1/bề rộng, góc nhọn; 444 nét trong là danh sách cho phép, cấm vòng quanh chốt; 446 màu/nét/mã/độ phủ, nền sáng/tối/ca rô, alpha nhân trước); 450 gập sâu đổi cấu trúc → hình gập sâu |
| SPEC.md | 460–481 | 462 LBS `v' = Σ wᵢ Bᵢ Rᵢ⁻¹ v`; 464 kiểm diện tích có dấu, thu ngắn theo góc nhìn; 468–473 ARAP (nhánh sau); 477–479 hình bù theo góc, ngoài vùng mẫu trả NEED_DRAWING, mốc tiếp xúc sau biến dạng phải trùng đích chiếu |
| SPEC.md | 489–497 | 491–493 thứ tự "nằm trước" theo khoảng và vùng, độ sâu 3D chỉ gợi ý, không đổi qua lại khi gần đồng phẳng; 497 chống rung theo ID, độ dài cung, hệ cục bộ |
| SPEC.md | 501–508 | lộ vùng mới → yêu cầu hình; phiếu vẽ có tọa độ rõ |
| SPEC.md | 589 | tác vụ trả `NEED_DRAWING`/`INFEASIBLE`/`REVIEW` |
| SPEC.md | 698–713 | hợp đồng chất lượng: 704 nắm trên hình cuối ≤ max(1 px, 0,003h); 706 liền nét 0,5w/15°/25%; 707 lộ khớp, vòng kín, lỗ alpha; 708 nhấp nháy 0,5w; 713 ngoại lệ có lý do/người duyệt/vùng |
| SPEC.md | 723–724 | T02 (lật pole, lỗ alpha, viền vòng, tóc đè nhầm tay), T03 |
| SPEC.md | 746, 785, 795, 839, 890, 909–914 | PNG alpha + SVG tập con; thứ tự xử lý; hiệu năng 2 s ở 540p < 5 s; buổi 2 tay áo; tuần 4–5; E02/E06/E07 |
| contracts | `drawing-request`, `asset`, `style`, `character` (.schema.json) | hình dạng phiếu yêu cầu tranh (`span` khung, `anchors/layers/acceptance` ≥ 1), quyền 5 mục đích |
| playbooks | 01-ingest, 02-style, 08-ink | quyền theo từng mục đích, bản nháp tới khi duyệt; đường hở, chính sách lật; vá nối, phiếu khi lộ vùng mới |
| Mã hiện có | `model/{drawing,view,asset,character,common,manifest,shot,patch,prop}.rs`, `library.rs`, `store.rs`, `validate.rs` (1518–1603, 1964–2303, 2800–3080), `issue.rs`, `projection/mod.rs` (`ShotFrame`, `ActorView.views`, `BoneScreen`), `solve` (API), `contract.rs` (738–774), `studio-renderer/src/{hybrid,canvas,pen,ink}.rs`, `studio-mcp/src/hybrid.rs` | API tái dùng |

## 1. Điểm xuất phát và ràng buộc

Đã có và được tái dùng nguyên trạng:

- `model::Drawing` (lớp, nét, mốc, mặt nạ, `DeformMesh`, `DrawingDomain{yawDeg,pitchDeg,poses}`, `DrawingCorrective`, `CheckException`), `ViewSpec` + `model::view::{view_angles_toward, select_view, yaw_in_domain}` (đã có hysteresis theo `hysteresisDeg`), `Asset/Rights/RightPurpose`, `Style/InkTolerances` (mặc định 0,5w / 15° / 25% / 0,5w), `LayerOrderRule`, `ExposureRule::held_frame`, `Prop.fingerZones` (lớp ngón trước vật theo socket), `DrawingRequest` + `DrawingRequestContract`.
- `projection::project_frame/project_shots` → `ShotFrame`: mỗi khớp có `at.px/depth` và `BoneScreen{axesPx, pxPerM, segmentAngleDeg, segmentForeshortening}`; `ActorView.views` có `(space, yawDeg, pitchDeg)` cho Body/Head/ArmLeft/ArmRight (khi rig khai báo `viewFrames`); `LimbView.flexDeg`; `ContactView.{sourceAt, goalAt}`; `PropView.{transform, center, corners, sockets}`; `landmark_tolerance_px(h) = max(1, 0,003h)`.
- `solve::{Metric, CheckResult, SolutionChecks}` (max/p95/khung tệ nhất), `ValidationReport::{set, record_as, mark_deferred, summary}`.
- `HybridStore::{put_object, get_object, pin, save_manifest, check}`; `write_atomic`; CLI `studio-mcp hybrid` với `ensure_work_path`, `segment`, `Outcome/Failure`, mã thoát 0/1/2.
- Renderer v5 (`ink.rs`, `pen.rs`, `draw.rs`) gắn chặt với `studio_core::actions::Joints` nên KHÔNG tái dùng trực tiếp; chỉ dùng `canvas::Pb` (dựng path) và tiny-skia. Không sửa tệp v5 nào ngoài một dòng `pub mod hybrid_art;` trong `studio-renderer/src/lib.rs`.

Ràng buộc chung cho cả M2: tất định (không `HashMap` trong đầu ra, sắp mọi danh sách, PNG mã hóa với mức nén cố định), thông báo tiếng Việt có dấu, định danh tiếng Anh, mọi trường mới `#[serde(default, skip_serializing_if = …)]` để **digest của tài liệu cũ không đổi**, `deny_unknown_fields` giữ nguyên (macro `model!`), test tạo thư mục tạm theo `<pid>-<tên>`.

## 2. Kiến trúc tổng

### 2.1 Chuỗi khung hình (bổ sung vào chuỗi của lộ trình, dòng 31)

```
take (đã giải, cache solve) ──► project_shots ──► ShotFrame[] (mọi khung của shot, từ khung đầu shot)
        │                                              │
        │                     E06 art::select::select_shot (trạng thái trễ, reset ở cú cắt)
        │                                              ▼
        │                                   FrameChoice[] + NeedSample[] ──► art::request ──► phiếu
        │                                              │
        │                     E07 art::deform (vector: khung xương 2D, LBS, hình bù, nét)
        │                                              ▼
        │                     art::order (thứ tự lớp: luật shot, vùng ngón, độ sâu có vùng chết)
        │                                              ▼
        │                     studio_renderer::hybrid_art (raster: warp lưới, nét, ID, độ sâu)
        │                                              ▼
        └──────────────► kiểm vector (art::ink, deform) + kiểm điểm ảnh (hybrid_art::pixcheck)
                                                       ▼
                                   report.set(...) thay NOT_RUN; outputs dưới cache/hybrid/render
```

Phần vector (chọn tranh, biến dạng, kiểm nét) luôn chạy lại vì rẻ; phần raster có cache theo khung.

### 2.2 Chia tệp theo crate

**`crates/studio-hybrid`** (logic thuần, không tiny-skia; thêm phụ thuộc `png = "0.18.1"` — đã có sẵn trong `Cargo.lock` qua tiny-skia/image, không tải mới):

| Tệp | Nội dung |
|---|---|
| `src/model/drawing.rs` | mở rộng `Drawing`, `Stroke`, `DrawingLayer`, `PoseDomain`, `DrawingDomain`; kiểu mới `DrawingFrame`, `StrokeJoin`, `StrokeEnd`, `EndKind`, `JoinKind`, `GripCondition`, `CorrectiveOf`, `ReplaceReason` |
| `src/model/asset.rs` | `Asset.rightsHolder`, `Asset.license`; `Style.inkColor`, `Style.innerAllowed` |
| `src/model/art.rs` (mới) | `ArtSetManifest`, `ArtSetAsset`, `ArtSetDrawing`, `ArtSetLayer`, `ArtSetMesh`, `ArtSetFlat`, `ArtSetIndex`, `Provenance`, `DrawingDraft`, `PaletteEntry`, `LandmarkGuess`, `DraftStatus` |
| `src/model/manifest.rs` | `HybridManifest.drafts: Vec<Pin>` |
| `src/model/patch.rs` | `DrawingRequest.frames`, `DrawingRequest.evidence` |
| `src/library.rs` | `Bundle.drafts: Vec<DrawingDraft>`; `Library::drawings_of(owner)`, `regions_of(owner)` |
| `src/art/mod.rs` (mới) | hằng số, re-export |
| `src/art/svg.rs` | bộ đọc/ghi SVG tập con |
| `src/art/png.rs` | dò/giải mã PNG RGBA8, lỗ alpha, bbox, bảng màu |
| `src/art/artset.rs` | đọc bộ tranh trên đĩa, an toàn đường dẫn, lập kế hoạch nhập, áp vào kho |
| `src/art/draft.rs` | ảnh phẳng → `DrawingDraft` |
| `src/art/mesh.rs` | lưới tự động, trọng số theo chuỗi khung, gắn nét/mốc vào tam giác nghỉ (`MeshBinding`) |
| `src/art/affine.rs` | `Affine2`, ánh xạ khung xương 2D, Umeyama 2D |
| `src/art/deform.rs` | `pose_drawing`, `deform`, hình bù, kiểm lật/gập/giãn |
| `src/art/select.rs` | E06: chọn góc và tranh theo miền góc + điều kiện tư thế, trễ, lật, quyền |
| `src/art/order.rs` | thứ tự lớp: luật shot, vùng ngón (lòng sau / ngón trước), độ sâu có vùng chết |
| `src/art/ink.rs` | kiểm nét vector: mối nối, gãy, khớp lộ, vòng, rung |
| `src/art/request.rs` | gom `NeedSample` → `DrawingRequest` |
| `src/art/check.rs` | tên phép kiểm, ngưỡng, gom issue theo dải khung, `record_art` |
| `src/art/tests.rs` | test đơn vị dùng `ShotFrame` tổng hợp |
| `src/projection/mod.rs` | thêm `prop_view_angles(frame, prop_view, prop_doc)` và `px_per_m_at(camera, depth)` (cộng thêm, không đổi hàm cũ) |
| `src/fixture/art.rs` (mới) | bộ sinh **vector** tranh thử tất định cho hai tỷ lệ/hai phong cách + biến thể lỗi |
| `src/fixture/scenes.rs` | `t02_elbow`, `t02_with`, `ElbowOptions`, `ElbowScene`; `HandoffOptions.three_quarter` |
| `src/contract.rs` | `DrawingRequestContract::from_request` |
| `src/issue.rs`, `src/validate.rs`, `src/bindings.rs`, `src/store.rs` | mã mới, phép kiểm mới, `validate_drawing` mở rộng, `ART_OBJECTS` trong `HybridStore::check` |
| `tests/art_import.rs`, `tests/art_select.rs` | test tích hợp |

**`crates/studio-renderer`** (điểm ảnh; thêm `png = "0.18.1"` trực tiếp để ghi Gray8/Gray16):

| Tệp | Nội dung |
|---|---|
| `src/hybrid_art/mod.rs` | `ART_RENDER_VERSION`, `RenderOptions`, `RenderContext`, `render_frame`, `render_frames` |
| `src/hybrid_art/raster.rs` | warp tam giác (quy tắc trên-trái, lấy mẫu song tuyến tính premultiplied) |
| `src/hybrid_art/stroke.rs` | đường bao nét bề rộng thay đổi → `tiny_skia::Path` |
| `src/hybrid_art/compose.rs` | ghép lớp theo thứ tự, hợp bề mặt, bộ đệm ID/độ sâu/phủ theo diễn viên |
| `src/hybrid_art/pixcheck.rs` | lỗ alpha, viền sáng, xung đột lớp–độ sâu, ngón/lòng–vật |
| `src/hybrid_art/sheet.rs` | contact sheet nền sáng/tối, 25% trên ca rô |
| `src/hybrid_art/encode.rs` | PNG RGBA/Gray8/Gray16/ID tất định |
| `src/hybrid_art/testart.rs` | raster hóa tranh thử từ `fixture::art`, ghi bộ tranh ra đĩa |
| `src/hybrid_art/tests.rs` | test raster |

**`crates/studio-mcp`**:

| Tệp | Nội dung |
|---|---|
| `src/hybrid.rs` | thêm 3 lệnh vào `OPERATIONS`, `help`, `parse_args`, `dispatch`; `fixture` thêm `t02`, `--with-art`, biến thể; `validate --purpose`; các hàm nội bộ (`load`, `find_take`, `pick_scene`, `select_frames`, `solve_frames`, `ensure_work_path`, `segment`, `shown`, `write_json`, `report_json`, `metrics_json`, `static_report`, `exit_of`) đổi thành `pub(crate)` |
| `src/hybrid_art.rs` (mới) | `import_drawing`, `render`, `drawing_request`; kiểu yêu cầu |
| `tests/hybrid_art_cli.rs` | test đầu-cuối trong tiến trình (`hybrid::run`) |
| `tests/hybrid_render_perf.rs` | đo hiệu năng, `#[ignore]` |

### 2.3 Quy ước 2D chung (ghi vào doc của `art/mod.rs`)

- Canvas tranh: pixel liên tục, gốc trên-trái, Y xuống (như `Drawing`). Ảnh đầu ra: như `projection`.
- Quay `J(u) = (−u_y, u_x)` (90° theo chiều kim đồng hồ trên màn hình Y-xuống). Pháp tuyến của một khung là `n = J(u)` cả trên canvas lẫn màn hình, nên không lật hướng trừ khi lật gương có chủ đích (`m = −1`).
- `h` = `ActorView.height_px`; `H` = `Character.height`; `w` = bề rộng nét cục bộ ở độ phân giải xuất (pixel).
- Độ sâu = `−z` camera (mét), xuất ra PNG Gray16 theo milimét.
- Đạo cụ: góc nhìn của `ViewSpace::Prop` tính trong hệ đạo cụ đã xoay sao cho +Y trùng `Prop.front` chiếu lên XY (quy ước mới, trước đây chưa có góc nhìn cho đạo cụ nên không ảnh hưởng dữ liệu cũ).

## 3. Thay đổi model (tương thích ngược)

Mọi trường mới đều có `#[serde(default, skip_serializing_if = "…")]` và `#[ts(optional)]` → JSON cũ đọc được, JSON chuẩn của tài liệu cũ **không đổi byte**, digest không đổi. Test bắt buộc: `new_optional_fields_keep_old_digests` (đọc JSON mẫu cũ của `Drawing`, `Style`, `Asset`, `HybridManifest`, `DrawingRequest`, ghi lại, so byte và digest).

### 3.1 `model/drawing.rs`

```rust
model!(pub struct DrawingLayer {
    // … giữ nguyên id, surface, kind, order, parent, pixels
    /// Độ lệch độ sâu khi xếp lớp (mét, dương = xa máy hơn). Chỉ để xếp lớp; phép kiểm lớp–độ
    /// sâu dùng độ sâu hình học KHÔNG cộng độ lệch này.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub depth_bias_m: Option<f64>,
});

model!(pub struct Stroke {
    // … giữ nguyên
    /// Nhóm nét trong (`fold`, `cuff`, `face`…). Nét `inner` chỉ được vẽ khi `class` nằm trong
    /// `Style.innerAllowed`.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub class: Option<String>,
});

model!(pub struct PoseDomain {
    pub joint: String,
    pub angle_deg: [f64; 2],
    /// Chiều gập trên canvas của khớp: +1 nếu `cross(đoạn trên, đoạn dưới) > 0` (Y-xuống), −1 nếu
    /// ngược lại. Bỏ trống: suy từ mốc canvas khi |sin| ≥ sin 10°, nếu không thì không ràng buộc.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub bend_sign: Option<i8>,
});

model!(/// Điều kiện tay: socket (của chính chủ tranh) đang/không là nguồn của tiếp xúc khóa.
    pub struct GripCondition { pub socket: String, pub gripping: bool });

model!(pub struct DrawingDomain {
    pub yaw_deg: [f64; 2], pub pitch_deg: [f64; 2],
    #[serde(default)] pub poses: Vec<PoseDomain>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub grips: Vec<GripCondition>,
});

model!(/// Khung xương 2D: ánh xạ mốc `origin` → mốc `axis` của canvas sang ảnh chiếu của chúng.
    /// `bone` là khóa trọng số của lưới (`BoneWeight.bone`).
    pub struct DrawingFrame { pub bone: String, pub origin: String, pub axis: String });

choice!("snake_case" pub enum EndKind { Start, End });
choice!("snake_case" pub enum JoinKind {
    /// Liền C0 + G1 + bề rộng (0,5w / 15° / 25%).
    Smooth,
    /// Góc nhọn đã đánh dấu: chỉ C0 + bề rộng.
    Corner });

model!(pub struct StrokeEnd {
    /// Vùng của tranh chứa nét; bỏ trống là chính tranh khai báo mối nối.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub region: Option<String>,
    pub stroke: String,
    pub end: EndKind,
});

model!(/// Mối phải liền giữa hai đầu nét (ID nét ổn định qua góc và hình bù).
    pub struct StrokeJoin {
        pub id: String, pub a: StrokeEnd, pub b: StrokeEnd, pub kind: JoinKind,
        /// Tên đầu hở có chủ đích (phải có trong `Stroke.openEnds` của nét `a` và
        /// `Style.openAllowed`): hở được chấp nhận, ghi chú `INK_OPEN_ALLOWED`.
        #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
        pub open: Option<String>,
    });

choice!("snake_case" pub enum ReplaceReason { DeepFlex, Topology, Occlusion });
model!(pub struct CorrectiveOf { pub base: DocRef, pub reason: ReplaceReason });

model!(pub struct Drawing {
    // … giữ nguyên mọi trường hiện có
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub frames: Vec<DrawingFrame>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub joins: Vec<StrokeJoin>,
    /// Tranh này là hình bù có phiên bản (thay tranh `base` trong miền tư thế của nó).
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub corrective_of: Option<CorrectiveOf>,
});
```

Ngữ nghĩa bổ sung (ghi vào doc):

- `Landmark.socket` của tranh đạo cụ nhận thêm hai mốc giả `@center` và `@corner<i>` (i = 0..7, cùng quy ước bit của `PropView.corners`).
- `DrawingCorrective.angleDeg = [a0, a1]`: trọng số `k(θ) = clamp((θ − a0)/(a1 − a0), 0, 1)` (dốc tuyến tính, đầy ở `a1`, giữ 1 tới hết miền tư thế của tranh). `offsets` cộng vào tọa độ nghỉ TRƯỚC LBS (hệ của vùng, SPEC 477). `widthScale` nội suy `1 + k(θ)(widthScale − 1)`. Nếu `replacement` có mặt: trong `[a0, a1]` tranh thay (phải có `correctiveOf.base` = tranh này) là ứng viên ưu tiên (mục 6.3).
- `LayerKind::Mask`: lớp mặt nạ PNG nhân alpha mọi lớp `fill` cùng `surface` trong cùng tranh. `LayerKind::Line`: nét raster, được warp như lớp tô; phép kiểm nét vector bỏ qua và ghi lý do.

### 3.2 `model/asset.rs`

```rust
model!(pub struct Asset { /* … */
    /// Chủ sở hữu quyền (người/tổ chức).
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub rights_holder: Option<String>,
    /// Mã/tên giấy phép (ví dụ `project-owned`, `CC0-1.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub license: Option<String>,
});
model!(pub struct Style { /* … */
    /// Màu nét `#rrggbb`; bỏ trống là `#1c1c1c`.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub ink_color: Option<String>,
    /// Nhóm nét trong được phép vẽ (`Stroke.class`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub inner_allowed: Vec<String>,
});
```

Từ vựng quyền theo nhiệm vụ ↔ model (giữ một bộ tên, khớp hợp đồng ZIP):

| Nhiệm vụ | `Rights` | `RightPurpose` |
|---|---|---|
| transform | `adapt` | `Adapt` |
| publish | `commercialFilm` | `CommercialFilm` |
| shareSource | `redistributeSource` | `RedistributeSource` |
| externalService | `externalInference` | `ExternalInference` |
| train | `train` | `Train` |

### 3.3 `model/art.rs` (mới)

```rust
pub const ARTSET_SCHEMA: &str = "studio-hybrid/artset@1";
pub const ARTSET_INDEX_SCHEMA: &str = "studio-hybrid/artset-index@1";

choice!("snake_case" pub enum Provenance { ProjectGenerated, ProjectDrawn, Commissioned, ThirdParty });

model!(pub struct ArtSetAsset {
    pub id: String, pub version: u32, pub author: String,
    pub rights_holder: String, pub license: String, pub license_evidence: String,
    pub attribution: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub acquired: Option<String>,
    pub provenance: Provenance, pub rights: Rights, pub approval: Approval,
    #[serde(default)] pub tags: Vec<String>,
    /// Tệp gốc tùy chọn (.kra/.svg…) chỉ để băm vào chỉ mục; không đọc nội dung.
    #[serde(default)] pub sources: Vec<String>,
});

model!(pub struct ArtSetLayer {
    pub id: String, pub surface: String, pub kind: LayerKind, pub order: i32,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub depth_bias_m: Option<f64>,
});

tagged!(pub enum ArtSetMesh {
    /// Lưới lưới-ô tự sinh, cạnh ô `cellPx` (canvas), trọng số theo chuỗi `frames`.
    Auto { cell_px: f64 },
    Explicit { mesh: DeformMesh },
});

model!(pub struct ArtSetDrawing {
    pub id: String, pub version: u32, pub owner: DocRef, pub view: String,
    /// Hệ của miền góc, phải trùng `ViewSpec.space` của `view` (`VIEW_SPACE_MISMATCH`).
    pub space: ViewSpace,
    pub region: String, pub canvas: ImageSize, pub reference_height_px: f64,
    pub layers: Vec<ArtSetLayer>,
    /// SVG nét đã chuẩn hóa (tập con, mục 5.3); bỏ trống khi tranh chỉ có nét raster.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub strokes: Option<String>,
    pub landmarks: Vec<Landmark>, pub frames: Vec<DrawingFrame>,
    #[serde(default)] pub masks: Vec<Mask>,
    pub mesh: ArtSetMesh, pub domain: DrawingDomain, pub mirror_policy: MirrorPolicy,
    #[serde(default)] pub correctives: Vec<DrawingCorrective>,
    #[serde(default)] pub joins: Vec<StrokeJoin>,
    #[serde(default)] pub exceptions: Vec<CheckException>,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub corrective_of: Option<CorrectiveOf>,
    pub approval: Approval,
});

model!(pub struct ArtSetFlat { pub id: String, pub owner: DocRef, pub file: String, #[serde(default)] pub note: String });

model!(pub struct ArtSetManifest {
    pub schema: String, pub asset: ArtSetAsset,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub style: Option<Style>,
    #[serde(default)] pub drawings: Vec<ArtSetDrawing>,
    #[serde(default)] pub flat: Vec<ArtSetFlat>,
});

model!(pub struct ArtSetFile { pub path: String, pub sha256: Digest, pub bytes: u64 });
model!(/// Chỉ mục bất biến của bộ tranh; digest JSON chuẩn của nó là `Asset.sha256`.
    pub struct ArtSetIndex { pub schema: String, pub manifest: Digest, pub files: Vec<ArtSetFile> });

choice!("snake_case" pub enum DraftStatus { AwaitingArtist, Confirmed, Rejected });
choice!("snake_case" pub enum GuessConfidence { Heuristic });
model!(pub struct PaletteEntry { pub color: String, pub share: f64 });
model!(pub struct LandmarkGuess {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub bone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub socket: Option<String>,
    pub position: [f64; 2], pub confidence: GuessConfidence });
model!(/// Bản nháp từ ảnh phẳng: KHÔNG phải `Drawing`, không bao giờ được chọn để dựng/xuất.
    pub struct DrawingDraft {
        pub id: String, pub version: u32, pub owner: DocRef, pub asset: DocRef,
        pub source: Digest, pub canvas: ImageSize,
        #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub alpha_bbox: Option<[u32; 4]>,
        pub palette: Vec<PaletteEntry>, pub landmarks: Vec<LandmarkGuess>,
        pub unknown_regions: Vec<String>, #[serde(default)] pub notes: Vec<String>,
        pub status: DraftStatus });
```

`Versioned` thêm `DrawingDraft`. `HybridManifest.drafts: Vec<Pin>` (`skip_serializing_if = "Vec::is_empty"`), `LibraryPins` KHÔNG đổi (giữ `groups()` 5 nhóm). `Bundle.drafts` (`skip` khi rỗng) được `load_bundle` nạp.

### 3.4 `model/patch.rs`

`DrawingRequest` thêm `frames: Vec<i64>` (khung đại diện: đầu, giữa, tệ nhất, cuối) và `evidence: Vec<String>`, cả hai `skip_serializing_if = "Vec::is_empty"`. `contract.rs` thêm:

```rust
impl DrawingRequestContract {
    /// Runtime → hợp đồng ZIP (`span` theo khung, `character` dạng `id@v`). `BAD_RANGE` nếu
    /// khoảng không rơi đúng lưới khung; `BAD_VALUE` nếu `anchors/layers/acceptance` rỗng.
    pub fn from_request(r: &DrawingRequest, fps: Fps) -> Result<DrawingRequestContract, Issue>;
}
```

## 4. Mã lỗi và phép kiểm mới

### 4.1 Tên phép kiểm (`validate::checks`)

| Tên | Loại | Ghi bởi |
|---|---|---|
| `ART_IMPORT` | thêm vào `EXTRA_CHECKS` | lệnh `import-drawing` |
| `ART_OBJECTS` | thêm vào `EXTRA_CHECKS` | `HybridStore::check` (đối tượng PNG/SVG/chỉ mục của tranh, bản nháp) |
| `DEFORMATION` | `DEFERRED` ("Chưa chạy hybrid render: lật/gập lưới, giãn, chiều gập chưa được đo") | `render` |
| `JOINT_EXPOSURE` | `DEFERRED` | `render` |
| `INK_STABILITY` | `DEFERRED` | `render` |
| `LAYER_ORDER` | `DEFERRED` | `render` |
| `PRESENTATION` | `DEFERRED` | `render` |
| `VIEW_DOMAIN_COVERAGE`, `INK_CONTINUITY`, `IMAGE_ANCHOR`, `EXPOSURE_ANCHOR` | đã có trong `DEFERRED` | `render`, `drawing-request` (chỉ `VIEW_DOMAIN_COVERAGE`) |

Phép kiểm không có đối tượng (T02 không có tiếp xúc → `IMAGE_ANCHOR`; không có `ExposureRule` lệch nhịp → `EXPOSURE_ANCHOR`; không có nét vector → `INK_CONTINUITY`) ghi `NOT_RUN` kèm lý do, KHÔNG ghi `VALIDATED`.

### 4.2 Mã mới (`issue::codes`, thêm vào `ALL`, `check_of`, `constants.ts`)

| Mã | Mức | Phép kiểm | Khi nào | `ids` (sau `ids[0]`) / bằng chứng |
|---|---|---|---|---|
| `ART_FILE_MISSING` | block | ART_IMPORT | tệp lớp/SVG/ảnh phẳng khai báo không có | `[drawing, layer]`, `path=` |
| `ART_PATH_UNSAFE` | block | ART_IMPORT | đường dẫn tuyệt đối, có `..`, `\`, ký tự điều khiển, hoặc symlink ra ngoài thư mục bộ tranh | `path=` |
| `PNG_DECODE` | block | ART_IMPORT | PNG hỏng/cụt | `path=`, lỗi giải mã |
| `PNG_NO_ALPHA` | block | ART_IMPORT | không phải RGBA 8-bit (RGB, palette, gray không alpha, 16-bit) | `colorType=`, `bitDepth=` |
| `PNG_SIZE_MISMATCH` | block | ART_IMPORT | kích thước ≠ `canvas` | `png=WxH canvas=WxH` |
| `PNG_TOO_LARGE` | block | ART_IMPORT | cạnh > 8192 hoặc > 33 554 432 điểm ảnh | |
| `PNG_COLOR_IGNORED` | note | ART_IMPORT | có `iCCP/gAMA/cHRM/sRGB`; coi là sRGB | chunk |
| `SVG_SYNTAX` | block | ART_IMPORT | XML hỏng, thẻ không đóng, tệp > 4 MiB | dòng:cột |
| `SVG_UNSUPPORTED` | block | ART_IMPORT | phần tử/thuộc tính/lệnh path ngoài tập con | `element=`/`attr=`/`command=`, dòng |
| `SVG_WIDTHS_MISMATCH` | block | ART_IMPORT | `data-widths` khác số điểm trên đường | `points= widths=` |
| `SVG_STROKE_UNBOUND` | block | ART_IMPORT | `path` thiếu `id` hoặc `data-layer` không có trong tranh | |
| `STROKE_OUTSIDE_MESH` | block | DRAWING_DATA | mẫu nét/mốc nằm ngoài mọi tam giác nghỉ | `[drawing, stroke]`, điểm |
| `VIEW_SPACE_MISMATCH` | block | ART_IMPORT | `ArtSetDrawing.space` ≠ `ViewSpec.space` | |
| `ART_ALPHA_HOLE` | review | ART_IMPORT | lỗ trong suốt kín trong lớp tô (ảnh nguồn) | bbox, diện tích px |
| `DRAWING_DRAFT` | note | ART_IMPORT | ảnh phẳng được lưu thành bản nháp chờ họa sĩ | `[draft]` |
| `OPEN_END_UNDECLARED` | review | DRAWING_DATA | `StrokeJoin.open` không có trong `Stroke.openEnds` hoặc `Style.openAllowed` | |
| `POSE_BAND_NARROW` | review | DRAWING_DATA | hai tranh cùng vùng/góc có dải chồng miền tư thế < 2·`POSE_HYSTERESIS_DEG` | `[a, b]`, `overlap=` |
| `POSE_GAP` | note | DRAWING_DATA | miền tư thế các tranh của một góc không phủ `Limb.flexDeg` | khoảng hở |
| `POSE_JOINT_UNSUPPORTED` | review | DRAWING_DATA | `PoseDomain.joint` không phải khớp giữa của chi (v1 chỉ đo được góc gập) | |
| `RIGHTS_EXCLUDED` | block | RIGHTS_PURPOSE | tranh bị loại khỏi lần dựng vì quyền `no`/`unknown` (xuất) hoặc `adapt = no` (xem trước), hoặc tài sản chưa duyệt khi xuất | `[take, scene, entity, region, drawing, asset]`, `purpose=` |
| `NEED_DRAWING` | block | VIEW_DOMAIN_COVERAGE | không có tranh hợp lệ; `kind=view|pose|grip|mirror|foreshorten|layers|rejected` | `[take, scene, shot, entity, region]`, `yaw= pitch= angles= request=` |
| `MIRROR_USED` | note (allow) / review (review) | VIEW_DOMAIN_COVERAGE | tranh được lật gương | |
| `SELECTION_FLICKER` | review | VIEW_DOMAIN_COVERAGE | một vùng đổi tranh ≥ 2 lần trong 6 khung liền (không qua cú cắt) | khung đổi |
| `VIEW_SWITCH_IN_SHOT` | review (body/head) / note (tay) | VIEW_DOMAIN_COVERAGE | đổi góc tranh giữa shot | góc cũ → mới |
| `MESH_FLIP` | review | DEFORMATION | tam giác thấy được đảo dấu diện tích | `[…, drawing, triangle]`, `ratio=` |
| `MESH_COLLAPSE` | review | DEFORMATION | tỷ lệ diện tích ∈ [0, 0,1) | |
| `DEFORM_STRETCH` | review | DEFORMATION | độ giãn khung `ρ ∉ [0,6; 1,4]` | `frame=`, `ρ=` |
| `BEND_SIDE_MISMATCH` | block | DEFORMATION | chiều gập trên ảnh ngược chiều gập của tranh khi gập ≥ 20° (pole lật hoặc thiếu tranh chiều này) | `screenSign= drawingSign= flex=` |
| `JOINT_SEAM` | review | JOINT_EXPOSURE | nét ngoài/che (hoặc nét trong không được phép) cắt trục chi trong dải khớp | `[…, stroke, joint]`, ảnh cắt |
| `JOINT_RING` | review | JOINT_EXPOSURE | nét kín bao quanh khớp, phong cách cấm `joint_ring` | |
| `ALPHA_HOLE` | review | JOINT_EXPOSURE | lỗ alpha kín trong dải khớp của hình cuối | diện tích, tâm, ảnh cắt |
| `INK_GAP` | review | INK_CONTINUITY | hở > `gapW·w` tại mối phải liền | `gap= w= ratio=` |
| `INK_TANGENT` | review | INK_CONTINUITY | lệch tiếp tuyến > `tangentDeg` (mối `smooth`) | |
| `INK_WIDTH_JUMP` | review | INK_CONTINUITY | nhảy bề rộng > `widthJump` | |
| `INK_KINK` | review | INK_CONTINUITY | gãy trong thân nét > `tangentDeg` so với hình nghỉ, ngoài góc nhọn | |
| `INK_OPEN_ALLOWED` | note | INK_CONTINUITY | hở có chủ đích theo phong cách | tên đầu hở, phong cách |
| `JOIN_MISSING` | review | INK_CONTINUITY | mối nối trỏ nét không có trong tranh đang dùng | |
| `INNER_STROKE_SKIPPED` | note | INK_CONTINUITY | nét trong không thuộc `innerAllowed` nên không vẽ | |
| `INK_BOIL` | review | INK_STABILITY | dịch pháp tuyến > `boilW·w` sau bù chuyển động ở phần cứng | |
| `LAYER_ORDER_DEPTH_CONFLICT` | review | LAYER_ORDER | bề mặt xa hơn > δ được vẽ đè bề mặt gần hơn mà không có luật cho phép | `[…, front, behind]`, số px |
| `LAYER_ORDER_FLICKER` | review | LAYER_ORDER | thứ tự một cặp đổi ≥ 2 lần trong 6 khung | |
| `LAYER_RULE_OVERRIDES_DEPTH` | note | LAYER_ORDER | luật shot chủ ý trái độ sâu (để người duyệt biết) | luật |
| `FINGER_ORDER` | review | LAYER_ORDER | khi nắm: lòng tay đè vật hoặc vật đè ngón | số px |
| `IMAGE_ANCHOR_ERROR` | block | IMAGE_ANCHOR | mốc nắm sau biến dạng lệch đích chiếu > max(1 px, 0,003h) | `px= tol=` |
| `EXPOSURE_ANCHOR_ERROR` | block | EXPOSURE_ANCHOR | lớp tay và vật giữ hình khác nhịp làm điểm nắm trên hình lệch > ngưỡng | `handFrame= propFrame=` |
| `ALPHA_FRINGE` | review | PRESENTATION | viền sáng ở mép alpha trên nền tối | tỷ lệ |
| `INK_TOO_THIN` | note | PRESENTATION | nét < 0,5 px ở kích thước 25% | |

Mã cũ dùng lại: `LAYER_ORDER_CYCLE` (block; khi dựng thì ghi dưới `LAYER_ORDER`), `MIRROR_FORBIDDEN`, `PIN_CONFLICT`, `BAD_REFERENCE`, `SCHEMA_MISMATCH`, `JSON_SYNTAX`, `RIGHTS_UNKNOWN`, `NOT_APPROVED`, `OBJECT_MISSING/CORRUPT`, `VIEW_INCOMPLETE`.

Quy ước `Issue` của phép kiểm dựng: `ids = [take@v, sceneId, shotId, entity, region, drawing@v, chi tiết…]`; các khung liền nhau cùng `(code, ids)` gộp thành MỘT issue có `range` (tick nửa mở), `worstFrame` (khung đầu tiên đạt max), bằng chứng `max=… p95=… threshold=… unit=…` và đường dẫn ảnh cắt nếu có. Issue nhập: `ids[0] = "artset:<asset id@v>"`, tiếp theo là đường dẫn tương đối trong bộ tranh.

## 5. Bước I — E02 nhập

### 5.1 Định dạng bộ tranh trên đĩa

```
<bộ-tranh>/
  artset.json                     ArtSetManifest (schema "studio-hybrid/artset@1"), JSON nghiêm
  <drawing-id>/<layer-id>.png     PNG RGBA 8-bit, alpha thẳng, đúng kích thước canvas
  <drawing-id>/strokes.svg        SVG tập con (5.3)
  flat/<tên>.png                  ảnh phẳng (tùy chọn) → bản nháp
  source/…                        tệp gốc tùy chọn (.kra, .svg Inkscape) — chỉ băm
```

Ví dụ rút gọn:

```json
{
  "schema": "studio-hybrid/artset@1",
  "asset": {
    "id": "tranh-thu.ink_tall", "version": 1,
    "author": "fixture::art (sinh bằng mã trong repo)",
    "rightsHolder": "Dự án 2D Animation Studio", "license": "project-owned",
    "licenseEvidence": "Sinh tất định bằng mã trong repo; không dùng nguồn ngoài",
    "attribution": "Tranh thử do dự án sở hữu, chưa duyệt mỹ thuật",
    "provenance": "project_generated",
    "rights": {"adapt": "yes", "commercialFilm": "yes", "redistributeSource": "yes",
               "externalInference": "no", "train": "no"},
    "approval": "draft", "tags": ["tranh-thu", "chua-duyet-my-thuat"]
  },
  "style": { "id": "ink-pilot", "version": 1, "referenceHeightPx": 800, "...": "..." },
  "drawings": [{
    "id": "lan.arm.R.side.straight", "version": 1, "owner": {"id": "lan", "version": 1},
    "view": "arm.R.side", "space": "arm_right", "region": "arm.R",
    "canvas": {"width": 640, "height": 960}, "referenceHeightPx": 800,
    "layers": [{"id": "sleeve", "surface": "sleeve.R", "kind": "fill", "order": 1,
                "file": "lan.arm.R.side.straight/sleeve.png"}],
    "strokes": "lan.arm.R.side.straight/strokes.svg",
    "landmarks": [{"id": "shoulder.R", "position": [301.5, 214.0], "bone": "shoulder.R"}, "..."],
    "frames": [{"bone": "shoulder.R", "origin": "shoulder.R", "axis": "elbow.R"},
               {"bone": "elbow.R", "origin": "elbow.R", "axis": "wrist.R"}],
    "mesh": {"kind": "auto", "cellPx": 12},
    "domain": {"yawDeg": [55, 150], "pitchDeg": [-75, 75],
               "poses": [{"joint": "elbow.R", "angleDeg": [0, 100], "bendSign": 1}]},
    "mirrorPolicy": "forbid",
    "correctives": [{"id": "elbow.bulge", "joint": "elbow.R", "angleDeg": [45, 95],
                     "offsets": [{"target": "vertex:41", "delta": [2.5, 0]}],
                     "widthScale": 1.0, "approved": false}],
    "joins": [{"id": "fold.open", "a": {"stroke": "fold", "end": "start"},
               "b": {"stroke": "sleeve.back.upper", "end": "end"}, "kind": "corner",
               "open": "fold.end"}],
    "approval": "draft"
  }],
  "flat": [{"id": "lan.flat.front", "owner": {"id": "lan", "version": 1}, "file": "flat/lan.png"}]
}
```

Quy tắc đường dẫn (`art::artset::safe_join(root, rel) -> Result<PathBuf, Issue>`): chỉ ký tự `[A-Za-z0-9._@/-]`, không rỗng, không bắt đầu `/`, không đoạn `.`/`..`, mỗi đoạn qua `ids::path_segment_problem`; sau `canonicalize` phải nằm dưới `canonicalize(root)` (bắt symlink ra ngoài) → `ART_PATH_UNSAFE`.

### 5.2 PNG (`art/png.rs`)

```rust
pub const PNG_MAX_SIDE: u32 = 8192;
pub const PNG_MAX_PIXELS: u64 = 33_554_432;
pub struct RasterInfo { pub width: u32, pub height: u32, pub color_chunks: Vec<String> }
pub struct Rgba8 { pub width: u32, pub height: u32, pub data: Vec<u8> } // alpha thẳng
pub struct AlphaBlob { pub bbox: [u32; 4], pub area: u32, pub centroid: [f64; 2] }
pub fn probe_png(bytes: &[u8]) -> Result<RasterInfo, Issue>;      // chỉ đọc header + chunk
pub fn decode_rgba8(bytes: &[u8]) -> Result<Rgba8, Issue>;
pub fn encode_rgba8(img: &Rgba8, fast: bool) -> Result<Vec<u8>, Issue>; // nén cố định → tất định
pub fn alpha_bbox(img: &Rgba8, min_alpha: u8) -> Option<[u32; 4]>;
/// Thành phần 4-liên thông của điểm ảnh alpha < 128 KHÔNG nối ra biên ảnh và có diện tích
/// trong [min_area, max_area].
pub fn enclosed_holes(img: &Rgba8, min_area: u32, max_area: u32) -> Vec<AlphaBlob>;
/// Lượng tử 4 bit/kênh trên điểm ảnh alpha ≥ 128, lấy `k` ô nhiều nhất (hòa thì theo chỉ số ô),
/// màu là tâm ô `#rrggbb`, `share` = tỷ lệ số điểm.
pub fn palette(img: &Rgba8, k: usize) -> Vec<PaletteEntry>;
```

Chỉ nhận `ColorType::Rgba`, `BitDepth::Eight` (interlace được phép). PNG lưu vào kho bằng **byte gốc** (digest = SHA-256 tệp), không mã hóa lại.

### 5.3 SVG tập con (`art/svg.rs`)

Ngữ pháp được nhận (mọi thứ khác → `SVG_UNSUPPORTED`, kèm phần tử/thuộc tính/lệnh và dòng):

- Mở đầu tùy chọn `<?xml …?>`, chú thích `<!-- -->`. `<!DOCTYPE`, thực thể ngoài 5 thực thể XML chuẩn và tham chiếu ký tự số → từ chối (tránh mở rộng thực thể).
- `<svg>` gốc: thuộc tính `xmlns`, `width`, `height` (số, đơn vị trống hoặc `px`, phải bằng canvas), `viewBox` (nếu có phải đúng `0 0 W H`), `version`, `id`, `data-*`.
- `<g>`: chỉ `id`, `data-*`. KHÔNG `transform`, `style`, `class`.
- `<title>`, `<desc>`, `<metadata>`: bỏ qua nội dung.
- `<path>`: `id` (bắt buộc, = `Stroke.id`), `d` (bắt buộc), `data-layer` (bắt buộc, ID lớp của tranh), `data-role` (`outer|inner|occlusion`, mặc định `outer`), `data-class`, `data-anchors`, `data-open-ends`, `data-corners` (số nguyên), `stroke-width` (một số dương) **hoặc** `data-widths` (dãy số dương, một số cho mỗi điểm trên đường), `fill` chỉ nhận `none`, `stroke` (màu, bỏ qua — màu nét do phong cách quyết định), `stroke-linecap`, `stroke-linejoin` (bỏ qua). `style=`, `transform=`, `marker*`, `clip-path`, `mask`, … → từ chối.
- `d`: chỉ lệnh tuyệt đối `M L C Q Z`; đúng một `M` ở đầu; `Z` chỉ ở cuối (→ `closed = true`); chữ thường, `H V S T A` → từ chối. Số theo ngữ pháp SVG (có `e`), phải hữu hạn; điểm nằm ngoài `[−W, 2W]×[−H, 2H]` → `SVG_UNSUPPORTED` (`outside canvas`).
- Chuyển sang `StrokePoint`: mỗi điểm trên đường (sau `M`, mỗi `L/C/Q`) là một điểm; `C c1 c2 p`: `handleOut` của điểm trước = c1, `handleIn` của `p` = c2; `Q q p` nâng bậc chính xác: `c1 = p0 + 2/3(q − p0)`, `c2 = p + 2/3(q − p)`.

```rust
pub const SVG_MAX_BYTES: usize = 4 * 1024 * 1024;
pub fn parse_strokes(text: &str, canvas: ImageSize, layers: &[String], file: &str)
    -> Result<Vec<Stroke>, Vec<Issue>>;
/// Ghi đúng tập con trên; `parse_strokes(write_strokes(s)) == s` (số ghi bằng `{}` ngắn nhất
/// đọc lại đúng của Rust, `Q` không bao giờ được ghi).
pub fn write_strokes(strokes: &[Stroke], canvas: ImageSize) -> String;
```

### 5.4 Nhập (`art/artset.rs`)

```rust
pub struct ArtSource { root: PathBuf }
impl ArtSource {
    pub fn open(dir: &Path) -> Result<ArtSource, Issue>;          // IO_ERROR nếu không phải thư mục
    pub fn manifest(&self) -> Result<(ArtSetManifest, Vec<u8>), Issue>; // JSON_SYNTAX/SCHEMA_MISMATCH
    pub fn read(&self, rel: &str) -> Result<Vec<u8>, Issue>;      // ART_PATH_UNSAFE / ART_FILE_MISSING
}
pub struct ImportPlan {
    pub index: ArtSetIndex, pub asset: Asset, pub style: Option<Style>,
    pub drawings: Vec<Drawing>, pub drafts: Vec<DrawingDraft>,
    /// Byte cần ghi vào kho (PNG, SVG, ảnh phẳng, chỉ mục), theo thứ tự đường dẫn.
    pub objects: Vec<(String, Digest, Vec<u8>)>,
}
pub fn plan_import(src: &ArtSource, bundle: &Bundle) -> (Option<ImportPlan>, ValidationReport);
pub struct ImportOutcome { pub pinned: Vec<(String, Pin)>, pub unchanged: Vec<Pin>, pub objects_written: usize }
pub fn apply_import(store: &HybridStore, manifest: HybridManifest, plan: &ImportPlan)
    -> Result<ImportOutcome, Issue>;
```

Thuật toán `plan_import` (không ghi gì):

1. Đọc `artset.json` nghiêm; `schema` ≠ `ARTSET_SCHEMA` → `SCHEMA_VERSION_UNSUPPORTED`.
2. Với mọi tệp tham chiếu (lớp, SVG, ảnh phẳng, `asset.sources`): đọc an toàn, băm. `ArtSetIndex.files` sắp theo `path`; `manifest` = SHA-256 byte `artset.json`. `Asset.sha256 = digest_of(index)`, `Asset.source = "artset:<tên thư mục>"`, các trường quyền/chủ sở hữu/giấy phép chép từ `ArtSetAsset`.
3. Mỗi lớp: `probe_png` + kiểm kích thước; lớp `fill`: `enclosed_holes(img, 4, (0,05·referenceHeightPx)²)` → `ART_ALPHA_HOLE` (review, không chặn).
4. SVG → `parse_strokes`.
5. Lưới: `Explicit` dùng nguyên; `Auto{cellPx}` → `art::mesh::auto_mesh` (5.5).
6. Dựng `Drawing { asset: asset.doc_ref(), style: manifest.style hoặc Character.style của owner, layers[].pixels = digest, strokes, mesh, frames, joins, correctiveOf, … }`.
7. Ảnh phẳng → `art::draft::draft_from_flat` (5.6) → `DRAWING_DRAFT` (note).
8. Kiểm: `validate_asset`, `validate_style`, `validate_drawing(d, Some(&lib_mới))` với `lib_mới` = thư viện gói hiện tại + tài sản/phong cách/tranh mới; `VIEW_SPACE_MISMATCH`; `STROKE_OUTSIDE_MESH`; trùng `id@version` mà khác digest với ghim đang có → `PIN_CONFLICT` (chặn, không cho ghi đè một phiên bản; muốn đổi phải tăng `version`).
9. Báo cáo ghi dưới phép `ART_IMPORT` (+ `DRAWING_DATA`, `RIGHTS_DATA` của tài liệu mới). Có lỗi block → `None`.

`apply_import`: `put_object` từng byte (thứ tự cố định) → `store.pin` asset/style/tranh/bản nháp → thêm ghim chưa có vào manifest (ghim trùng hệt → `unchanged`) → `save_manifest` một lần, nguyên tử. Lỗi giữa chừng để lại đối tượng mồ côi vô hại, manifest không đổi (ghi chú rủi ro M3: chưa khóa tiến trình).

Quyền: nhập KHÔNG chặn vì quyền; quyền được thi hành khi dùng (6.6). `validate_asset` vẫn báo `RIGHTS_UNKNOWN` (review). Mức duyệt (`approval`) chép nguyên từ manifest; tranh sinh bằng mã luôn `draft`.

### 5.5 Lưới tự động (`art/mesh.rs`)

```rust
pub fn auto_mesh(d: &Drawing, layers: &[(&str, &Rgba8)], cell: f64) -> Result<DeformMesh, Issue>;
pub fn frame_weights(d: &Drawing, p: [f64; 2]) -> Vec<BoneWeight>;
pub struct MeshBinding { /* chỉ số lưới ô để tìm tam giác, tam giác thấy được, gắn mẫu nét và mốc */ }
pub fn bind(d: &Drawing, visible: &[bool]) -> Result<MeshBinding, Issue>; // STROKE_OUTSIDE_MESH
```

- Ô vuông cạnh `c` phủ `bbox(alpha ≥ 1 mọi lớp ∪ mọi nét ∪ mọi mốc)` nới 2 ô; giữ ô có alpha > 0 trong lân cận 1 ô, hoặc có nét/mốc đi qua ("vẽ dư", SPEC 438). Mỗi ô 2 tam giác, đường chéo cố định ↘, thứ tự đỉnh cho diện tích dương (Y-xuống). Đỉnh dùng chung; `uv = rest / canvas`; `region = Drawing.region`.
- Trọng số theo chuỗi khung (SPEC 462 với khung 2D): chiếu `p` lên từng đoạn khung `[o_i, x_i]`, tham số `t_i`, khoảng cách `d_i`. Khung gần nhất `i*` nhận trọng số; nếu `p` nằm trong dải khớp của mối nối `J` giữa hai khung liên tiếp (`x_i == o_j`), bề rộng dải `b = 0,15·min(|x_i − o_i|, |x_j − o_j|)`, thì `w_j = smoothstep((s + b)/(2b))`, `w_i = 1 − w_j` với `s` là khoảng có dấu dọc trục từ `J`. Tranh một khung: trọng số 1. Tổng = 1, không âm (đáp ứng `MESH_WEIGHTS`).
- Gắn: mỗi mẫu nét (5.7) và mỗi mốc được gắn một lần `(tam giác, tọa độ trọng tâm)` trên lưới nghỉ; tam giác "thấy được" = có alpha > 0 ở ít nhất một đỉnh/tâm trong lớp tô nào đó.

### 5.6 Ảnh phẳng → bản nháp (`art/draft.rs`)

`draft_from_flat(id, owner: &Character, asset: DocRef, png: &[u8]) -> Result<DrawingDraft, Issue>`:
`alpha_bbox`, `palette(8)`, gợi ý mốc bằng cách đặt rig ở tư thế nghỉ, chiếu trực giao chính diện (camera trước mặt nên bên PHẢI cơ thể nằm bên TRÁI ảnh), co cho `H` khớp chiều cao bbox, đáy chân ở đáy bbox; mọi gợi ý `confidence = heuristic`. `unknownRegions` mặc định = danh sách SPEC 383 ("mặt khuất", "tỷ lệ ngoài ảnh", "ngón tay", "tóc sau đầu", "tuổi", "bất đối xứng") cộng mọi vùng có trong `ViewSpec.visible` của nhân vật. `status = awaiting_artist`. Bản nháp KHÔNG vào `Library.drawings`: bộ chọn không bao giờ thấy nó; `validate` ghi `DRAWING_DRAFT` (note) cho từng bản nháp còn chờ.

### 5.7 Tranh thử sinh bằng mã

Hai tầng, cùng tất định:

**`studio_hybrid::fixture::art`** (vector, không điểm ảnh):

```rust
pub enum ArtLook { InkTall, Chibi }
#[derive(Default)] pub struct ArtFaults {
    pub alpha_hole: bool, pub joint_ring: bool, pub two_piece_sleeve: bool,
    pub undeclared_gap: bool, pub hair_over_hand: bool, pub grip_corrective: bool,
    pub rights_unknown: bool }
pub struct CastMember<'a> { pub character: &'a Character, pub camera_side: BodySide }
pub struct PaintShape { pub polygon: Vec<[f64; 2]>, pub color: String, pub clear: bool }
pub struct TestArt {
    pub manifest: ArtSetManifest, pub style: Style,
    /// (drawing id, layer id) → hình tô; `testart` raster hóa thành PNG.
    pub paints: BTreeMap<(String, String), Vec<PaintShape>>,
    pub strokes: BTreeMap<String, Vec<Stroke>>,   // drawing id → nét (ghi ra SVG)
    pub views: BTreeMap<String, Vec<ViewSpec>>,   // character id → góc tranh khai báo
}
pub fn art_style(look: ArtLook) -> Style;
pub fn test_art(look: ArtLook, p: &Proportions, cast: &[CastMember], prop: Option<&Prop>,
                faults: &ArtFaults) -> Result<TestArt, Issue>;
pub fn art_views(c: &Character, camera_side: BodySide, asset: &DocRef) -> Vec<ViewSpec>;
```

- **Phong cách.** `ink-pilot@1` (người cao, nét mực): `referenceHeightPx 800`, outer `[3,5]`, inner `[1,3]`, `inkColor #1c1c1c`, `openAllowed ["fold.end"]`, `forbidden ["joint_ring","double_face"]`, `innerAllowed ["fold","cuff","face"]`, `exposureFrames [1,2,3,6]`. `chibi-pilot@1` (chibi, nét riêng): `referenceHeightPx 640`, outer `[4,6]`, inner `[2,3]`, `inkColor #4b2e2a`, `openAllowed []` (biên kín, SPEC 424), tóc màu, đầu lớn. Cả hai `approval: draft`. ID khác `ink@1` của lab để không `PIN_CONFLICT`.
- **Góc tranh** (mỗi nhân vật, theo phía máy; Lan: máy bên phải cơ thể, Minh: bên trái). Body/Head: `q` yaw `[15, 55]` (Minh `[−55, −15]`), `side` `[55, 125]` (Minh `[−125, −55]`), pitch `[−25, 35]`, `hysteresisDeg 5` → vào nghiêng ở 60°, về 3/4 dưới 50° đúng ví dụ SPEC 358, không chồng miền (không `VIEW_OVERLAP`). Tay (ArmRight/ArmLeft): `arm.X.q` `[−40, 55]`, `arm.X.side` `[55, 150]` (Minh đối dấu), pitch `[−75, 75]` (hệ tay xoay theo vai nên pitch rộng — xem rủi ro R3). Mọi góc `approved: false`, `art` = DocRef tài sản bộ tranh, `visible` = mọi vùng có tranh.
- **Vùng mỗi góc** (9 tranh): `torso`, `legs`, `head`, tay gần `arm.N` bản duỗi (`poses elbow [0,100], bendSign`) và bản gập sâu (`[85,150]`, `correctiveOf{base: bản duỗi, reason: deep_flex}`, vẽ ở 125°), bàn tay gần `hand.N` mở (`grips [{grip.N, false}]`) và nắm (`grips [{grip.N, true}]`, lớp `palm` surface `palm` + lớp `fingers` surface `fingers.front` — trùng `FingerZone.layers` của hộp), tay xa `arm.F` duỗi (`[0, 60]`), `hand.F` mở. Hộp: góc `box.front` `[−60, 60]`, `box.side` `[60, 120]`, `box.back` `mirrorOf box.front` (tranh hộp `mirrorPolicy allow`), `box.side.L` `mirrorOf box.side`.
- **Hình học**: mỗi tranh dựng bằng cách đặt rig ở tư thế chuẩn của tranh (nghỉ; hoặc khuỷu gập 125° quanh trục bản lề của rig), FK (`solve_fk`), chiếu qua camera trực giao chuẩn của góc (yaw = tâm miền: 35°/90°, pitch 0, tỷ lệ `referenceHeightPx/H`, đặt giữa canvas). Mốc = ảnh chiếu của khớp/socket → mốc khớp rig chính xác (test ≤ 1e-9 px). Đường bao tay áo: lệch hai bên trục vai→khuỷu→cổ tay theo bán kính (tall: cánh tay trên 0,05 m, cẳng tay 0,042 m; chibi: tỷ lệ theo `H` lớn hơn 1,25×), làm trơn bằng Bézier. Nét: `sleeve.front.upper/lower`, `sleeve.back.upper/lower` (mối `smooth` trong cùng tranh tại khuỷu), `sleeve.cap`, `cuff` (inner, class `cuff`), `fold` (inner, class `fold`, đầu `start` cách `sleeve.back.upper.end` 2w, `openEnds ["fold.end"]`, mối `corner` có `open: "fold.end"`). Mặt: mắt/miệng nét trong class `face`; tóc `hair.back` (`depthBiasM +0.06·H/1.65`) và `hair.front` (`−0,02·H/1.65`), ngôi tóc theo bên cơ thể (dấu nhận dạng, `identity: ["ngôi tóc bên phải cơ thể"]` cho Lan) — tranh hai phía không phải ảnh lật của nhau. Mặt nạ đa giác cho mỗi bề mặt tô. Hình bù tay duỗi: `elbow.bulge` dốc `[45, 95]` đẩy các đỉnh phía ngoài khuỷu ra 0,15 bán kính.
- **Biến thể lỗi**: `alpha_hole` đục elip trong suốt 6×4 px (canvas) trong lớp `sleeve` ở dải khuỷu; `joint_ring` thêm nét `outer` kín bán kính 0,8·bán kính tay quanh mốc khuỷu; `two_piece_sleeve` tách tay áo thành `arm.N.upper` và `arm.N.lower`, mỗi mảnh một khung, mỗi mảnh có đường bao kín cắt ngang ở khuỷu, kèm mối `smooth` chéo tranh; `undeclared_gap` bỏ `open` khỏi mối `fold`; `hair_over_hand` đặt `hair.front.depthBiasM = −0,25·H/1,65`; `grip_corrective` thêm hình bù trên tranh nắm dời mốc `grip.N` 6 px; `rights_unknown` đặt `adapt/commercialFilm = unknown`.

**`studio_renderer::hybrid_art::testart`** (điểm ảnh):

```rust
pub fn rasterize(art: &TestArt) -> Result<BTreeMap<(String, String), Vec<u8>>, Issue>; // PNG
pub fn write_artset(art: &TestArt, dir: &Path) -> Result<Vec<PathBuf>, Issue>;
```

tiny-skia tô đa giác có khử răng cưa, `clear` dùng `BlendMode::Clear`; PNG mã hóa qua `art::png::encode_rgba8(fast = false)`; SVG qua `art::svg::write_strokes`; `artset.json` qua `canon::to_pretty_string`. Ghi bằng `write_atomic`.

### 5.8 Fixture cảnh (`fixture/scenes.rs`)

- `t02_elbow(p) / t02_with(p, &ElbowOptions{ pole_flip })` → `ElbowScene { take, characters: [lan], style, cameras: BTreeMap<&'static str, HybridShot> }`. Take 48 khung (2 s ở 24 fps), Lan nhìn +Y, hai bàn chân khóa đế suốt take, đích IK tay phải (hệ root) suy từ vai, tầm với và vị trí đầu của CHÍNH tỷ lệ đó (không chép tọa độ): khung 0 buông (gập ≈ 10°) → 16 trước ngực (≈ 60°) → 28 trước mặt, ngang mắt (≈ 110°) → 40 sát cằm phía trái (≈ 140°) → 47 giữ; nội suy smoothstep. `pole_flip` đổi pole tay phải sang `(0, 0,6, 0,8)` (khuỷu hướng lên/trước).
  Camera: `3q` phối cảnh, yaw thân 35°, pitch 8°, `fy` sao cho `h ≈ 0,75·ảnh`; `side` trực giao từ +X (yaw 90°); `back` trực giao từ −Y (yaw 180°, ngoài miền).
- `HandoffOptions.three_quarter: bool`: thêm camera trực giao ở phương vị 45° giữa −Y và +X (Lan yaw ≈ +45° → 3/4 trước; Minh yaw ≈ −135° → lưng, ngoài miền).

### 5.9 CLI bước I

```
hybrid import-drawing --set <dir> [--dry-run]
hybrid fixture --case t01|t02|t03 --proportion tall|chibi [--variant …] [--with-art] [--force]
hybrid validate [--purpose preview|export]
```

- `import-drawing`: chỉ ghi `hybrid/objects/` và `hybrid/project.json`; `--dry-run` không ghi gì. stdout: `{status, asset, pinned:[…], unchanged:[…], drafts:[…], objectsWritten, summary, checks, issues}`. Thoát 0 nếu không block; 2 nếu block (không ghi manifest); 1 nếu sai cú pháp.
- `fixture --with-art`: chọn `ArtLook` theo tỷ lệ (tall → InkTall, chibi → Chibi); nhân vật được `prepare_character` + `views = art_views(...)` + `style = art style`; ghi bộ tranh vào `cache/hybrid/artset/<asset-id>/` rồi gọi CHÍNH hàm nhập (`plan_import` + `apply_import`). T02 ghi các cảnh v5/hybrid `elbow-3q`, `elbow-side` (+ `elbow-back` với `--variant back-camera`); T03 ghi `handoff` (+ `handoff-3q` với `--variant three-quarter`). Biến thể mới: `pole-flip` (t02), `alpha-hole`, `joint-ring`, `hair-over-hand`, `exposed-joint`, `undeclared-gap`, `back-camera` (t02), `three-quarter`, `exposure-mismatch`, `grip-corrective` (t03), `rights-unknown`. Biến thể tranh cần `--with-art` (thiếu → `USAGE`). Không có `--with-art`: hành vi M1 giữ nguyên byte.
- `validate --purpose export`: chạy thêm `RIGHTS_PURPOSE` với `commercial_film` (mặc định không chạy, như M1).
- `HybridStore::check` thêm phép `ART_OBJECTS`: mọi `pixels` của lớp/mặt nạ, mọi `source` của bản nháp: `get_object` + `probe_png` + đúng canvas; `NOT_RUN` khi không có tranh/bản nháp nào.

### 5.10 `validate_drawing` mở rộng (tĩnh)

`frames` trỏ mốc có `bone`/`socket`; `bone` của khung là khóa dùng trong trọng số; mỗi `BoneWeight.bone` phải là một `frames[].bone` khi `frames` không rỗng (thay luật cũ "khớp của rig" cho tranh có khung); `joins` trỏ nét có thật trong tranh (nét chéo tranh chỉ kiểm khi dựng → `JOIN_MISSING`); `open` hợp lệ (`OPEN_END_UNDECLARED`); `bendSign ∈ {−1, 1}` (`BAD_VALUE`); `grips[].socket` là socket của chủ (`BAD_REFERENCE`); `correctiveOf.base` cùng chủ, cùng vùng, cùng góc (`BAD_REFERENCE`); `DrawingCorrective.replacement` phải có `correctiveOf.base` trỏ ngược lại; mốc giả `@center/@corner<i>` chỉ cho tranh đạo cụ; `depthBiasM` hữu hạn; `Style.inkColor` dạng `#rrggbb`; nét `inner` có `class` ∉ `innerAllowed` → `INNER_STROKE_SKIPPED` (note); mối nối trong cùng tranh đo ở hình nghỉ (gap/tiếp tuyến/bề rộng như 7.6, đơn vị canvas) → `INK_GAP/INK_TANGENT/INK_WIDTH_JUMP` sớm (review). Ở mức gói: `POSE_BAND_NARROW`, `POSE_GAP`, `POSE_JOINT_UNSUPPORTED`, `MIRROR_FORBIDDEN` cho góc `mirrorOf` khi nhân vật `forbid` (đã có).

### 5.11 Kế hoạch test bước I

| Test | Nơi | Khẳng định |
|---|---|---|
| `svg_accepts_absolute_m_l_c_q_z`, `svg_quadratic_elevates_exactly` | `art::svg` | điểm/handle đúng, `closed` theo `Z` |
| `svg_rejects_relative_arcs_shorthand_transform_style_doctype` | `art::svg` | `SVG_UNSUPPORTED` kèm `command=a`, `attr=transform`, … |
| `svg_widths_must_match_points`, `svg_path_needs_id_and_layer`, `svg_single_subpath_only`, `svg_non_finite_rejected` | `art::svg` | mã tương ứng |
| `svg_write_parse_round_trip_is_bit_exact` | `art::svg` | `==` từng bit |
| `png_rgba8_only`, `png_size_must_match_canvas`, `png_truncated_is_decode_error`, `png_color_chunks_are_noted` | `art::png` | mã tương ứng |
| `enclosed_holes_ignore_background_open_to_border`, `palette_is_deterministic` | `art::png` | |
| `auto_mesh_weights_sum_to_one_and_cover_strokes`, `auto_mesh_orientation_is_consistent` | `art::mesh` | qua `validate_drawing` không lỗi lưới |
| `test_art_is_deterministic_on_both_looks` | `fixture::art` | hai lần sinh → digest mọi tài liệu trùng |
| `test_art_landmarks_are_rig_projections` | `fixture::art` | sai ≤ 1e-9 px ở tư thế chuẩn |
| `test_art_covers_sleeve_two_views_two_states_and_split_hand_layers` | `fixture::art` | đủ 9 tranh/góc, tay nắm có `palm` + `fingers.front` |
| `ink_declares_intentional_open_end_chibi_does_not` | `fixture::art` | |
| `new_optional_fields_keep_old_digests` | `tests/art_import.rs` | byte JSON chuẩn và digest tài liệu cũ không đổi |
| `import_pins_by_digest_and_is_idempotent` | `tests/art_import.rs` | lần 2 `pinned = []`, manifest trùng byte |
| `same_version_other_content_is_pin_conflict_and_manifest_untouched` | `tests/art_import.rs` | `PIN_CONFLICT`, manifest trùng byte trước/sau |
| `unsafe_paths_are_rejected` (`../x.png`, tuyệt đối, symlink ra ngoài) | `tests/art_import.rs` | `ART_PATH_UNSAFE`, không ghi gì |
| `missing_file_and_unknown_artset_field_are_reported` | `tests/art_import.rs` | `ART_FILE_MISSING`, `SCHEMA_MISMATCH` |
| `view_space_must_match_view`, `stroke_outside_mesh_blocks` | `tests/art_import.rs` | |
| `flat_image_becomes_draft_never_a_drawing` | `tests/art_import.rs` | `Library.drawings` không đổi, `manifest.drafts` có ghim, bản nháp có bảng màu/gợi ý/vùng chưa biết, `DRAWING_DRAFT` |
| `asset_digest_is_index_digest` | `tests/art_import.rs` | `Asset.sha256 == digest_of(index)`; chỉ mục liệt kê mọi tệp |
| `alpha_hole_in_source_art_is_reviewed_at_import` | `tests/art_import.rs` | `ART_ALPHA_HOLE` |
| `testart_bytes_are_identical_across_runs` | `studio-renderer` | hai thư mục `<pid>-a/b` trùng byte |
| `import_drawing_writes_only_objects_and_manifest`, `import_dry_run_writes_nothing`, `fixture_with_art_then_validate_runs_drawing_checks` | `studio-mcp/tests/hybrid_art_cli.rs` | `project.json` v5 trùng byte; `DRAWING_DATA`, `ART_OBJECTS` không còn `NOT_RUN` |
| `fixture_without_art_is_unchanged` | `hybrid_art_cli.rs` | stdout + mọi tệp trùng byte với hành vi M1 |

## 6. Bước II — E06 chọn tranh

### 6.1 Góc nhìn tương đối

- Diễn viên: dùng `ActorView.views` (đã có) — `(space, yawDeg, pitchDeg)` trong hệ khớp `viewFrames`. Hệ tay là khớp vai: yaw là phương vị của máy QUANH trục cánh tay trên, pitch lớn khi nhìn dọc cánh tay (đúng thứ quyết định dáng tay áo).
- Đạo cụ: `projection::prop_view_angles(frame, prop_view, prop) -> Option<(f64, f64)>` = `view_angles_toward(camera.toward_camera(center), frame')` với `frame' = transform ∘ R_z(α)`, `α` xoay +Y về `Prop.front` chiếu XY.
- Vùng → hệ: lấy từ `ViewSpec.space` của các góc có tranh của vùng; vùng chỉ có trong `missing` thì theo tên (`head*` → Head, `arm.R*/hand.R*` → ArmRight, `arm.L*/hand.L*` → ArmLeft, khác → Body). Một vùng có tranh ở hai hệ khác nhau → `BAD_VALUE` (review) ở `validate`.

### 6.2 Kiểu

```rust
pub const POSE_HYSTERESIS_DEG: f64 = 3.0;
pub const FLICKER_WINDOW_FRAMES: i64 = 6;
choice!("snake_case" pub enum RenderPurpose { Preview, Export });
pub struct SelectOptions { pub purpose: RenderPurpose, pub pose_hysteresis_deg: f64 }
#[derive(Ord, …)] pub struct RegionKey { pub entity: String, pub region: String }
pub enum NeedKind { View, Pose, Grip, Mirror, Foreshorten, Layers, Rejected }
pub enum ChoiceReason { Entered, Kept, ShotStart, Replacement }
pub struct RegionChoice {
    pub key: RegionKey, pub owner: DocRef, pub space: ViewSpace,
    pub yaw_deg: f64, pub pitch_deg: f64, pub view: Option<String>,
    pub drawing: Option<DocRef>, pub mirrored: bool,
    /// (ID hình bù, trọng số k(θ)) theo thứ tự khai báo.
    pub correctives: Vec<(String, f64)>,
    pub angles: BTreeMap<String, f64>, pub grips: BTreeMap<String, bool>,
    pub reason: ChoiceReason, pub need: Option<NeedKind>,
    /// Khung (của take) mà hình của vùng được lấy mẫu (giữ hình theo `ExposureRule`).
    pub held_frame: i64,
}
pub struct FrameChoice { pub frame: i64, pub shot: String, pub regions: Vec<RegionChoice> }
pub struct SelectionState { /* góc & tranh đang dùng theo RegionKey, lịch sử đổi để đo nhấp nháy */ }
pub struct NeedSample { pub frame: i64, pub shot: String, pub key: RegionKey, pub owner: DocRef,
    pub kind: NeedKind, pub space: ViewSpace, pub yaw_deg: f64, pub pitch_deg: f64,
    pub angles: BTreeMap<String, f64>, pub grips: BTreeMap<String, bool>,
    pub nearest_view: Option<String>, pub contact_sockets: Vec<SocketRef> }
pub struct ShotSelection { pub frames: Vec<FrameChoice>, pub needs: Vec<NeedSample>, pub issues: Vec<Issue>, pub metrics: Vec<Metric> }

pub fn joint_angles(frame: &ShotFrame, actor: &str, c: &Character) -> BTreeMap<String, f64>; // khớp giữa → flexDeg
pub fn grip_states(frame: &ShotFrame, take: &Take, lib: &Library, entity: &str) -> BTreeMap<String, bool>;
pub fn select_frame(lib: &Library, take: &Take, frame: &ShotFrame, held: &HeldFrames,
                    state: &mut SelectionState, opts: &SelectOptions) -> (FrameChoice, Vec<NeedSample>, Vec<Issue>);
/// Chọn cho MỌI khung của shot từ khung đầu shot (trạng thái mới ở cú cắt). Kết quả của một khung
/// không phụ thuộc khoảng người dùng yêu cầu.
pub fn select_shot(lib: &Library, take: &Take, shot: &HybridShot, frames: &[ShotFrame],
                   held: &HeldFrames, opts: &SelectOptions) -> ShotSelection;
```

`HeldFrames`: với mỗi `(entity, region)` có `ExposureRule` (theo `owner` + `layer` = tên vùng hoặc ID lớp; ID lớp quy về vùng chứa nó), `held_frame = rule.held_frame(shot_first, f)`. Giữ hình = giữ TƯ THẾ THẾ GIỚI của khung giữ, máy vẫn theo khung hiện tại: `ShotFrame` giữ được dựng bằng `project_frame` trên bản sao `WorldFrame` của khung giữ đã đổi `frame/tick` sang khung hiện tại.

### 6.3 Thuật toán chọn cho một vùng (tất định)

1. Ứng viên `C` = tranh của chủ, cùng vùng, `approval ≠ rejected`. Rỗng mà vùng có trong `missing` của góc đang xét → `NEED_DRAWING(view)`; rỗng hoàn toàn → vùng không được dựng (không phải lỗi) trừ khi nhân vật không có tranh nào → một `NEED_DRAWING(view)` cho cả nhân vật.
2. `V_r` = góc có ít nhất một ứng viên (góc `mirrorOf` được tính có ứng viên của góc nguồn). `view = select_view(V_r, space, yaw, pitch, state.view(key))` (trễ `hysteresisDeg`, góc khai báo trước thắng). `None` → `NEED_DRAWING(view)` kèm góc gần nhất (khoảng cách góc nhỏ nhất tới miền).
3. Góc có `visible` khác rỗng mà vùng không nằm trong `visible` lẫn `missing` → vùng bị che theo thiết kế, không dựng. Trong `missing` → `NEED_DRAWING(view)`.
4. Lật: `view.mirrorOf = Some(src)` → ứng viên lấy từ `src`, `mirrored = true`; chỉ hợp lệ khi `Character.mirrorPolicy` (hoặc tranh của đạo cụ) và `Drawing.mirrorPolicy` đều ≠ `forbid` → ngược lại `MIRROR_FORBIDDEN` (block) + `NEED_DRAWING(mirror)`. `review` → `MIRROR_USED` (review); `allow` → `MIRROR_USED` (note).
5. Quyền (6.6) loại ứng viên → nếu loại hết: `RIGHTS_EXCLUDED`.
6. Lọc theo `domain`: yaw/pitch trong miền tranh; mỗi `PoseDomain` có `θ = angles[joint]` trong `[lo, hi]`; `bendSign` (nếu có) khớp chiều gập trên ảnh khi `|sin| ≥ sin 20°` (7.4); mọi `GripCondition` khớp `grips`.
   - Trễ: nếu tranh đang dùng `D_prev` còn thỏa với miền tư thế nới `pose_hysteresis_deg` (và yaw/pitch nới `view.hysteresisDeg`) → GIỮ (`Kept`).
   - Ngược lại chọn theo khóa ưu tiên: (a) tranh thay hợp lệ của hình bù đã duyệt (`DrawingCorrective.approved && replacement` có `θ ∈ [a0, a1]`) → `Replacement`; (b) `approval`: approved > review > draft; (c) tranh có `correctiveOf` (cụ thể hơn) trước tranh gốc; (d) miền tư thế hẹp hơn (tổng bề rộng nhỏ hơn); (e) thứ tự ghim trong manifest; (f) `id@version` theo thứ tự từ điển.
7. Không ứng viên nào thỏa: phân loại `NEED_DRAWING` theo điều kiện đầu tiên bị trượt khi nới dần (miền góc → `view`; tư thế → `pose`; tay → `grip`; tranh nắm thiếu lớp `FingerZone.layers` → `layers`; chỉ còn tranh `rejected` → `rejected`). Chiều gập trượt nhưng mọi điều kiện khác thỏa → KHÔNG tạo phiếu; ghi `BEND_SIDE_MISMATCH` (block) và vẫn dựng bằng tranh gần nhất để người xem thấy lỗi (pole lật thường là lỗi rig, không phải thiếu tranh).
8. `correctives` = `(id, k(θ))` của tranh được chọn; độ giãn (7.2) < 0,35 → `NEED_DRAWING(foreshorten)` (bộ phận chĩa thẳng vào máy).
9. Đổi tranh/góc ghi vào `state`; đo nhấp nháy: ≥ 2 lần đổi của cùng vùng trong cửa sổ 6 khung → `SELECTION_FLICKER`. Đổi góc giữa shot → `VIEW_SWITCH_IN_SHOT` (review cho Body/Head vì mắt/tóc nhảy; note cho tay).

Hai điều kiện trễ cho "ngưỡng vào/ra khác nhau": theo góc nhìn dùng `hysteresisDeg` (vào nghiêng ở 60°, ra ở 50°); theo tư thế dùng miền chồng (duỗi `[0,100]`, gập sâu `[85,150]`) + 3°: tăng dần đổi sang gập sâu ở > 103°, giảm dần về duỗi ở < 82°.

### 6.4 Lòng tay sau hộp, ngón trước hộp (`art/order.rs`)

```rust
pub const DEPTH_DEADBAND_RATIO: f64 = 0.01;   // ·H
pub struct DrawItem { pub entity: String, pub region: String, pub layer: String, pub surface: String,
                      pub surface_id: u16, pub depth_m: f64, pub depth_bias_m: f64, pub layer_order: i32 }
pub enum ConstraintSource { ShotRule { shot: String, index: usize }, FingerZone { contact: String, zone: String } }
pub struct OrderConstraint { pub front: ItemMatch, pub behind: ItemMatch, pub source: ConstraintSource }
pub struct DepthMemory { /* độ sâu hiệu dụng theo (entity, region) */ }
pub fn frame_constraints(shot: &HybridShot, frame: &ShotFrame, take: &Take, lib: &Library,
                         choice: &FrameChoice) -> Vec<OrderConstraint>;
pub fn order_items(items: &[DrawItem], cons: &[OrderConstraint], mem: &mut DepthMemory)
    -> (Vec<usize>, Vec<Issue> /* LAYER_ORDER_CYCLE */);
```

- Độ sâu vùng = trung bình độ sâu các mốc gốc khung (`origin`) của tranh đang dùng. Độ sâu hiệu dụng `d_eff` chỉ cập nhật khi `|d − d_eff| > DEPTH_DEADBAND_RATIO·H/2` (bộ lọc vùng chết → không đổi qua lại khi gần đồng phẳng, SPEC 493).
- Thứ tự cơ sở (xa → gần): `(d_eff + depthBiasM)` giảm dần, rồi `entity`, `region`, `layer.order`.
- Ràng buộc: (1) mọi `LayerOrderRule` của shot có `range ∋ tick`, `LayerRef.layer` khớp `DrawingLayer.surface`, rồi `DrawingLayer.id`, rồi tên vùng (cả vùng); (2) với mỗi `ContactView` khóa mà nguồn là socket trên chi của diễn viên và đích là socket `S` của đạo cụ có `FingerZone{socket: S}`: lớp của vùng tay (vùng có mốc `socket = nguồn`) có `surface ∈ zone.layers` → TRƯỚC mọi lớp của đạo cụ; các lớp còn lại của vùng tay (lòng) → SAU (SPEC 311). Chỉ trong khung tiếp xúc hiệu lực.
- Sắp tô pô Kahn, mỗi bước lấy nút sẵn sàng có thứ hạng cơ sở nhỏ nhất → tất định. Vòng → `LAYER_ORDER_CYCLE` (block) kèm chuỗi, dùng thứ tự cơ sở.

### 6.5 Phiếu yêu cầu tranh (`art/request.rs`)

```rust
pub struct NeedGroup { pub key: RegionKey, pub owner: DocRef, pub kind: NeedKind, pub shot: String,
                       pub frames: Vec<i64>, pub samples: Vec<NeedSample> }
pub fn group_needs(samples: &[NeedSample]) -> Vec<NeedGroup>;      // liền khung, cùng (key, kind, shot)
pub fn request_id(g: &NeedGroup) -> String;                         // need-<entity>-<region>-<kind>-<f0:04>-<f1:04>
pub fn build_request(g: &NeedGroup, lib: &Library, take: &Take, fps: Fps) -> DrawingRequest;
```

Trường của `DrawingRequest`:

| Trường | Cách điền |
|---|---|
| `id` | `request_id` (an toàn làm tên tệp; kiểm `path_segment_problem`) |
| `character` | DocRef chủ (nhân vật hoặc đạo cụ) |
| `range` | tick `[f0, f_last + 1)` |
| `view` | lời mô tả tiếng Việt: hệ, yaw/pitch min…max, tên định tính (chính diện/3/4/nghiêng/lưng/cao/thấp), góc tranh gần nhất và miền của nó, góc khớp, trạng thái tay |
| `domain` | `DrawingDomain{ yaw: [⌊min⌋₅ − 5, ⌈max⌉₅ + 5] chuẩn hóa, pitch tương tự kẹp [−90, 90], poses: [{joint, [⌊min⌋₅, ⌈max⌉₅]}], grips }` |
| `anchors` | mốc dùng trong `frames` của mọi tranh cùng vùng (mọi góc); vùng chưa có tranh → khớp/socket mặc định theo vùng (chuỗi chi; bàn tay: cổ tay + `grip`; đầu: `head`, `chest`; thân: `hips`, `chest`); cộng socket đích của tiếp xúc khóa đang hiệu lực (`box.left`) |
| `preserve` | `Character.identity` + "Bề rộng nét theo `<style>` (ngoài [a, b] px ở `<ref>` px)" + "Giữ ID nét như tranh `<gần nhất>`" + "Mốc nắm khớp đích chiếu" khi nắm |
| `layers` | bề mặt của các tranh cùng vùng; khi nắm bắt buộc có `palm` và `FingerZone.layers` |
| `unknowns` | vùng/bề mặt chưa từng vẽ ở góc này; "mặt khuất của `<vùng>`" với `kind=view` |
| `acceptance` | "Khớp mốc sau chiếu ≤ max(1 px, 0,003h)", "Không viền vòng, không khớp lộ", "Nét liền ở mối phải liền (hở ≤ 0,5w, lệch ≤ 15°, bề rộng ≤ 25%)", "Đúng lớp che (lòng sau, ngón trước khi nắm)", "Duyệt hình đầu, giữa, cuối" |
| `frames` | đầu, giữa, tệ nhất (xa miền nhất), cuối |
| `evidence` | `yaw=… pitch=… angles=… shot=… nearestView=…` |

Đầu ra mỗi phiếu dưới thư mục `requests/<id>/`: `request.json` (hợp đồng ZIP, `DrawingRequestContract::from_request`, snake_case, `span` theo khung), `request.runtime.json` (runtime camelCase), `frame-XXXX.png` (sơ đồ M1 tại các khung đại diện, nhãn bật), `landmarks.json` (ảnh chiếu mốc phải khớp tại các khung đó). Chỉ mục `requests/index.json`.

### 6.6 Quyền khi dựng

`RenderPurpose::Preview`: loại tranh có `adapt = no`; `adapt = unknown` vẫn dùng nhưng ghi `RIGHTS_UNKNOWN` (review). `Export`: dùng `check_rights(&[asset], Adapt)` + `CommercialFilm` → `no`/`unknown`/chưa duyệt đều loại → `RIGHTS_EXCLUDED` (block) + vùng vẽ giữ chỗ; tranh thử (draft) vì vậy KHÔNG xuất được cho tới khi người duyệt — đúng ý đồ. `ExternalInference`/`Train`/`RedistributeSource` chưa có thao tác nào dùng ở M2; được kiểm riêng ở M4 (ghi rõ).

### 6.7 CLI bước II

```
hybrid drawing-request --take <id@ver> [--scene <id>] [--shot <id>] [--range A:B | --frames a,b]
                       [--size WxH] [--purpose preview|export] [--out <dir>]
```

Giải (cache solve, 7.10) → chiếu mọi khung của các shot chọn → `select_shot` → ghi phiếu. Mặc định `cache/hybrid/requests/<take>/<scene>/`. Không cần raster. stdout: `{status, take, scene, needs: [{id, entity, region, kind, frames:[f0,f1], view}], outputs, checks, issues}`. Thoát 0 khi chạy xong (kể cả khi có phiếu — tạo phiếu là việc của lệnh này; `status = NEED_DRAWING`); 2 khi báo cáo tĩnh có lỗi block; 1 khi sai cú pháp.

### 6.8 Kế hoạch test bước II

| Test | Khẳng định |
|---|---|
| `view_switch_enters_side_at_60_and_leaves_at_50` | yaw quét 40→70→40: đổi đúng 2 lần, ở > 60° và < 50° |
| `pose_switch_has_band_and_never_flickers` | gập 0→150→0 đổi đúng 2 lần (>103°, <82°); dao động 95 ± 6° quanh biên: ≤ 1 lần đổi; không `SELECTION_FLICKER` |
| `approved_replacement_is_preferred_on_entry_only` | lúc vào chọn tranh thay đã duyệt; đang giữ tranh khác hợp lệ thì không nhảy |
| `mirror_only_when_policies_allow` | nhân vật `forbid` → `MIRROR_FORBIDDEN` + `NEED_DRAWING(mirror)`; hộp `allow` → `mirrored = true`, `MIRROR_USED` note |
| `grip_condition_picks_grip_hand_exactly_on_contact_frames` | T03: Lan nắm [0,48), Minh [36,96) |
| `missing_view_is_need_drawing_with_angles_and_nearest_view` | |
| `selection_resets_at_cut_and_replays_from_shot_start` | chọn cho 10..20 ≡ lát 10..20 của 0..48 |
| `hidden_regions_follow_visible_lists` | |
| `rights_exclude_for_export_and_review_unknown_for_preview` | `RIGHTS_EXCLUDED` / `RIGHTS_UNKNOWN` |
| `finger_zone_orders_palm_behind_fingers_front_only_while_gripping` | `order_items` trên T03 khung 40 và 60 |
| `depth_deadband_prevents_order_flicker`, `explicit_rule_beats_depth`, `order_cycle_is_reported_and_deterministic` | |
| `needs_group_into_contiguous_requests` | |
| `requests_satisfy_the_contract` | `request.json` đọc bằng `DrawingRequestContract` nghiêm, `to_request` khứ hồi, `anchors/layers/acceptance` ≥ 1, `span` theo khung |
| `request_lists_contact_sockets_and_finger_layers_when_gripping` | |
| CLI `t02_back_camera_writes_tickets_on_both_proportions` | phiếu cho torso/head/legs/tay; thoát 0; `NEED_DRAWING` |
| CLI `t03_three_quarter_requests_minh_back_only` | Lan được chọn tranh `q`, Minh `NEED_DRAWING(view)` |
| CLI `clean_scenes_write_no_ticket` | `VIEW_DOMAIN_COVERAGE VALIDATED` |

## 7. Bước III — E07 dựng hình cuối

### 7.1 Ánh xạ khung xương 2D (`art/affine.rs`)

Với khung `i` của tranh: canvas `o_i` (mốc `origin`), `x_i` (mốc `axis`), `u_i = (x_i − o_i)/|x_i − o_i|`, `n_i = J(u_i)`. Trên ảnh: `O_i = P(origin)`, `X_i = P(axis)` (ảnh chiếu khớp/socket trong `ShotFrame`; mốc giả của đạo cụ từ `PropView.center/corners`), `U_i = (X_i − O_i)/|X_i − O_i|`, `N_i = m·J(U_i)`, `m = −1` khi lật gương.

```
a_i  = |X_i − O_i| / |x_i − o_i|                 (tỷ lệ dọc trục — mang thu ngắn phối cảnh)
s    = px_per_m(origin) · H / referenceHeightPx   (tỷ lệ ngang; BoneScreen.pxPerM, socket: h/H·…;
                                                   đạo cụ: px_per_m_at(camera, depth)·2hz/refPx)
A_i(v) = O_i + a_i ((v − o_i)·u_i) U_i + s ((v − o_i)·n_i) N_i
ρ_i  = a_i / s                                    (độ giãn so với tranh vẽ ở cùng tỷ lệ)
```

`A_i` biến `o_i ↦ O_i`, `x_i ↦ X_i` CHÍNH XÁC (mốc khớp và mốc nắm dùng làm `axis` khớp đích chiếu tới sai số dấu phẩy động). `|X_i − O_i| < 0,5 px` → khung suy biến: dùng `U_i` của khung trước trong shot (trạng thái), và `ρ_i → 0` kích hoạt `NEED_DRAWING(foreshorten)` khi < 0,35; ngoài `[0,6; 1,4]` → `DEFORM_STRETCH` (review). Không áp luật chiều dài xương 2D cố định (SPEC 464).

```rust
pub struct Affine2 { pub m: [[f64; 3]; 2] }
impl Affine2 { pub fn apply(&self, p: [f64; 2]) -> [f64; 2]; pub fn det(&self) -> f64;
    pub fn inverse(&self) -> Option<Affine2>; pub fn from_triangles(src: [[f64;2];3], dst: [[f64;2];3]) -> Option<Affine2>; }
pub struct FrameMap { pub bone: String, pub affine: Affine2, pub along: f64, pub perp: f64, pub stretch: f64, pub depth_m: f64 }
pub fn frame_map(o: [f64;2], x: [f64;2], big_o: [f64;2], big_x: [f64;2], perp: f64, mirrored: bool, depth_m: f64) -> Option<FrameMap>;
/// Phép đồng dạng 2D bình phương tối thiểu (Umeyama, sửa phản xạ) từ `src` sang `dst`.
pub fn umeyama2(src: &[[f64; 2]], dst: &[[f64; 2]]) -> Option<Affine2>;
```

### 7.2 Biến dạng (`art/deform.rs`)

```rust
pub struct DrawingPose { pub frames: Vec<FrameMap>, pub mirrored: bool,
                         pub correctives: Vec<(usize, f64)>, pub width_scale: f64, pub perp_scale: f64 }
pub fn pose_drawing(d: &Drawing, choice: &RegionChoice, view: &ShotFrame, take: &Take,
                    prev: Option<&DrawingPose>) -> Result<DrawingPose, Issue>;
pub struct DeformedStroke { pub id: String, pub layer: String, pub role: StrokeRole,
    pub class: Option<String>, pub closed: bool,
    pub samples: Vec<[f64; 2]>, pub widths: Vec<f64>, pub rest_samples: Vec<[f64; 2]>,
    pub rigid: Vec<bool>, pub corner_samples: Vec<usize>, pub drawn: bool }
pub struct DeformedDrawing { pub vertices: Vec<[f64; 2]>, pub depths: Vec<f64>,
    pub landmarks: BTreeMap<String, [f64; 2]>, pub strokes: Vec<DeformedStroke>,
    pub area_ratio: Vec<f64>, pub visible: Vec<bool> }
pub fn deform(d: &Drawing, binding: &MeshBinding, pose: &DrawingPose) -> DeformedDrawing;
pub fn corrective_weight(c: &DrawingCorrective, theta: f64) -> f64;
```

- Tọa độ nghỉ sau hình bù: `ṽ = v + Σ_c k_c(θ) δ_c(v)` (δ theo `vertex:i` hoặc mốc; SPEC 477, hệ của vùng).
- LBS 2D: `v' = Σ_i w_i(v) A_i(ṽ)` (SPEC 462 với `B_i R_i⁻¹ = A_i`). Độ sâu đỉnh `z(v) = Σ_i w_i depth(origin_i)`.
- Nét: mẫu theo độ dài cung trên canvas, bước `= w_ref/2` (kẹp 4…256 mẫu/đoạn, Bézier bậc ba từ handle); mỗi mẫu gắn `(tam giác, trọng tâm)` một lần (`MeshBinding`), ảnh = tổ hợp trọng tâm của đỉnh đã biến dạng → nét đi CÙNG lưới tô (không lệch tô–nét). Bề rộng ra: `w' = w · s · (1 + k(θ)(widthScale − 1))` (không dùng định thức tam giác để bề rộng không phập phồng ở dải khớp). `rigid[k]` = mọi đỉnh tam giác của mẫu có trọng số lớn nhất ≥ 0,999.
- Mốc: gắn như mẫu nét; mốc là `origin/axis` của khung mà có trọng số 1 vào đúng khung đó thì lấy trực tiếp `O_i/X_i` (không qua tam giác) để không tích lũy sai số.
- Kiểm lật/gập (SPEC 464): với tam giác thấy được, `r = area'(t)/area(t) · m` (đổi dấu khi lật gương) → `r < 0` `MESH_FLIP`, `0 ≤ r < 0,1` `MESH_COLLAPSE`. Số đo `deform.minAreaRatio` (max của `−r` cũng ghi), `deform.flipped` (số tam giác).
- Chiều gập (lật pole, SPEC 723): với mỗi cặp khung liên tiếp tại khớp `J` (`x_i == o_j`): `σ_img = sign(cross(X_i − O_i, X_j − O_j))` khi `|sin| ≥ sin 20°`; `σ_draw = bendSign` hoặc `sign(cross(x_i − o_i, x_j − o_j))` khi `|sin| ≥ sin 10°`; lật gương nhân −1. Khác dấu trong khi `θ ≥ 20°` → `BEND_SIDE_MISMATCH`.

### 7.3 Raster (`studio_renderer::hybrid_art::raster`)

```rust
/// Warp mọi tam giác thấy-hoặc-lề của lưới: với mỗi điểm ảnh có tâm (x+0,5, y+0,5) trong tam
/// giác đích (hàm cạnh tính với cặp đỉnh theo thứ tự chỉ số tăng, quy tắc trên-trái → không nứt,
/// không phủ đôi trên cạnh chung), suy tọa độ canvas bằng nghịch đảo affine của tam giác, lấy mẫu
/// song tuyến tính trên texture premultiplied, ghép "over" vào `dst` theo thứ tự tam giác.
pub fn warp_mesh(dst: &mut SurfaceBuf, tex: &Pixmap, rest: &[[f64;2]], out: &[[f64;2]],
                 depth: &[f64], tris: &[[u32; 3]], mirrored: bool);
```

Không khử răng cưa ở cạnh tam giác: biên hình đến từ alpha của texture vì lưới luôn chừa lề trong suốt ("vẽ dư"). Texture: PNG giải mã một lần mỗi lần chạy, chuyển premultiplied trước khi lấy mẫu (SPEC 446, tránh quầng: điểm ảnh trong suốt có RGB trắng không loang). `SurfaceBuf` giữ RGBA premultiplied + độ sâu nội suy theo trọng tâm + độ phủ.

### 7.4 Nét (`stroke.rs`)

Đường bao bề rộng thay đổi: với mẫu `p_k`, pháp tuyến trung bình `n_k`, biên trái `p_k + n_k w_k/2`, phải `p_k − n_k w_k/2`, đầu tròn (8 đoạn), góc gắt (> 60°) hoặc `corner_samples` chèn cung tròn; nét kín: hai vòng ngược chiều, tô `Winding`. Tô bằng tiny-skia có khử răng cưa, màu `Style.inkColor`. Nét `inner` chỉ vẽ khi `class ∈ innerAllowed` (SPEC 444), còn lại `INNER_STROKE_SKIPPED`. `occlusion` luôn vẽ (biên che của tay gần đè lên tay xa nhờ thứ tự lớp, SPEC 440).

### 7.5 Ghép lớp (`compose.rs`)

```rust
pub const ART_RENDER_VERSION: &str = "studio-hybrid/art-render@1";
pub struct LayerSet { pub final_: bool, pub ink: bool, pub alpha: bool, pub regions: bool, pub depth: bool }
pub struct RenderOptions { pub width: u32, pub height: u32, pub purpose: RenderPurpose, pub layers: LayerSet }
pub struct RegionLegend { pub entries: Vec<LegendEntry> } // id 1.. theo (entity, region, surface) sắp xếp
pub struct RenderContext<'a> { pub lib: &'a Library, pub take: &'a Take, pub textures: &'a TextureCache,
                               pub bindings: &'a BTreeMap<Digest, MeshBinding>, pub legend: &'a RegionLegend }
pub struct FrameInput<'a> { pub frame: &'a ShotFrame, pub held: &'a BTreeMap<RegionKey, ShotFrame>,
                            pub choice: &'a FrameChoice, pub shot: &'a HybridShot }
pub struct FrameRender { pub final_rgba: Pixmap, pub ink: Option<Pixmap>, pub alpha: Vec<u8>,
                         pub ids: Vec<u16>, pub depth_mm: Vec<u16>, pub measures: FrameMeasures }
pub fn render_frame(ctx: &RenderContext, input: &FrameInput, opts: &RenderOptions) -> Result<FrameRender, Issue>;
pub fn render_frames(ctx: &RenderContext, inputs: &[FrameInput], opts: &RenderOptions, threads: usize)
    -> Result<Vec<FrameRender>, Issue>;  // std::thread::scope, chia khung cố định, gom theo chỉ số
```

Theo thứ tự `order_items` (6.4): gom các mục liên tiếp cùng `(entity, surface)` thành MỘT bề mặt (hợp mặt nạ cùng bề mặt, SPEC 440): warp mọi lớp `fill` (nhân lớp `mask` cùng bề mặt) → ghép "over" lên ảnh khung + bộ đệm phủ của diễn viên → điểm ảnh có độ phủ ≥ 0,5 ghi `ids = surface_id`, `depth = z`, cập nhật `nearest_depth/nearest_id` (độ sâu hình học nhỏ nhất đã phủ) → vẽ nét của các lớp đó lên ảnh khung và lớp `ink`, mặt nạ A8 của nét cũng ghi `ids`. Vùng `NEED_DRAWING`/`RIGHTS_EXCLUDED`: vẽ giữ chỗ (xương của vùng, nét gạch chéo magenta 2 px), `ids = 0xFFFF`. Bộ đệm phủ A8 riêng cho cặp (tay nắm, vật) trong khung nắm để kiểm `FINGER_ORDER`.

### 7.6 Phép kiểm trên hình cuối

| Phép | Cách đo (mỗi khung) | Ngưỡng | Số đo |
|---|---|---|---|
| Liền nét tại mối (`art::ink::measure_joins`) | đầu nét `e_a, e_b` sau biến dạng; `w = min(w_a, w_b)`; `gap = |e_a − e_b|`; tiếp tuyến ra ngoài `t_a, t_b` (hướng rời khỏi nét tại đầu, từ 2 mẫu cuối) → `dev = angle(t_a, −t_b)`; `jump = |w_a − w_b|/max(w_a, w_b)` | `gap > gapW·w` → `INK_GAP`; `dev > tangentDeg` (mối `smooth`) → `INK_TANGENT`; `jump > widthJump` → `INK_WIDTH_JUMP`; mối có `open` hợp lệ → chỉ `INK_OPEN_ALLOWED` (note) | `ink.gapW`, `ink.tangentDeg`, `ink.widthJump` |
| Gãy trong thân nét (`kinks`) | góc quay giữa hai đoạn mẫu liên tiếp `φ_out − φ_rest`, bỏ ±1 mẫu quanh góc nhọn | > `tangentDeg` → `INK_KINK` | `ink.kinkDeg` |
| Khớp lộ (`joint_crossings`) | khớp trong `J` (mốc là `axis` khung này và `origin` khung kia, kể cả chéo tranh cùng diễn viên); dải `R = 0,04·h`; trục chi = polyline `O_prev → J → X_next`; nét `outer/occlusion` hoặc `inner` không được phép cắt trục trong dải | cắt → `JOINT_SEAM`; nét kín (hoặc hở < w) có số quấn ≠ 0 quanh `J` và phong cách cấm `joint_ring` → `JOINT_RING` (thay `JOINT_SEAM` cho nét đó) | `joint.seams` |
| Lỗ alpha (`pixcheck::alpha_holes`) | trên bộ đệm phủ của từng diễn viên: tô loang từ biên ảnh qua điểm alpha < 0,5; phần còn lại là lỗ kín; thành phần 4-liên thông diện tích `∈ [max(4, π(0,5w)²), (0,05h)²]` có tâm trong dải khớp | → `ALPHA_HOLE` + ảnh cắt 64×64 | `joint.holePx` |
| Rung (`ink::boil`) | với mỗi nét, hai khung liền nhau cùng shot, cùng tranh, khác hình giữ: nhóm mẫu `rigid` theo khung trội, `umeyama2(prev, cur)` mỗi nhóm, phần dư pháp tuyến `|T(p_prev) − p_cur|·n` chia `w` | > `boilW` → `INK_BOIL`; loại khung đổi tranh, cú cắt, vùng lộ mới | `ink.boilW` |
| Lớp–độ sâu (`pixcheck::layer_conflicts`) | điểm ảnh có `top_depth − nearest_depth > δ = 0,02·H` với cặp `(top, nearest)` không được ràng buộc nào của khung cho phép | ≥ `max(16, (0,01h)²)` px/cặp → `LAYER_ORDER_DEPTH_CONFLICT`; luật shot trái độ sâu → `LAYER_RULE_OVERRIDES_DEPTH` (note) | `order.conflictPx` |
| Nhấp nháy lớp | thứ tự một cặp chồng nhau đổi ≥ 2 lần trong 6 khung | → `LAYER_ORDER_FLICKER` | |
| Ngón/lòng–vật | trong khung nắm: điểm ảnh lòng tay ở trên vật, hoặc vật ở trên ngón | > 0 → `FINGER_ORDER` | `grip.fingerViolationPx`, `grip.fingerFrontPx` |
| Điểm nắm trên hình (SPEC 479, 704) | `|landmark_grip(tay) − goalAt.px|` và `|landmark_socket(vật) − PropView.sockets[S].px|` | > `max(1, 0,003h)` → `IMAGE_ANCHOR_ERROR` | `grip.imagePx`, `prop.imagePx` |
| Lệch nhịp giữ hình | tay lấy mẫu ở `held_frame` của tay, vật ở của vật: `|grip(tay) − socket(vật)|` | > ngưỡng trên → `EXPOSURE_ANCHOR_ERROR`; `NOT_RUN` khi không có hai nhịp khác nhau trong khung nắm | `exposure.gripPx` |
| Lật/gập/giãn/chiều gập | 7.2 | 7.2 | `deform.*` |
| Viền sáng | trên ảnh ghép nền tối: điểm 0,05 < a < 0,95 có độ sáng > max(độ sáng điểm đặc lân cận, nền) + 0,08 | tỷ lệ > 0,002 → `ALPHA_FRINGE` | `sheet.fringeRatio` |
| Nét ở 25% | `min(w')·0,25` | < 0,5 px → `INK_TOO_THIN` (note) | `sheet.minInkPx` |

Mỗi phép: `Metric::from_samples` (max, p95, khung tệ nhất, ngưỡng thực áp dụng), `CheckResult`, rồi `report.set(name, status, detail, issues)` thay bản `NOT_RUN`. Ngưỡng nét lấy từ `Style.tolerances` (mặc định 0,5 / 15° / 0,25 / 0,5). Ngoại lệ đã duyệt (`Drawing.exceptions` có `check` trùng tên phép, `region` trùng, `range` chứa khung) hạ issue thành note và ghi ID ngoại lệ vào bằng chứng; phép không bao giờ bị tắt cả dự án (SPEC 713).

### 7.7 Đầu ra

Thư mục mặc định `cache/hybrid/render/<take>/<scene>/<shot|all>/<WxH>-<purpose>/`:

```
frame-0040/final.png       RGBA, alpha thẳng (tiny-skia demultiply), nền trong suốt
frame-0040/ink.png         chỉ nét
frame-0040/alpha.png       Gray8
frame-0040/regions.png     RGBA: R = id & 0xFF, G = id >> 8, B = 0, A = 255 nơi phủ (không khử răng cưa)
frame-0040/depth.png       Gray16, milimét độ sâu camera, 0 = nền, 65535 = quá xa
regions.json               chú giải ID → {entity, region, surface} (+ 65535 = giữ chỗ)
selection.json             FrameChoice từng khung (tranh@v, góc, lật, hình bù, khung giữ, lý do)
render.json                {schema: "studio-hybrid/render@1", take, takeDigest, scene, shots, size, purpose,
                            rendererVersion, inputsDigest, frames:[{frame, shot, files, needs}]}
report.json                báo cáo + metrics
sheet-light.png, sheet-dark.png    ô 50%; sheet-25.png ô 25% trên ca rô 8 px
evidence/<code>-<frame>-<entity>-<region>.png   ảnh cắt cho issue cần duyệt
requests/…                 như 6.5 khi có NEED_DRAWING
```

Không ghi số đo thời gian vào tệp (giữ trùng byte); `--timing` chỉ in ra stdout. PNG khung mã hóa `Compression::Fast` cố định; thu nhỏ sheet bằng lọc hộp số nguyên trên premultiplied.

### 7.8 CLI bước III

```
hybrid render --take <id@ver> [--scene <id>] [--shot <id>] [--range A:B | --frames a,b]
              [--size WxH (≤ 1920x1080, mặc định 960x540)] [--purpose preview|export]
              [--layers final,ink,alpha,regions,depth] [--no-sheet] [--out <dir>] [--timing]
```

Từ chối (thoát 2, không ghi tệp) khi báo cáo tĩnh có lỗi block — cùng luật với `export-landmarks`. Ngược lại dựng; thoát 2 nếu có lỗi block khi dựng (`NEED_DRAWING`, `IMAGE_ANCHOR_ERROR`, `EXPOSURE_ANCHOR_ERROR`, `BEND_SIDE_MISMATCH`, `RIGHTS_EXCLUDED`, `LAYER_ORDER_CYCLE`) nhưng VẪN ghi ảnh (có giữ chỗ) và phiếu; 0 nếu chỉ review/note. `--out` qua `ensure_work_path`. ID take/cảnh/shot qua `segment`.

### 7.9 Hiệu năng

- Bộ đệm theo khung 960×540: ảnh 2 MB, nét 2 MB, ID 1 MB, độ sâu + nearest 3 MB, phủ theo diễn viên 0,5 MB/người.
- Ước tính: ~18 vùng × ~25 k điểm ảnh warp/khung, ~200 nét/khung, mã hóa 1 PNG/khung ở `--layers final`. Đa luồng theo khung (`std::thread::available_parallelism`, tối đa 8), kết quả gom theo chỉ số → tất định.
- Đo bằng `tests/hybrid_render_perf.rs` (`#[ignore]`): T02 tall cảnh `elbow-3q`, 48 khung, 960×540, `--layers final --no-sheet`, cache lời giải ẤM; ghi tổng thời gian và p95/khung qua ≥ 30 lần chạy, cả `--release` và profile dev. Mục tiêu < 5 s. Kèm số "cache khung ấm" (7.10) riêng. Kết quả ghi vào `docs/nghiem-thu/M2-ket-qua.md`; chưa chạy thì `NOT_RUN`.

### 7.10 Cache

- Lời giải: `render`/`drawing-request` dùng `cache/hybrid/solve/<take>/<A>-<B>/solution.json` khi `inputsDigest` khớp (`read_solution`), không thì giải và ghi (đóng việc mở M1 "preview luôn giải lại").
- Khung: `frameKey = sha256(JSON chuẩn {rendererVersion, size, purpose, layers, shotFrame(s) dùng (hiện tại + giữ), choice (ghim + digest tranh, hình bù, lật), ràng buộc lớp của khung, legend digest})`; `cache/hybrid/render-cache/<k[0..2]>/<k>/{*.png, measures.json}`. Trúng cache thì chép tệp và đọc `measures.json`; phần vector (chọn, biến dạng, kiểm nét) luôn chạy lại.

### 7.11 Kế hoạch test bước III

| Test | Nơi | Khẳng định |
|---|---|---|
| `frame_map_hits_origin_and_axis_exactly`, `lbs_is_continuous_across_the_band`, `corrective_ramp_weights`, `perspective_perp_scale_uses_px_per_m`, `stretch_out_of_range_is_reported` | `art::affine/deform` | |
| `mirror_flips_orientation_and_flip_check_accounts_for_it` | `art::deform` | không `MESH_FLIP` giả khi lật hộp |
| `bend_side_mismatch_on_flipped_screen_bend` | `art::deform` | |
| `shared_edges_have_no_crack_or_double_coverage` | `hybrid_art::raster` | quad hai tam giác, texture đặc → mọi điểm trong alpha = 255 đúng một lần |
| `transparent_white_texels_do_not_halo` | `hybrid_art::raster` | `ALPHA_FRINGE` = 0 |
| `joins_measure_gap_tangent_width`, `open_allowed_join_is_note`, `kink_detected`, `seam_and_ring_detected`, `boil_zero_for_rigid_motion_and_flags_jitter` | `art::ink` | |
| `enclosed_hole_found_in_joint_band_not_outside`, `layer_conflict_counts_only_unsanctioned_pairs`, `finger_violation_counted` | `hybrid_art::pixcheck` | |
| `region_ids_are_stable_across_ranges` | `hybrid_art` | ID của một bề mặt không đổi khi đổi khoảng |
| `render_twice_identical_bytes` | `hybrid_art_cli.rs` | mọi tệp (trừ stdout `--timing`) trùng byte giữa hai thư mục `<pid>-…` |
| `render_out_paths_are_confined`, `render_refuses_static_blockers` | `hybrid_art_cli.rs` | |
| Ca T02/T03 (mục 8) | `hybrid_art_cli.rs` | cả hai tỷ lệ, cả hai máy |
| `hybrid_render_perf` | `tests/hybrid_render_perf.rs` (`#[ignore]`) | in số đo; khẳng định < 5 s chỉ khi chạy `--release` |

Để test nhanh: ca lỗi dựng ở 480×270 trên khung chọn (`--frames 0,12,20,28,34,40,47` cho T02; `0,35,36,40,47,48,60` cho T03); ca sạch đủ khung ở 960×540 một lần mỗi tỷ lệ.

## 8. Fixture T02/T03 và ca sai → mã kỳ vọng

Mọi ca chạy trên CẢ HAI tỷ lệ (tall/InkTall, chibi/Chibi) trừ khi ghi khác.

| Ca | Lệnh fixture | Cảnh / máy | Kỳ vọng |
|---|---|---|---|
| T02 sạch | `--case t02 --with-art` | `elbow-3q`, `elbow-side` | không block/review từ `DEFORMATION`, `JOINT_EXPOSURE`, `INK_CONTINUITY`, `LAYER_ORDER`, `VIEW_DOMAIN_COVERAGE`; tay áo đổi duỗi → gập sâu đúng một lần mỗi máy; tay trước mặt ở khung 24–32 (pixel tay ở trên mặt trong ID map); `IMAGE_ANCHOR`/`EXPOSURE_ANCHOR` `NOT_RUN` (không có tiếp xúc) |
| Nét hở chủ ý (ink) | T02 sạch, tall | cả hai | `INK_OPEN_ALLOWED` (note), KHÔNG `INK_GAP` cho mối `fold.open` |
| Hở không khai báo | `--variant undeclared-gap` | cả hai | `INK_GAP` (review) ở `validate` (hình nghỉ) và ở `render` |
| Chibi cùng hình học hở | T02 chibi (phong cách không cho hở) | | mối `fold` chibi vẽ kín, không note/không lỗi; test riêng dựng mối hở trên chibi → `INK_GAP` |
| Lật pole | `--variant pole-flip` | cả hai | `BEND_SIDE_MISMATCH` (block) ở các khung gập ≥ 20°; thoát 2; không phiếu tranh |
| Lỗ alpha | `--variant alpha-hole` | cả hai | `ART_ALPHA_HOLE` lúc nhập; `ALPHA_HOLE` khi dựng, `worstFrame` trong dải khuỷu, ảnh cắt |
| Viền vòng | `--variant joint-ring` | cả hai | `JOINT_RING` |
| Tóc đè nhầm tay | `--variant hair-over-hand` | `elbow-3q` | `LAYER_ORDER_DEPTH_CONFLICT` với cặp `(hair.front, sleeve.R/hand.R)` ở khung tay qua mặt |
| Khớp lộ | `--variant exposed-joint` | cả hai | `JOINT_SEAM` ở khuỷu; thêm `INK_GAP`/`INK_TANGENT` ở mối chéo tranh khi gập |
| Góc ngoài miền | `--variant back-camera` | `elbow-back` | `NEED_DRAWING(view)` mọi vùng; `drawing-request` ghi phiếu hợp lệ theo hợp đồng |
| T03 sạch | `--case t03 --with-art` | `handoff` s01 (trung cảnh) + s02 (cận tay, cắt sau 39) | `IMAGE_ANCHOR VALIDATED`, `grip.imagePx` max ≤ `max(1, 0,003h)`; `FINGER_ORDER` 0 vi phạm, `grip.fingerFrontPx > 0` trong [36,48); tay Lan đổi nắm → mở ở 48, Minh mở → nắm ở 36; `LAYER_ORDER VALIDATED`; ca M1 (`CUT_*`) giữ nguyên |
| Lệch nhịp giữ hình | `--variant exposure-mismatch` (Lan giữ 2 khung, hộp 1 khung) | s01/s02 | `EXPOSURE_ANCHOR_ERROR` ở khung lẻ khi hộp di chuyển; cùng nhịp 2/2 → `EXPOSURE_ANCHOR VALIDATED` |
| Hình bù dời mốc nắm | `--variant grip-corrective` | | `IMAGE_ANCHOR_ERROR` |
| T03 3/4 | `--variant three-quarter` | `handoff-3q` | Lan chọn tranh `q`; Minh `NEED_DRAWING(view)` + phiếu (lưng trái 3/4) |
| Quyền chưa rõ | `--variant rights-unknown` | | `render --purpose preview`: `RIGHTS_UNKNOWN` (review); `--purpose export`: `RIGHTS_EXCLUDED` (block), vùng giữ chỗ |
| Xuất tranh thử | T03 sạch, `--purpose export` | | `RIGHTS_EXCLUDED` + `NOT_APPROVED` vì tài sản `draft` — đúng: tranh chưa duyệt mỹ thuật không được xuất |

## 9. Thứ tự triển khai, cổng và tài liệu

**Bước I (E02).** Model (3.x), mã lỗi + `check_of` + `constants.ts`, `art::{svg, png, mesh, artset, draft}`, `fixture::{art, scenes::t02}`, `hybrid_art::{testart, encode}`, `validate_drawing` mở rộng, `ART_OBJECTS`, CLI `import-drawing`, `fixture --with-art`, `validate --purpose`. Kết thúc: test 5.11 xanh, `pnpm --filter desktop typecheck` (binding mới), `tools/smoke/run.sh` ĐẠT.

**Bước II (E06).** `projection::prop_view_angles/px_per_m_at`, `art::{select, order, request}`, `contract::from_request`, CLI `drawing-request`, cache lời giải dùng chung. Kết thúc: test 6.8 xanh.

**Bước III (E07).** `art::{affine, deform, ink, check}`, `hybrid_art::{raster, stroke, compose, pixcheck, sheet}`, CLI `render`, cache khung, ca mục 8, đo hiệu năng, `docs/nghiem-thu/M2-ket-qua.md`.

Lệnh kiểm cuối mỗi bước: `export PATH="$HOME/.cargo/bin:$PATH"; cargo test --workspace --features studio-core/schema` (không warning mới), `pnpm --filter desktop typecheck`, `bash tools/smoke/run.sh`. Test v5 của renderer phải giữ nguyên kết quả (không sửa `ink.rs`, `pen.rs`, `draw.rs`, `canvas.rs`, `solid.rs`, phần v5 của `lib.rs`).

`M2-ket-qua.md` có bảng cổng như M1: T02/T03 trên hình cuối hai máy hai tỷ lệ (PASS/FAIL theo số đo máy), ca sai → mã, số đo max/p95/khung tệ nhất mỗi phép, hiệu năng; các mục **NOT_RUN** bắt buộc ghi rõ: duyệt mỹ thuật bởi họa sĩ, ba người xem mù "nhận ra người, tư thế, chuyển chủ hộp khi tắt tiếng", tệp xuất thật từ Krita/Inkscape (máy không có), Blender, Windows/Resolve, rustfmt/clippy. ARAP: không làm; ghi số đo biến dạng còn lại (`deform.minAreaRatio`, `deform.stretch`) sau hình bù để quyết định nhánh sau (lộ trình M2.3).

## 10. Rủi ro và giảm thiểu

| # | Rủi ro | Giảm thiểu |
|---|---|---|
| R1 | Tranh thử sinh bằng mã trông "đúng" với máy nhưng không chứng minh chất lượng mỹ thuật | ghi rõ "tranh thử do dự án sở hữu, chưa duyệt mỹ thuật"; `approval: draft`; xuất bị chặn (`RIGHTS_EXCLUDED/NOT_APPROVED`); cổng mỹ thuật NOT_RUN |
| R2 | SVG thật từ Inkscape/Krita có `transform`, `style`, lệnh tương đối → bị từ chối | thông báo nêu đúng phần tử/lệnh; tài liệu bước chuẩn hóa (lưu Plain SVG, chuyển path tuyệt đối, bỏ transform) và để công cụ chuẩn hóa cho mốc sau; chưa kiểm với tệp thật (NOT_RUN) |
| R3 | Góc nhìn trong hệ vai thay đổi mạnh khi tay giơ (pitch lớn), có thể rơi ngoài miền ở T02 sạch | miền tay rộng pitch ±75°; test in min/max yaw/pitch của hệ tay cho T02; nếu vẫn ngoài miền, chỉnh đường đích IK của fixture (không nới bộ chọn) và ghi lại |
| R4 | LBS gập sâu làm tam giác phía trong lật dù đúng | tranh gập sâu vẽ sẵn ở 125° (`correctiveOf deep_flex`), dải trộn 0,15 chiều dài đoạn; chỉ kiểm tam giác thấy được; nếu còn lật ở ca sạch → điều chỉnh dải hoặc miền tư thế, ghi số đo; ARAP để nhánh sau |
| R5 | Nứt/phủ đôi ở cạnh tam giác khi warp | quy tắc trên-trái với hàm cạnh tính theo cặp đỉnh có thứ tự chỉ số; test riêng |
| R6 | Đổi thêm phép kiểm vào `DEFERRED` làm vỡ test M1 so danh sách phép kiểm/`constants.ts` | cập nhật test có chủ đích cùng commit; `constants.ts` sinh lại |
| R7 | Thời gian test tăng (sinh tranh + nhập + dựng cho nhiều biến thể) | ca lỗi ở 480×270 với khung chọn; sinh bộ tranh một lần mỗi tỷ lệ mỗi binary test (`OnceLock`, thư mục `<pid>`); dựng đa luồng |
| R8 | Hiệu năng < 5 s chỉ đạt ở `--release` | đo cả hai profile, ghi rõ; `studio-renderer` đã `opt-level = 2` ở dev; phần nặng (warp, nét, mã hóa) nằm trong renderer |
| R9 | Hai lệnh ghi manifest cùng lúc (`import-drawing`) | v1 một người ghi; manifest ghi nguyên tử; khóa tiến trình thuộc M3 (ghi chú) |
| R10 | Luật shot có chủ ý trái độ sâu bị coi là lỗi | luật shot được miễn `LAYER_ORDER_DEPTH_CONFLICT`, chỉ ghi `LAYER_RULE_OVERRIDES_DEPTH` (note); lỗi "tóc đè nhầm tay" đến từ dữ liệu tranh (độ lệch độ sâu) nên vẫn bị bắt |
| R11 | `BEND_SIDE_MISMATCH` báo giả khi khớp gần duỗi hoặc mặt phẳng gập song song tia nhìn | chỉ xét khi gập ≥ 20° và `|sin|` trên ảnh ≥ sin 20° |
| R12 | Lỗ hợp lệ (tay chống nạnh tạo khoảng kín) bị báo `ALPHA_HOLE` | giới hạn diện tích ≤ (0,05h)² và tâm trong dải khớp |
| R13 | Trường mới trong `Drawing/Style/Asset` làm đổi digest dữ liệu đã ghim | mọi trường mới `skip_serializing_if`; test `new_optional_fields_keep_old_digests` |
| R14 | `PoseDomain` v1 chỉ đo được góc gập khớp giữa chi; vai/cổ tay chưa có | `POSE_JOINT_UNSUPPORTED` (review) thay vì im lặng; ghi phạm vi trong M2-ket-qua |
| R15 | Giữ hình (`ExposureRule`) theo lớp chỉ hỗ trợ mức vùng/diễn viên | ID lớp quy về vùng chứa nó, ghi trong doc; ca lệch nhịp T03 dùng mức diễn viên |
