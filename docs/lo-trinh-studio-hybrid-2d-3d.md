# Lộ trình triển khai 2D Animation Studio

## Mục tiêu cuối

Bàn giao một studio chạy cục bộ cho nhóm nhỏ. Agent chuyển kịch bản tiếng Việt thành animatic, chọn tài sản và đề xuất động tác, góc máy hoặc bản vá. Engine Rust kiểm và giải chuyển động trong không gian 3D, còn hình cuối lấy từ tranh 2D theo góc đã duyệt. Người dựng xem lỗi tại đúng khung, sửa trên timeline, duyệt bản dựng và bàn giao sang DaVinci Resolve Free trên Windows.

**Nghiệm thu v1 bằng phim thử 20–30 giây ở 1080p/24 fps.** Kịch bản gồm Lan định đưa hộp, Minh đặt sách xuống, hai người trao hộp và phản ứng. Dùng hai nhân vật khác tỷ lệ, ít nhất hai góc máy trên cùng take trao hộp, một lần đổi mẫu cần giải lại tiếp xúc, một sửa động tác và một sửa nét có hoàn tác. Xuất MP4 xem nhanh và gói hậu kỳ. Các cảnh dây, nhóm và thể thao có mốc nghiệm thu riêng sau v1.

Thứ tự đầu tư là **trao hộp đúng hình học → tay áo và bàn tay liền nét qua hai góc → sửa có phạm vi → phim thử chạy qua agent và UI**. Các mốc tuần dưới đây là dự toán nguyên mẫu cho một kỹ sư có người hỗ trợ vẽ và duyệt hình. Đo lại sau tuần đầu. [Đặc tả mới, tr. 35–39](specs/Studio-2D-Spec.pdf)

## Hiện trạng và khoảng cách tới mục tiêu

| Đã có trong repo | Phần cần xây |
| --- | --- |
| `Studio` có Scene Graph v5, lệnh có undo/redo, JSON cục bộ và autosave. Kiểu TypeScript sinh từ Rust. | Thời gian nguyên, dữ liệu take/shot, phiên bản tài sản, bản vá có khóa và lịch sử duyệt bền qua lần mở lại. [Core](../crates/studio-core/src/studio.rs) |
| Động tác thủ tục và IK hai đoạn dùng tọa độ 2D. Hàm `ik2` kẹp đích vào tầm với. Tương tác trong renderer chỉnh pose theo vị trí bạn diễn, có trường hợp chủ động kéo dài tay. | Lõi 3D báo sai số và vô nghiệm, khóa chân theo hệ mặt đỡ, tiếp xúc theo socket và một nguồn điều khiển đạo cụ. [Actions](../crates/studio-core/src/actions.rs) · [IK](../crates/studio-core/src/math.rs#L45) · [Tương tác](../crates/studio-renderer/src/lib.rs#L138) |
| Renderer tiny-skia có nét Bézier, phong cách vẽ tay, nhịp giữ hình và hợp đường bao của khối thủ tục có chiều sâu cục bộ. Camera hiện tại điều chỉnh pan, zoom và roll trên mặt phẳng. | Camera chiếu cùng một take 3D, chọn tranh 2D theo miền góc và tư thế, sửa hình bù, xử lý ngón che hộp và xuất lớp chẩn đoán. [Renderer](../crates/studio-renderer/src/lib.rs#L64) · [Ink](../crates/studio-renderer/src/ink.rs#L119) |
| Tauri, Agent CLI và MCP dùng chung Rust `Host`. Có timeline, tay nắm IK, contact sheet, linter bố cục, phân tích bảng màu và tách nền đơn giản. | Nhập tranh có lớp, mốc và quyền. So lỗi theo khung, duyệt take, xem diff trước/sau và cho agent đề xuất bằng hợp đồng có kiểm. [Host](../crates/studio-mcp/src/lib.rs) · [Stage](../apps/desktop/src/Stage.tsx) · [Vision](../crates/studio-vision/src/lib.rs) |
| FFmpeg xuất MP4 H.264/AAC. Trộn âm 48 kHz và nhập giọng từ tệp. Lệnh sinh giọng tích hợp gọi `say` trên macOS. | Stem lời/nhạc/hiệu ứng, âm theo sự kiện, SRT, PNG theo shot, manifest và kiểm nhập thực tế trên Windows. Windows dùng WAV nhập với luồng `add_voiceover` sẵn có. [Exporter](../crates/studio-exporter/src/lib.rs) · [Voiceover](../crates/studio-mcp/src/lib.rs#L76) |

**Baseline kiểm ngày 08.12.2026 trên macOS.** Rust workspace có 96 test đạt và 1 test FFmpeg mặc định được bỏ qua. Typecheck và build frontend đạt. Smoke test MCP stdio qua binary mới build liệt kê 35 tool và gọi thành công thao tác nhập WAV, chụp PNG và xuất MP4 H.264/AAC 48 kHz. Bộ Python trong ZIP chạy đạt 14 test bằng Python 3.12. Hai report tái tạo khớp hash đóng gói, với 96 khung, sai số mốc bằng 0 và đúng các khung 13–34 thay đổi. Lần đối chiếu thêm bằng Python 3.9 cho cùng kết quả ngữ nghĩa, với chênh tọa độ tối đa khoảng 4,3 × 10⁻¹⁴ đơn vị sơ đồ. Bài thử ZIP dùng hai vai cố định trong mặt phẳng. Dùng nó làm chuẩn hành vi và kiểm phép đổi trục cho Rust. Kiểm GUI, Windows/Resolve và duyệt mỹ thuật thuộc các mốc nghiệm thu bên dưới. [Starter ZIP](specs/Studio-2D-Starter.zip) · [Demo trao hộp](specs/Thu-chuyen-dong.html)

FFmpeg xác nhận clip tham khảo có 3.075 khung, 30 fps và dài 102,5 giây. Phép đo 85,8% cặp khung ít thay đổi đến từ đặc tả. Dùng quan sát này để ưu tiên nhịp giữ hình theo lớp, chất lượng tư thế chính và khả năng đọc hành động. [Đặc tả mới, tr. 4–5](specs/Studio-2D-Spec.pdf)

## Kiến trúc và hợp đồng

- **Giữ Rust/Tauri/React/FFmpeg làm đường sản xuất.** Bổ sung chế độ hybrid theo cảnh, dùng renderer CPU và các lớp compositing hiện có. Blender làm đối chiếu rig, pose, camera và dữ liệu chiếu ở mốc đầu. Krita hoặc Inkscape làm tệp vẽ nguồn. CLI của repo chạy thử nghiệm headless, sau đó MCP và Tauri gọi chung nghiệp vụ qua `Host`.
- **Mở rộng định dạng `.studio` bằng manifest `hybrid/project.json` có version riêng.** `project.json` v5 giữ layout dự án, timeline cảnh và các cảnh 2D hiện tại. Manifest hybrid gắn bằng `projectId` và `sceneId`, tham chiếu các take, shot, tài sản đã ghim phiên bản và trạng thái duyệt. Một cảnh hybrid có thể chứa nhiều shot trên cùng take. Validator kiểm ID, độ dài cảnh, fps và sự khớp của manifest trước khi chạy. `SetProject` và phần mở/lưu v5 tiếp tục làm việc với tệp v5, vốn hiện được ghi lại khi mở. Manifest hybrid lỗi báo rõ cảnh và nguyên nhân. Quyết định này cho phép opt-in từng cảnh và tránh tự chuyển pose pixel thành dữ liệu 3D.
- **Chuẩn hóa không gian và đồng hồ.** Rust giữ hệ tay phải, mét, Z lên, nhân vật nghỉ nhìn +Y, +X là phải cơ thể và quaternion `xyzw`. Pixel gốc trên trái, Y xuống. `Tick` số nguyên ở 48.000 tick/giây, khoảng nửa mở `[start,end)`. V1 giữ 24/25/30 fps nguyên ở cổng hybrid và dùng 24 fps cho pilot. Quy đổi tại biên UI và tài liệu nhập. Lab tọa độ sơ đồ Y lên có bộ chuyển fixture riêng với tỷ lệ đã khai báo.
- **Chia dữ liệu theo trách nhiệm.** `StoryBeat` giữ mục tiêu, sự kiện và trạng thái trước/sau. `Take` giữ rig, chuyển động, hỗ trợ và tiếp xúc. `Shot` giữ camera, phía trục và đoạn thời gian trên take. `Contact` giữ socket nguồn/đích, khoảng, vị trí/hướng cần khóa, dung sai và độ ưu tiên. `Drawing` giữ vùng, stroke ID, mốc, mặt nạ, miền góc/tư thế, chính sách lật và hình bù. Tách hướng thân, hướng nhìn, vector di chuyển và hướng chiếu màn hình.
- **Dùng một chuỗi đánh giá khung hình.** Kiểm đầu vào → giải take theo tick → chiếu ra shot → chọn tranh và biến dạng → ghép màu, nét và che khuất → kiểm ảnh cuối. Lõi trả trạng thái vật và mốc thế giới, renderer trả hình và dữ liệu chẩn đoán. Preview, linter, contact sheet và export dùng cùng kết quả ở cùng tick, camera, kích thước và tùy chọn. Camera đổi góc bằng cách chiếu lại take, giữ nguyên lịch tiếp xúc và trạng thái vật.
- **Dùng hợp đồng của ZIP làm mẫu trao đổi, Rust là nguồn kiểu runtime.** Rust định nghĩa schema nghiêm cho dữ liệu hybrid, kiểm cả ngữ nghĩa sau khi đọc JSON. Ánh xạ `take`, `character`, `style`, `asset`, `issue`, `patch`, `drawing-request` và `agent-result` theo nhu cầu từng mốc. `transfer` và `fix` dùng cho fixture. Tham chiếu sai, số không hữu hạn, khoảng sai, duplicate ID, góc thiếu và khóa xung đột trả lỗi có mã, ID, khoảng, khung tệ nhất và bằng chứng khi có. Badge `VALIDATED` chỉ phản ánh từng phép kiểm đã chạy.

## Các mốc triển khai

### M0 · Đường cơ sở và fixture · Tuần 1

1. Tạo fixture nguyên bản hai người và một hộp. Dùng `transfer.json` cùng `fix.json` làm ca chuẩn 96 khung, khóa hành vi tại 35/36/47/48 và phạm vi thay đổi 13–34. Chuẩn bị bản tay áo duỗi/gập ở hai góc, bàn tay mở/nắm, mặt và lớp ngón trước. Đây là đầu vào phải có để đánh giá hình cuối.
2. Dựng bản A bằng engine 2D hiện tại và ghi baseline ảnh, thời gian thao tác, thời gian đợi, lỗi nhận ra khi xem. Tạo sân khấu Blender tối giản cho bản B, với hai camera và pose ở 0/36/47/48/74/95. Kiểm mốc camera bằng ảnh 1080p và lấy ca sai trục, sai bên, lệch một khung làm test.
3. Tạo smoke test lặp lại được cho bốn phim mẫu v5, đường mở/lưu, MCP stdio, screenshot và MP4 có WAV. Trên Windows kiểm gói Tauri và FFmpeg của repo. Tạo gói thử 5 giây bằng công cụ vẽ và FFmpeg với PNG alpha, nét đen, màu phẳng, chữ có dấu và tiếng chạm để kiểm thiết lập nhập Resolve trước khi triển khai exporter ở M5.

**Điều kiện qua mốc.** Có fixture, ảnh tham chiếu hai camera, baseline sửa ban đầu và log smoke trên máy phát triển. Ghi kết quả hoặc lỗi cụ thể của máy Windows đích và xử lý trước mốc phát hành.

### M1 · Sân khấu và tiếp xúc 3D · Tuần 2–3 · E01, E03–E05

1. Tạo kiểu core và lệnh headless `studio-mcp --project <dir> hybrid <operation>`. Bắt đầu với `inspect`, `validate`, `solve` và `preview`. Input chỉ đích danh take, version và khoảng cần chạy. Output là JSON chẩn đoán và đường dẫn ảnh hoặc dữ liệu khớp trong thư mục công việc.
2. Giải FK cho pose gốc và IK hai đoạn cho tay/chân có pole, chiều dài cứng và giới hạn. Giữ mặt phẳng gập liên tục gần duỗi, có hướng nghỉ làm dự phòng. V1 điều chỉnh root/hông trong miền hữu hạn. Trả `INFEASIBLE` kèm ràng buộc và độ thiếu tầm khi vẫn vi phạm.
3. Thêm khóa gót/đế/mũi theo pha tiếp đất. Vật có một transform từ đường vật, bề mặt đỡ, tay dẫn hoặc quỹ đạo tự do. Khi đổi nguồn, khớp transform ở biên. Trong cảnh hộp, lấy transform hộp làm nguồn, hai tay cùng bám hai socket trong `[36,48)`. Giải cổ tay từ offset mốc nắm đã khai báo. Lấy mẫu tiếp xúc theo đồng hồ thế giới và kiểm lại điểm nắm trên hình nếu lớp tay/vật dùng nhịp giữ hình khác nhau.

**Điều kiện qua mốc.** T01 và hình học T03 đạt trên hai tỷ lệ. Hộp và lịch nắm giữ đúng qua cú cắt sau khung 39. Ca quá tầm, pole gần suy biến, nhả sai khung, trượt tích lũy, xuyên mặt đỡ và đi lùi có chủ ý đều được phân biệt đúng. Đối chiếu phép chiếu Blender trong 1 px ở 1080p.

### M2 · Tranh 2D đa góc và liền nét · Tuần 4–5 · E02, E06–E07

1. Nhập bộ tranh đầu tiên từ PNG alpha theo lớp và SVG đường vẽ đã chuẩn hóa, kèm manifest mốc, lớp, quyền, digest, miền góc và pose. Với ảnh phẳng, lưu gợi ý mốc, bảng màu và vùng chưa biết ở trạng thái nháp để họa sĩ xác nhận. Vẽ một tay áo trọn từ vai tới cổ tay ở hai góc trước khi mở thêm bộ phận. Bắt đầu bằng fill liên tục và nét có mốc, dùng lưới trọng số 2D ở vùng mềm cần biến dạng. Hợp mask theo bề mặt, giữ nét che ở tay gần và chỉ vẽ nét trong đã khai báo.
2. Chọn hình theo camera tương đối với thân, đầu hoặc tay. Dùng hình bù có phiên bản khi gập sâu, đổi topology hoặc đổi lớp che. Ghép lòng tay sau hộp và ngón trước hộp. Miền thiếu trả `NEED_DRAWING` kèm khung, góc, mốc và lớp phải giữ. Ưu tiên hình thay đã duyệt và cú cắt có chủ đích ở v1.
3. Xuất hình cuối, nét, alpha, mã vùng và độ sâu. Đo điểm nắm sau biến dạng. Thêm kiểm biến dạng lật mặt, lỗ alpha, đường viền cắt qua khớp, rung nét và đổi sai lớp. Chạy contact sheet trên nền sáng/tối và ở kích thước 25%. Chỉ đưa ARAP vào nhánh sau nếu đo được lỗi biến dạng còn lại sau hình bù.

**Điều kiện qua mốc.** T02 và T03 đạt trên hình cuối từ hai máy. Nhận ra người, tư thế và việc chuyển chủ hộp khi tắt tiếng. Có ca nét hở chủ ý được chấp nhận, ca khớp lộ bị bắt và phiếu yêu cầu tranh cho góc ngoài miền.

### M3 · Camera và sửa cục bộ · Tuần 6–7 · E08

1. Tách các shot trên cùng take. Hiện góc nhìn, phía trục hành động, điểm nhìn và thứ tự lớp, kiểm liên tục về tay giữ vật, hướng đi và trạng thái. Dùng T04 để thêm bản lề và kiểm vùng quét. Dùng T06 để kiểm front/side/back và một góc cao có tranh duyệt, kèm ca góc cao ngoài miền.
2. Thêm `propose-patch`, `diff`, `apply`, `revert` cho CLI. Các thao tác đầu gồm đổi đích/khóa tiếp xúc, chỉnh quỹ đạo root/vật trong khoảng và thay hình hoặc mặt nạ của một vùng. Patch mang `baseHash`, target, khoảng, khóa, phép đổi và bằng chứng. Xem trước trả phạm vi phụ thuộc thực tế, khung biên và phần có thể lan. Nếu lan vào khóa hoặc base đã cũ, trả xung đột và giữ revision đã duyệt.
3. Lưu revision và tài sản bất biến theo hash. Cập nhật tham chiếu hiện hành nguyên tử sau khi kiểm, dùng một writer cho một dự án. Nếu Windows hoặc bản cũ thay scene v5 đã được tham chiếu, validator báo link lệch trước khi duyệt/xuất. Cache theo đầu vào, stage, phiên bản engine, khoảng, camera và cấu hình liên quan. Đổi camera chỉ làm mới projection trở đi. Đổi nét làm mới vùng tranh và composite liên quan. Hủy, lỗi I/O và lần thử lại giữ được phiên bản đã duyệt.
4. So A phẳng, B hybrid và C toon 3D trên cùng cảnh trao hộp, cùng đầu vào và bộ tiêu chí trước. Đo bốn yêu cầu sửa gồm chạm trễ 4 khung, nâng hộp 5 cm, thêm góc cao và đổi riêng tay áo. Dùng B cho cảnh cần chiều sâu khi đạt hình và giảm công sửa. Giữ A cho cảnh ít góc. C là đối chứng chi phí, mở rộng theo số lần tái dùng và hòa vốn đã đo.

**Điều kiện qua mốc.** T04, T06 và T10 đạt. Với patch tay áo, so được pixel ngoài vùng ảnh hưởng, mặt, âm, camera và transform hộp theo khóa. Hoàn tác sau khi mở lại, bản vá stale bị từ chối, cache dựng lại được sau khi xóa và hai lần chỉnh cạnh tranh chỉ một lần ghi thắng.

### M4 · Kho, Agent và thao tác sửa trên UI · Tuần 8–9 · E09–E10

1. Tạo kho phiên bản dùng chung cho Character, Style, Motion, Interaction, Pose, Correction và Scene. Dùng manifest trong dự án và chỉ mục trong bộ nhớ ở v1. Tìm theo quyền, tỷ lệ/bộ xương, tay, miền góc, tiếp xúc và trạng thái duyệt. Nhập mẫu thứ hai theo phong cách chibi để đối chiếu với nét mực của pilot. Ánh xạ rig và giải lại bước chân, socket. Lưu Correction đã duyệt cùng điều kiện áp dụng, version, ảnh trước/sau và ca kiểm. Quyền biến đổi, phát hành, chia sẻ nguồn, gửi qua dịch vụ ngoài và huấn luyện được kiểm riêng.
2. Đưa nghiệp vụ đã kiểm từ CLI qua `Host` cho MCP/Tauri. Mở đầu bằng đọc kho, validate, solve, preview và đề xuất bản vá, rồi thêm apply/revert, promote, export. Agent CLI hiện tại dùng 12 playbook theo nhiệm vụ với JSON có cấu trúc. Biên dịch beat thành animatic và kiểm hệ quả của beat trước khớp điều kiện đầu beat sau, gồm sách trên bàn, người giữ hộp và hướng nhìn. Cập nhật hướng dẫn MCP theo miền góc được hỗ trợ và quyền duyệt của con người. Agent chạy trong phạm vi take/shot được giao và ghi lại nguồn, tham số, kết quả kiểm. Con người duyệt animatic, bóng dáng/tiếp xúc và đoạn hoàn thiện trước phát hành. Yêu cầu có ID giả, phạm vi khóa, tài sản thiếu, quá tầm hoặc hết ngân sách dừng với báo cáo phù hợp.
3. Mở rộng Stage, Timeline và Inspector hiện có. Có chế độ hình cuối/xương/mốc/độ sâu/mã vùng, bấm lỗi để nhảy tới khung và xem tác nhân. Thêm rãnh body, face, camera, contact, prop, drawing, audio và khóa theo nhu cầu. Người dùng kéo khoảng khóa chân, kéo đích tay với mặt phẳng đã chọn, thay hoặc vẽ đè nét neo mốc trong miền tương thích, xem hai bản phát lặp, chọn phạm vi vá, duyệt và hoàn tác trực tiếp.

**Điều kiện qua mốc.** T05 và T09 đạt. Dựng được bản nháp của phim pilot từ kịch bản. Cùng một take có thể kiểm bằng CLI, MCP và UI. Lỗi giả cài từ hình học, tranh, quyền và phiên bản được chỉ đúng vị trí. Người dựng hoàn tất năm thao tác sửa chính mà đặc tả yêu cầu ngay trong app. [Đặc tả mới, tr. 26–31](specs/Studio-2D-Spec.pdf)

### M5 · Pilot và gói hậu kỳ Windows · Tuần 9–10, chốt khi qua nghiệm thu · E11

1. Thêm cue gắn theo sự kiện cho chạm hộp, đặt sách và bước chân. WAV lời, nhạc và hiệu ứng có cùng điểm gốc ở 48 kHz. Dùng phụ đề SRT UTF-8 và phiên bản hình sạch. Ghim scene, shot, take, tài sản, solver/renderer, fps và thông số màu vào build manifest.
2. Xuất PNG đánh số theo shot, composite và các lớp nền/nhân vật/tiền cảnh/FX có alpha thẳng ở đầu ra. Xuất WAV stem và mix, SRT, CSV shot với in/out-exclusive và handles, MP4 H.264/AAC, checksum, báo cáo và ghi công. Render theo lô/cửa sổ, cache tái tạo tách khỏi nguồn. Job có tiến độ, trạng thái, lỗi và khả năng hủy. Chỉ công bố thư mục đích sau khi gói đã hoàn thành. Kiểm nhập PNG/WAV/SRT trên bản Resolve Free tại máy Windows đích và ghi bản phần mềm, thiết lập màu, alpha, frame rate cùng kết quả kiểm. [Danh mục định dạng Windows của Blackmagic Design](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_21_Supported_Codec_List.pdf#page=11)
3. Chạy pilot từ thư mục dự án đã sao lưu trên máy đích. Duyệt bản xem không tiếng, có tiếng, gói hậu kỳ sau khi nhập và khả năng dựng lại từ manifest. Đóng gói Tauri cho Windows. macOS tiếp tục dùng để phát triển và kiểm hồi quy.

**Điều kiện phát hành v1.** Đạt toàn bộ chỉ tiêu v1 bên dưới. Lỗi hình học hoặc quyền chặn phát hành. Lỗi thị giác cần duyệt hoặc ngoại lệ có ID, vùng, khoảng, người duyệt và lý do.

### M6 · Mở rộng loại cảnh · Từ tuần 10–12 hoặc sau pilot · E12

- **P1.** Thêm đổi góc liên tục trong cùng shot, tranh chuyển ở vùng lộ mới, chuyển động tóc/vải có kiểm, đồng bộ miệng tiếng Việt chi tiết và các tương tác có tải. Nhập video diễn mẫu đã có quyền, lưu độ tin cậy của mốc, kiểm che và đổi trái/phải rồi mới retarget và giải lại tiếp xúc. Làm T07 kéo xe lên dốc bằng mốc vật liệu trên dây và chân trụ riêng. Làm T08 cầu lông với kiểm quét va chạm giữa hai mẫu, quỹ đạo sau chạm và pose hồi vị. Chỉ mở rộng loại cảnh tương ứng khi ca chuẩn và ca sai của nó đạt. Thêm giải nhiều ràng buộc theo cửa sổ hoặc mô phỏng dây khi bài kiểm cho thấy solver đơn giản đã chạm giới hạn.
- **P2.** Xét quay tự do, tự đăng và mô hình riêng theo số cảnh đã duyệt, quyền dữ liệu và chi phí trên mỗi giây phim đạt. Đo chi phí nhập/tìm kho trước khi chuyển chỉ mục sang SQLite. Đầu tư thêm vào khâu chiếm nhiều thời gian sửa nhất theo số liệu pilot.

## Chỉ tiêu và cách kiểm

> **Quyết định của chủ dự án, ngày 09.12.2026:** mọi việc chạy và duyệt qua chính app 2D Animation
> Studio (giao diện desktop, CLI/MCP `studio-mcp`) là đủ.
>
> - **Duyệt trong app.** Chủ dự án là người duyệt và duyệt ngay trong app. Màn hình duyệt của M4
>   được đưa lên làm sớm: xem khung có lỗi, chọn Duyệt, Ngoại lệ hoặc Yêu cầu sửa, kèm lý do và
>   phạm vi, rồi ghi vào dữ liệu dự án.
> - **Cổng v1 chỉ dựa vào app.** Các kiểm bằng công cụ hoặc người ngoài app trở thành tùy chọn và
>   không chặn phát hành: nhập Resolve trên Windows, đối chiếu Blender, người xem mù, đóng gói
>   Windows. Nếu có làm thì ghi kết quả làm bằng chứng bổ sung, còn nếu không làm thì ghi `OPTIONAL`.

| Hạng mục | Cổng nghiệm thu v1 |
| --- | --- |
| Bộ cảnh chuẩn | T01–T06, T09 và T10 có ca đạt, ca cài lỗi và bằng chứng. T07–T08 là điều kiện mở rộng P1. Các phim v5 hiện có vẫn parse/round-trip và render theo baseline đã lưu. |
| Hình học | Độ dài xương sai tối đa 0,5%, đúng nhánh và miền gập. Trụ trôi tối đa 0,005H, sai vị trí nắm tối đa 0,005H, sai góc tối đa 5° nếu khóa hướng, xuyên cặp bị cấm tối đa 0,003H. Sai mốc trên ảnh tối đa max(1 px, 0,003h). `H` là chiều cao đứng của rig, `h` là chiều cao rig trên ảnh tại độ sâu tương ứng. |
| Nét và liên tục | Báo tại mối phải liền khi hở quá 0,5w, lệch tiếp tuyến quá 15° hoặc nhảy bề rộng quá 25%, với `w` là bề rộng nét cục bộ. Cảnh báo rung quá 0,5w sau bù chuyển động. Ngoại lệ phong cách và vùng lộ mới có đánh dấu. So khóa, mask và pixel ngoài phạm vi ở cùng môi trường với hash chuẩn hóa, đối chiếu hình học hoặc pixel theo dung sai ghi trong fixture khi chạy khác môi trường. |
| Duyệt phim | Ít nhất ba người xem mù phương pháp. Trung vị ≥ 4/5 cho sức nặng, ý định, nhận diện, liền nét và nhịp. Ít nhất hai trong ba hiểu ai chủ động và hộp chuyển cho ai khi tắt tiếng. Mọi lỗi cứng được xử lý trước phát hành. |
| Thời gian sửa | Dùng cùng 20 yêu cầu có tài sản sẵn, ghi thời gian thao tác, chờ, vẽ mới và số lần thử. Mục tiêu trung vị thao tác dưới 5 phút và giảm ít nhất 30% so với baseline. Đo ít nhất 30 lần trên cấu hình ghi rõ. Mục tiêu p95 dưới 100 ms khi kéo mốc ở chế độ sơ đồ và dưới 5 giây để xem lại đoạn 2 giây ở 540p khi cache ấm. |
| Bàn giao | So frame count đầu/cuối, alpha trên nền sáng/tối, cue âm và tiếng chạm, dấu tiếng Việt, fps và màu khi nhập lại Resolve. Thử hủy, thử lại và phục hồi cùng revision từ một thư mục sạch. |

## Nguồn và giả định

- [Studio-2D-Spec.pdf](specs/Studio-2D-Spec.pdf), [Studio-2D-Starter.zip](specs/Studio-2D-Starter.zip) và phần mô tả đi kèm xác định mục tiêu hybrid. Các đặc tả v3/v4.3 và Animatic Storytime giải thích lý do có một số tính năng hiện hữu. README v0.5 và mã nguồn xác định hợp đồng đang chạy. [README](../README.md)
- Các quyết định áp dụng cho repo này là giữ Rust, dùng manifest hybrid theo cảnh và giao diện v5 làm nền, chạy agent qua CLI/MCP hiện có, nhập WAV trên Windows và bắt đầu kho bằng chỉ mục trong bộ nhớ. Dữ liệu dùng cho pilot cần hai bộ tranh do dự án sở hữu hoặc có quyền sử dụng phù hợp. Clip và ảnh chụp tham khảo phục vụ phương pháp đo và luyện mắt.
- Mốc có thể giao đầu tiên là **một take trao hộp 4 giây qua hai máy, một tay áo đã duyệt và một bản nâng cung có diff**. Lấy kết quả mốc đó để cập nhật chi phí và lịch làm phim 20–30 giây.
