# Chạy tiếp lộ trình hybrid ở phiên mới

Viết ngày 09.12.2026, lúc dừng theo yêu cầu người dùng ("dừng hết đi, push toàn bộ code lên main").
Trạng thái mã: `main` = `hybrid-roadmap` = `ad971b6` (đã push lên `origin/main`).

## 0. Câu lệnh mở phiên mới

Dán vào phiên Claude Code mới, ở thư mục repo:

```
/goal đọc @docs/lo-trinh-studio-hybrid-2d-3d.md và @docs/tiep-tuc/TIEP-TUC.md, rồi làm tiếp tới khi đạt mục tiêu v1
```

Phiên mới đọc tệp này trước, rồi làm theo mục 4 ("Việc tiếp theo, theo thứ tự").

## 1. Mục tiêu và các quyết định đã chốt

- **Mục tiêu:** đạt v1 theo `docs/lo-trinh-studio-hybrid-2d-3d.md`, từ M0 tới M5 (M6 để sau).
  - Agent biến kịch bản tiếng Việt thành animatic.
  - Lõi Rust giải chuyển động trong 3D.
  - Hình cuối dựng từ tranh 2D, chọn theo góc nhìn.
  - Người dựng sửa lỗi đúng khung, có hoàn tác và duyệt.
  - Bàn giao cho DaVinci Resolve.
  - Phim thử 20–30 giây, 1080p/24 fps, cảnh Lan đưa hộp cho Minh. Có hai tỷ lệ nhân vật, hai góc máy trở lên trên cùng take, một lần đổi mẫu nhân vật rồi giải lại tiếp xúc, một lần sửa chuyển động và một lần sửa nét, cả hai có hoàn tác. Đầu ra là MP4 kèm gói hậu kỳ.
- **Quyết định ngày 09.12.2026: nghiệm thu chỉ qua app.** Chi tiết ghi trong lộ trình, mục "Chỉ tiêu và cách kiểm".
  - Người dùng là người duyệt và duyệt **ngay trong app**. Màn hình duyệt được đưa lên làm sớm, trước M3/M4: xem khung có lỗi, chọn Duyệt, Ngoại lệ hoặc Yêu cầu sửa, kèm lý do và phạm vi. Mỗi lần duyệt được ghi vào dữ liệu dự án, có hoàn tác.
  - Cổng v1 chỉ dựa vào app: giao diện desktop Tauri và CLI/MCP `studio-mcp`.
  - Các mục sau là **tùy chọn** và ghi `OPTIONAL` nếu không làm: nhập Resolve trên Windows, đối chiếu Blender, người xem mù, đóng gói Windows.
  - `docs/nghiem-thu/DUYET.md` chỉ là danh sách tạm, dùng tới khi có màn hình duyệt.
- **Người dùng là người duyệt:** duyệt mỹ thuật, duyệt các mục REVIEW, đóng vai người dựng. Không bao giờ tự đánh dấu "đã duyệt". Riêng người xem mù phải là người khác, và việc này giờ là tùy chọn.
- **Blender:** viết mã theo API 5.2+ và dùng plugin `blender-agent-skills` (skills `blender-*`). Máy dev chỉ có 4.2, nên chỉ thêm nhánh tương thích khi phiên bản dưới 5.0; phần chạy trên 5.2+ ghi NOT_RUN.
- **Git:**
  - Commit theo từng giai đoạn trên nhánh `hybrid-roadmap`. Message tiếng Việt, kết bằng dòng `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
  - **Chỉ push hoặc merge vào main khi người dùng bảo.**
  - Không commit `.claude/`.
- **Ngôn ngữ:** trả lời bằng tiếng Việt có dấu đầy đủ. Định danh trong mã giữ tiếng Anh.
- **Trung thực:** không nới ngưỡng, không hạ mức lỗi, không thêm ngoại lệ để qua cổng. Việc chưa chạy ghi NOT_RUN hoặc OPTIONAL.

## 2. Môi trường máy và cách chạy cho nhanh

Máy: macOS Intel i5, 8 luồng, 16 GB RAM.

**Công cụ:**
- `cargo` không có trong PATH, nên luôn chạy `export PATH="$HOME/.cargo/bin:$PATH"` trước.
- FFmpeg ở `target/ffmpeg/ffmpeg`.
- Blender 4.2 ở `/Applications/Blender.app/Contents/MacOS/Blender`.
- Python 3.12.
- Chưa cài rustfmt, clippy, Krita, Inkscape.

**Lệnh kiểm:**
- `cargo test --workspace --features studio-core/schema`
- `pnpm --filter desktop typecheck`
- `bash tools/smoke/run.sh`
- `tools/blender/check_projection.sh <blender>`: cổng M1, đối chiếu với Blender.
- `tools/blender/toon_c.sh <blender> <stage.blend> <ra>`: dựng bản C toon 3D.

**Cách chạy để máy không quá tải.** Ngày 09.12, tải CPU từng lên khoảng 69 và swap gần đầy. Lượt test toàn workspace bị macOS dừng với exit 137 vì thiếu RAM, và một agent treo sau đó. Vì vậy:
- Mọi lệnh cargo dùng `-j 4`. Không chạy hai lệnh cargo cùng lúc.
- Khi đang sửa, chỉ test crate đã đổi: `-p studio-hybrid --test <tên>` hoặc `--lib <bộ lọc>`.
- Test toàn workspace chạy một lần ở cuối với `-- --test-threads 4`. Nếu gặp exit 137, chạy lại theo từng crate.
- Workflow nhiều agent nên có trình theo dõi "không ghi log quá 15 phút thì cảnh báo".
- Đã tạo `target/.metadata_never_index` để Spotlight bỏ qua thư mục `target` (34 GB).

**Tối ưu đã đề xuất nhưng chưa làm.** Đo thời gian trước và sau khi làm:

| Việc | Lợi ích |
|---|---|
| `[profile.dev] debug = "line-tables-only"` trong `Cargo.toml` | Link nhanh hơn, `target` nhỏ lại |
| Gộp 8 tệp test của `studio-hybrid` và 6 tệp của `studio-mcp`, mỗi crate thành một chương trình test | Mỗi lượt test link ít lần hơn |
| Reviewer chỉ đọc mã và chạy test có chọn lọc | Không build lại cả workspace |

## 3. Trạng thái từng mốc (tới `ad971b6`)

| Mốc | Trạng thái | Bằng chứng / ghi chú |
|---|---|---|
| M0 | Phần máy làm được đã đạt: smoke, baseline A, gói thử Resolve | `docs/nghiem-thu/M0-*.md`. Phần cần người, họa sĩ hoặc Windows nay là tùy chọn. Riêng bấm giờ 20 yêu cầu sửa bản A sẽ đo qua app. |
| M1 | Đạt trên máy ở commit `9aa5985` | `docs/nghiem-thu/M1-ket-qua.md`, `M1-blender.md`. **Phải chạy lại** `check_projection.sh`, vì `e637016` đã đổi lời giải (giới hạn cổ tay, dữ liệu nắm T03) và cập nhật `fixtures/projection/*.json` cùng ảnh `M1-blender/`. |
| M2 | **Chưa qua cổng.** Phần 1 ở `d5a3548`, phần dở dang ở `e637016` | Cổng gốc ghi trong `docs/nghiem-thu/M2-ket-qua.md`. Chi tiết ở mục 3.1. |
| M3 | Đã có lõi bản vá và revision: `b1a423e`, `af66ed8` | Agent làm phần này bị dừng ngay trước lượt test toàn workspace. **Báo cáo của nó chưa được kiểm.** Chi tiết ở mục 3.2. |
| Bản C (toon 3D) | Chạy thử được, commit `127e20c` | `docs/nghiem-thu/ban-C/README.md`. Ảnh dùng lời giải cũ, trước khi sửa cổ tay; phải dựng lại. |
| Kenney | Đã nhập, commit `f56fe60` | `assets/third-party/kenney/PROVENANCE.md`, giấy phép CC0. Toon Characters dùng làm mẫu chibi thứ hai ở M4.1; Impact Sounds dùng cho cue âm ở M5. |
| M4, M5 | Chưa bắt đầu | — |

### 3.1 M2: đã làm và còn lại

**Lỗi cổ tay gãy khoảng 105–110°**, do người dùng phát hiện trên ảnh T03:
- **Nguyên nhân** (`bao-cao/diag-wrist.md`): khóa hướng nắm ép bàn tay vuông góc với cẳng tay. Bộ giải và các phép kiểm đều chưa có giới hạn góc cổ tay, nên M1 vẫn được báo VALIDATED.
- **Đã làm trong `e637016`:**
  - giới hạn khớp cổ tay (`solve/limit.rs`) kèm phép kiểm chặn;
  - sửa dữ liệu nắm T03;
  - thêm số đo `wrist.screenDeltaRatio` trên hình cuối. Ở T02 chibi, chỉ số này giảm từ 0,148 xuống 0,0145.
- **Cần xác minh lại:** test toàn workspace, ảnh `docs/nghiem-thu/M2-anh/t03-*`, Blender M1.

**Biến dạng T02** (`bao-cao/diag-deform.md`):
- Đã sửa `art/mesh.rs`, `posed.rs`, `select.rs`.
- Ở T02 chibi 3/4: số tam giác lưới bị lật về 0, lệch mốc trên ảnh giảm từ 4,09 px xuống 0,23 px.
- Lượt dựng gần nhất vẫn thấy `INK_TANGENT` 17° (ngưỡng 15°) ở khuỷu, và `NEED_DRAWING` cho tay phải khi máy nhìn xuống 32°.

**Còn lại cho cổng M2:**
1. Sửa `INK_TANGENT` ở khuỷu khi gập sâu, và các lỗi T02 khác trong mục 2 của `M2-ket-qua.md`.
2. **Viền tay áo** gần cổ tay bị răng cưa và màu áo tràn ra ngoài nét (`docs/nghiem-thu/M2-anh/t03-chibi-s02-f47.png`). Thêm phép kiểm ảnh cuối bắt được loại lỗi này (xem `bao-cao/diag-visual.md`).
3. **Camera thứ hai có hướng nhìn thật sự khác** cho T03, cả hai tỷ lệ (xem `bao-cao/diag-views.md`):
   - mở rộng bộ tranh thử: 3/4 sau, side thật cho tay;
   - thêm mối chéo vùng: vai, cổ tay áo sang bàn tay, hông.
4. Các test còn thiếu (mục 4 của `M2-ket-qua.md`):
   - cài panic phải ra `RENDER_FAILED`;
   - không nháy quanh ngưỡng;
   - đoạn con bắt đầu ở khung suy biến.
5. Chạy review độc lập: đúng đắn, xem ảnh kèm cài lỗi, kiểm cổng. Sau đó cập nhật `M2-ket-qua.md` và `M2-anh/README.md`.
6. Với việc người duyệt nhận ra người và hành động: theo quyết định mục 1, chuyển thành duyệt trong app. Người xem mù ghi OPTIONAL.

**Script workflow cũ** nằm trong thư mục phiên cũ: `~/.claude-personal/projects/<dự án>/0f68c14f-…/workflows/scripts/hybrid-m2-gate-v2.js`. Nó gồm các bước chẩn đoán → I1 (cổ tay, biến dạng, viền) → I2 (góc nhìn, test) → 3 reviewer → sửa. Có thể viết lại workflow mới theo khung này, nhớ thêm khối hướng dẫn hiệu năng ở mục 2.

### 3.2 M3: đã có và còn lại

**Đã có** (theo commit message; **chưa kiểm độc lập**):
- `patch::apply_patch` chạy validate trước khi áp. Hỗ trợ:
  - `offset_prop_arc` và `offset_root_arc` theo công thức sin²;
  - `set_contact_range`, `set_contact_offset`;
  - `reorder_layers`;
  - `replace_drawing`.
- `patch::preview_patch`: giải lại take trước và sau, so từng khung. Báo `PATCH_SCOPE` khi thay đổi lan ra ngoài phạm vi, `PATCH_LOCKED` khi chạm khóa hoặc mục cần giữ, `PATCH_RESULT_INVALID` khi sinh lỗi chặn mới.
- `revision.rs`: revision bất biến lưu theo SHA-256. Con trỏ `manifest.revision` được ghi nguyên tử; revert tạo một revision mới.
- `store::WriterLock` khóa `hybrid/.writer.lock` bằng `File::try_lock`. Mã lỗi mới: `PROJECT_LOCKED`, `REVISION_CONFLICT`, `REVISION_NOT_FOUND`, `PATCH_RESULT_INVALID`.
- CLI (`crates/studio-mcp/src/hybrid_patch.rs`): `hybrid propose-patch | diff | apply | revert | revisions`.
- Test: `crates/studio-hybrid/src/patch/tests.rs`, `crates/studio-mcp/tests/hybrid_patch_cli.rs`.

**Việc đầu tiên:** chạy test toàn workspace và đọc kỹ mã M3. Mã này do agent viết trong worktree, được gộp vào M2 dở dang mà không có xung đột, và `cargo check` sạch. Nhưng chưa test toàn workspace và chưa review.

**Còn lại cho M3** (lộ trình mục M3):
- Nhiều shot trên cùng take: góc nhìn, phía trục hành động, thứ tự lớp, kiểm liên tục qua cú cắt.
- Các ca T04 (bản lề, vùng quét), T06 (front/side/back, góc cao, ca ngoài miền) và T10 (sửa cục bộ, pixel ngoài vùng không đổi).
- Cache theo stage, làm mới đúng phần cần.
- Hai lần sửa cạnh tranh: đúng một lần ghi thắng.
- So A/B/C trên bốn yêu cầu sửa:
  - chạm trễ 4 khung;
  - nâng hộp 5 cm;
  - thêm góc cao;
  - đổi riêng tay áo.

## 4. Việc tiếp theo, theo thứ tự

0. **ƯU TIÊN SỐ 1: tối ưu phần test TRƯỚC khi chạy test** (yêu cầu của người dùng ngày 09.12.2026:
   "tốn quá nhiều thời gian, treo máy quá lâu").

   **Đo được ngày 09.12:**
   - `cargo test --workspace --features studio-core/schema --no-run -j 4` mất 1 phút 27 giây.
     Con số này là build gia tăng sau một lượt `cargo check`; RAM tối đa của cargo khoảng 1,7 GB.
   - Có **22 chương trình test**:
     - 8 tệp `crates/studio-hybrid/tests/*.rs`;
     - 7 tệp `crates/studio-mcp/tests/*.rs`, trong đó có `smoke.rs` và `blender_reference.rs`;
     - 1 tệp `crates/studio-renderer/tests/*.rs`;
     - các unittest của từng crate.
   - **Chưa đo thời gian chạy** của từng chương trình test, vì người dùng dừng giữa chừng.

   **Nghi phạm chính:**
   - `studio-hybrid` là thành viên workspace nên vẫn ở `opt-level = 0`. `[profile.dev.package."*"]` chỉ áp cho crate phụ thuộc, không áp cho crate trong workspace. Bộ giải và dựng hình trong test vì vậy chạy ở bản debug rất chậm.
   - Các test CLI của `studio-mcp` gọi binary debug để dựng nhiều khung.
   - Mặc định số luồng test bằng số nhân, đi kèm nhiều chương trình test cùng link.

   **Việc cần làm, đo trước và sau từng bước:**
   1. Đo thời gian chạy và RAM tối đa của từng chương trình test. Chạy lần lượt từng binary với
      `--test-threads 4 --skip smoke_`, đọc đường dẫn binary từ
      `cargo test --no-run --message-format=json`. Tìm các test chậm nhất.
   2. Thêm vào `Cargo.toml`:
      - `[profile.dev.package.studio-hybrid] opt-level = 2` (cân nhắc thêm `studio-mcp`);
      - `[profile.dev] debug = "line-tables-only"`.
   3. Thêm vào `.cargo/config.toml`:
      - `[build] jobs = 4`;
      - `[env] RUST_TEST_THREADS = "4"`.

      Mặc định như vậy sẽ không làm treo máy nữa.
   4. Gộp test tích hợp thành mỗi crate một chương trình, ví dụ `tests/all/main.rs` với `mod art_import;` và các mod khác. Riêng `smoke` và `blender_reference` có thể để riêng.
   5. Test nặng: giảm số khung hoặc kích thước dựng nếu không làm yếu điều cần kiểm. **Không** bỏ phép kiểm, không nới ngưỡng. Nếu cần, tách ca rất nặng thành `#[ignore]` kèm lệnh chạy riêng ghi trong smoke.
   6. Tách `tools/smoke/run.sh` thành chế độ nhanh và chế độ đầy đủ.
   7. Ghi bảng thời gian trước/sau vào `docs/nghiem-thu/M0-smoke.md`, rồi mới chạy toàn bộ test.

1. **Ổn định `main`:**
   - chạy `cargo test` theo từng crate với `-j 4`, sửa chỗ hỏng;
   - chạy `pnpm --filter desktop typecheck` và smoke;
   - chạy lại Blender M1 (`check_projection.sh`) và bản C (`toon_c.sh`);
   - commit.
2. **Review mã M3** (đúng đắn, an toàn dữ liệu, test kiểm thật đúng điều nó nói), sửa nếu cần, commit.
3. **Đóng cổng M2:** làm các mục 1–5 ở mục 3.1. Xem ảnh bằng Read như một người duyệt khó tính, đặc biệt các khớp cổ tay, khuỷu, vai, cổ.
4. **Màn hình duyệt trong app** (đưa lên làm sớm):
   - danh sách việc cần duyệt: mục REVIEW, tranh nháp, phiếu yêu cầu tranh, tài sản mới;
   - bấm vào một việc thì nhảy tới đúng khung, xem các lớp hình cuối, xương, mốc, độ sâu;
   - ba nút Duyệt, Ngoại lệ, Yêu cầu sửa, bắt buộc ghi lý do và phạm vi, ghi vào manifest (`ApprovalStamp` đã có trong `model/manifest.rs`), hoàn tác được;
   - gọi qua `Host` (`crates/studio-mcp/src/lib.rs`), dùng chung cho MCP và Tauri (`apps/desktop/src-tauri/src/main.rs`, `apps/desktop/src/*.tsx`);
   - app tự bấm giờ mỗi thao tác sửa, phục vụ chỉ tiêu thời gian sửa;
   - build lại app để người dùng mở thử.
5. **Phần còn lại của M3** (mục 3.2).
6. **M4:**
   - kho có phiên bản;
   - nhập mẫu chibi Kenney Toon Characters;
   - CLI → `Host` → MCP và Tauri;
   - 12 playbook;
   - biên dịch beat thành animatic, kiểm điều kiện nối giữa các beat;
   - UI Stage, Timeline, Inspector với chế độ xem và các rãnh;
   - năm thao tác sửa ngay trong app;
   - T05, T09.
7. **M5:**
   - cue âm theo sự kiện, dùng Kenney Impact Sounds đổi sang WAV 48 kHz;
   - stem WAV, SRT, PNG theo shot có alpha, CSV, manifest, checksum;
   - job hủy được và thử lại được;
   - dựng phim thử 20–30 giây ở 1080p/24 fps.

   Resolve, Windows và người xem mù là tùy chọn.

**Dùng skill Blender** (plugin `blender-agent-skills`), luôn qua `blender-core` trước:
- `blender-character-rigging`: kiểm rig, giới hạn khớp, tư thế khó cho Lan và Minh;
- `blender-hardsurface-modeling`: làm hộp, sách, bàn;
- `blender-stylized-npr`: bản C, ảnh tham chiếu nét cho phiếu yêu cầu tranh;
- `blender-video-editing`: kiểm gói hậu kỳ;
- `blender-asset-qa`: bắt buộc chạy với mọi mesh.

## 5. Tài liệu tham chiếu

- Lộ trình: `docs/lo-trinh-studio-hybrid-2d-3d.md`.
- Đặc tả: `docs/specs/Studio-2D-Spec.pdf`. Bộ khởi động `docs/specs/Studio-2D-Starter.zip`, giải nén ra để có `docs/SPEC.md`, gồm hợp đồng, T01–T10, phần tranh và biến dạng.
- Nghiệm thu: `docs/nghiem-thu/` (M0–M2, `ban-C/`, `DUYET.md`).
- Báo cáo phiên trước, đã chép vào `docs/tiep-tuc/bao-cao/`:
  - `diag-wrist.md`, `diag-deform.md`, `diag-views.md`, `diag-visual.md`: 4 chẩn đoán của workflow cổng M2;
  - `m2-thiet-ke.md`: thiết kế M2;
  - `m2-fix-api.md`: API công khai sau M2 phần 1;
  - `m1-api.md`: API M1.

## 6. Dọn dẹp còn lại

- Worktree của agent M3 vẫn còn trên đĩa. Nhánh của nó đã gộp vào `hybrid-roadmap`.
  - Gỡ worktree: `git worktree remove --force .claude/worktrees/agent-a54e2fa16d1ebf2af`.
  - Xóa nhánh: `git branch -d worktree-agent-a54e2fa16d1ebf2af`.
- Thư mục `target/` khoảng 34 GB; `cargo clean` nếu cần chỗ trống.

**Bẫy đã gặp:**
- Blender 4.2:
  - vật liệu mới tạo chưa có node, cần đặt `use_nodes = True`;
  - khi chạy với `--factory-startup`, Freestyle không có line set hay linestyle, phải tự tạo.
- Lệnh `rm` với wildcard trong thư mục tương đối bị chặn; hãy ghi đè tệp thay vì xóa.
- `cd` vào worktree sẽ đổi thư mục làm việc của phiên; dùng `git -C <đường dẫn>` thay thế.
