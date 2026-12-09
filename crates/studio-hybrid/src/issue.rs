//! Lỗi có mã ổn định và báo cáo kiểm.
//!
//! Mỗi lỗi là một [`Issue`] gồm mã `SCREAMING_SNAKE`, mức độ, thông báo tiếng Việt, các ID liên quan,
//! khoảng tick, khung tệ nhất và bằng chứng. [`ValidationReport`] ghi rõ từng phép kiểm đã chạy
//! hay chưa: huy hiệu `VALIDATED` chỉ phản ánh các phép kiểm có trạng thái khác `NOT_RUN`.
use crate::clock::TickRange;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Mã lỗi ổn định. Thêm mã mới ở đây và trong [`codes::ALL`]; không đổi tên mã đã phát hành.
pub mod codes {
    // Đọc và lưu trữ
    pub const JSON_SYNTAX: &str = "JSON_SYNTAX";
    pub const SCHEMA_MISMATCH: &str = "SCHEMA_MISMATCH";
    pub const SCHEMA_VERSION_UNSUPPORTED: &str = "SCHEMA_VERSION_UNSUPPORTED";
    pub const IO_ERROR: &str = "IO_ERROR";
    pub const OBJECT_MISSING: &str = "OBJECT_MISSING";
    pub const OBJECT_CORRUPT: &str = "OBJECT_CORRUPT";
    pub const DIGEST_MISMATCH: &str = "DIGEST_MISMATCH";
    pub const BAD_DIGEST: &str = "BAD_DIGEST";
    // Kiểm chung
    pub const NON_FINITE_NUMBER: &str = "NON_FINITE_NUMBER";
    pub const DUPLICATE_ID: &str = "DUPLICATE_ID";
    pub const EMPTY_ID: &str = "EMPTY_ID";
    /// ID dùng làm một phần đường dẫn (take, cảnh, shot) chứa ký tự ngoài `[A-Za-z0-9._@-]`, bắt
    /// đầu bằng dấu chấm, là tên dành riêng của Windows hoặc dài quá 64 ký tự.
    pub const BAD_ID: &str = "BAD_ID";
    pub const BAD_REFERENCE: &str = "BAD_REFERENCE";
    pub const UNPINNED_REFERENCE: &str = "UNPINNED_REFERENCE";
    pub const PIN_CONFLICT: &str = "PIN_CONFLICT";
    pub const BAD_RANGE: &str = "BAD_RANGE";
    pub const RANGE_OUT_OF_TAKE: &str = "RANGE_OUT_OF_TAKE";
    pub const TICK_OFF_FRAME: &str = "TICK_OFF_FRAME";
    pub const FPS_UNSUPPORTED: &str = "FPS_UNSUPPORTED";
    pub const KEY_ORDER: &str = "KEY_ORDER";
    pub const QUAT_NOT_UNIT: &str = "QUAT_NOT_UNIT";
    pub const BAD_VECTOR: &str = "BAD_VECTOR";
    pub const BAD_VALUE: &str = "BAD_VALUE";
    pub const UNIT_MISMATCH: &str = "UNIT_MISMATCH";
    // Liên kết với project.json v5
    pub const LINK_PROJECT_ID_MISMATCH: &str = "LINK_PROJECT_ID_MISMATCH";
    pub const LINK_TITLE_CHANGED: &str = "LINK_TITLE_CHANGED";
    pub const LINK_FPS_MISMATCH: &str = "LINK_FPS_MISMATCH";
    pub const LINK_SCENE_MISSING: &str = "LINK_SCENE_MISSING";
    pub const LINK_SCENE_AMBIGUOUS: &str = "LINK_SCENE_AMBIGUOUS";
    pub const LINK_SCENE_CHANGED: &str = "LINK_SCENE_CHANGED";
    pub const LINK_DURATION_MISMATCH: &str = "LINK_DURATION_MISMATCH";
    // Take
    pub const MISSING_ROOT: &str = "MISSING_ROOT";
    pub const CONTACT_OVERLAP: &str = "CONTACT_OVERLAP";
    pub const CONTACT_SLIDE_RULE: &str = "CONTACT_SLIDE_RULE";
    pub const BAD_TOLERANCE: &str = "BAD_TOLERANCE";
    pub const PROP_DRIVER_GAP: &str = "PROP_DRIVER_GAP";
    pub const PROP_DRIVER_OVERLAP: &str = "PROP_DRIVER_OVERLAP";
    pub const DRIVER_WITHOUT_CONTACT: &str = "DRIVER_WITHOUT_CONTACT";
    pub const SUPPORT_OVERLAP: &str = "SUPPORT_OVERLAP";
    pub const LOCK_CONFLICT: &str = "LOCK_CONFLICT";
    pub const BEAT_STATE_MISMATCH: &str = "BEAT_STATE_MISMATCH";
    // Shot và camera
    pub const SHOT_OVERLAP: &str = "SHOT_OVERLAP";
    pub const SHOT_GAP: &str = "SHOT_GAP";
    pub const BAD_CAMERA: &str = "BAD_CAMERA";
    pub const LAYER_ORDER_CYCLE: &str = "LAYER_ORDER_CYCLE";
    // Nhân vật, đạo cụ, tranh
    pub const SKELETON_MISSING: &str = "SKELETON_MISSING";
    pub const BONE_CYCLE: &str = "BONE_CYCLE";
    pub const LIMB_CHAIN: &str = "LIMB_CHAIN";
    pub const LIMB_LENGTH_MISMATCH: &str = "LIMB_LENGTH_MISMATCH";
    pub const SIDE_MISMATCH: &str = "SIDE_MISMATCH";
    pub const VIEW_MISSING: &str = "VIEW_MISSING";
    pub const VIEW_INCOMPLETE: &str = "VIEW_INCOMPLETE";
    pub const VIEW_NOT_APPROVED: &str = "VIEW_NOT_APPROVED";
    pub const MIRROR_FORBIDDEN: &str = "MIRROR_FORBIDDEN";
    pub const MESH_INDEX: &str = "MESH_INDEX";
    pub const MESH_WEIGHTS: &str = "MESH_WEIGHTS";
    pub const MESH_DEGENERATE: &str = "MESH_DEGENERATE";
    pub const EXCEPTION_INCOMPLETE: &str = "EXCEPTION_INCOMPLETE";
    // Tài sản và quyền
    pub const ASSET_DIGEST_PENDING: &str = "ASSET_DIGEST_PENDING";
    pub const RIGHTS_UNKNOWN: &str = "RIGHTS_UNKNOWN";
    pub const RIGHTS_DENIED: &str = "RIGHTS_DENIED";
    pub const RIGHTS_EVIDENCE_MISSING: &str = "RIGHTS_EVIDENCE_MISSING";
    pub const NOT_APPROVED: &str = "NOT_APPROVED";
    // Bản vá
    pub const PATCH_BASE_PENDING: &str = "PATCH_BASE_PENDING";
    pub const PATCH_STALE: &str = "PATCH_STALE";
    pub const PATCH_SCOPE: &str = "PATCH_SCOPE";
    pub const PATCH_LOCKED: &str = "PATCH_LOCKED";
    pub const PATCH_NO_TARGET: &str = "PATCH_NO_TARGET";
    // Fixture sơ đồ ↔ thế giới
    pub const AXIS_MISMATCH: &str = "AXIS_MISMATCH";
    pub const BONE_LENGTH: &str = "BONE_LENGTH";
    pub const BEND_SIDE: &str = "BEND_SIDE";
    pub const CONTACT_RESIDUAL: &str = "CONTACT_RESIDUAL";
    pub const PHASE_MISMATCH: &str = "PHASE_MISMATCH";
    // Bổ sung sau lượt review mốc nền
    /// Vòng phụ thuộc giữa các nguồn điều khiển (vật ↔ tay ↔ đích IK).
    pub const DRIVER_CYCLE: &str = "DRIVER_CYCLE";
    /// Hai khoảng cùng loại của một diễn viên (hướng nhìn, ý định di chuyển) chồng nhau.
    pub const SPAN_OVERLAP: &str = "SPAN_OVERLAP";
    /// Tiếp xúc khóa có socket nguồn không thuộc đầu mút chi nào của rig.
    pub const CONTACT_OFF_LIMB: &str = "CONTACT_OFF_LIMB";
    /// Tay nắm vào socket của vật được thiết kế cho tay bên kia.
    pub const GRIP_SIDE_MISMATCH: &str = "GRIP_SIDE_MISMATCH";
    /// Hai góc tranh cùng hệ quy chiếu chồng miền quá dải trễ.
    pub const VIEW_OVERLAP: &str = "VIEW_OVERLAP";
    /// Miền của tranh nằm ngoài miền của góc tranh mà nó thuộc về.
    pub const VIEW_DOMAIN_MISMATCH: &str = "VIEW_DOMAIN_MISMATCH";
    /// Cảnh ở trạng thái `approved` nhưng chưa đủ điều kiện duyệt.
    pub const APPROVAL_INCOMPLETE: &str = "APPROVAL_INCOMPLETE";
    /// Bản vá sửa shot hoặc tranh nhưng người gọi không đưa cảnh/thư viện để kiểm.
    pub const PATCH_CONTEXT_MISSING: &str = "PATCH_CONTEXT_MISSING";
    /// Phép đổi của bản vá chưa được engine mô hình hóa nên không áp được.
    pub const PATCH_NOT_APPLICABLE: &str = "PATCH_NOT_APPLICABLE";
    // Bộ giải IK hai đoạn (`solve`)
    /// Đích xa hơn tầm với của chi (`d > a + b`); bộ giải không kẹp đích.
    pub const IK_TOO_FAR: &str = "IK_TOO_FAR";
    /// Đích gần hơn mức chi gập hết được (`d < |a − b|`).
    pub const IK_TOO_NEAR: &str = "IK_TOO_NEAR";
    /// Đích trùng gốc chi hoặc không xác định được mặt phẳng gập.
    pub const IK_SINGULAR: &str = "IK_SINGULAR";
    /// Góc gập mà đích yêu cầu nằm ngoài miền của khớp giữa.
    pub const IK_JOINT_LIMIT: &str = "IK_JOINT_LIMIT";
    /// Pole gần song song trục chi: mặt phẳng gập lấy từ khung trước hoặc hướng nghỉ dự phòng.
    pub const IK_POLE_DEGENERATE: &str = "IK_POLE_DEGENERATE";
    /// Khớp giữa đang ở nhánh ngược pole để giữ liên tục, chờ mốc cho phép đổi nhánh.
    pub const IK_BRANCH_HELD: &str = "IK_BRANCH_HELD";
    /// Hướng đích của đầu mút bắt cổ tay (hoặc cẳng tay) vượt giới hạn khớp khai báo; bộ giải
    /// vẫn đạt vị trí và hướng đích (không kẹp) nên lời giải là INFEASIBLE.
    pub const IK_ORIENTATION_LIMIT: &str = "IK_ORIENTATION_LIMIT";
    // Phép kiểm hình học của lời giải take (`solve::check`)
    /// Chiều dài một đoạn xương trong lời giải take lệch quá 0,5 % so với rig.
    pub const BONE_STRETCH: &str = "BONE_STRETCH";
    /// Mặt phẳng gập của chi quay quá 90° giữa hai khung liền nhau mà không có mốc đổi nhánh.
    pub const BEND_FLIP: &str = "BEND_FLIP";
    /// Góc gập đo được của khớp giữa (kể cả chi chạy FK) nằm ngoài miền `flexDeg` của rig.
    pub const FLEX_OUT_OF_RANGE: &str = "FLEX_OUT_OF_RANGE";
    /// Góc khớp đo trên lời giải (gập, lệch, xoắn) vượt giới hạn giải phẫu khai báo trong rig.
    pub const JOINT_LIMIT_EXCEEDED: &str = "JOINT_LIMIT_EXCEEDED";
    /// Mốc chân trụ trôi khỏi vị trí ở đầu pha quá dung sai (gồm cả trượt chậm tích lũy).
    pub const FOOT_SLIDE: &str = "FOOT_SLIDE";
    /// Khoảng chân trụ khai báo cho một bàn chân trong khi bàn chân bên kia mới đứng ở mốc đó.
    pub const SUPPORT_WRONG_FOOT: &str = "SUPPORT_WRONG_FOOT";
    /// Ghi chú: chuyển động DỰNG của mốc chân trụ trôi quá dung sai nhưng bộ giải đã ép khóa (chạy
    /// lại với `--measure-supports` để xem chuyển động gốc).
    pub const AUTHORED_FOOT_DRIFT: &str = "AUTHORED_FOOT_DRIFT";
    /// Mốc nắm lệch khỏi đích của tiếp xúc khóa quá dung sai vị trí.
    pub const CONTACT_POSITION_ERROR: &str = "CONTACT_POSITION_ERROR";
    /// Hướng mốc nắm lệch khỏi đích của tiếp xúc khóa hướng quá dung sai góc.
    pub const CONTACT_ANGLE_ERROR: &str = "CONTACT_ANGLE_ERROR";
    /// Tay nhảy khỏi điểm nắm ngay tại khung nhả.
    pub const CONTACT_RELEASE_JUMP: &str = "CONTACT_RELEASE_JUMP";
    /// Tay nhảy vào điểm nắm ngay tại khung bắt đầu tiếp xúc khóa.
    pub const CONTACT_ENGAGE_JUMP: &str = "CONTACT_ENGAGE_JUMP";
    /// Biên của tiếp xúc lệch sự kiện `contact.begin`/`contact.end` đã khai báo cho nó.
    pub const CONTACT_EVENT_MISMATCH: &str = "CONTACT_EVENT_MISMATCH";
    /// Biến đổi của vật nhảy tại biên đổi nguồn điều khiển.
    pub const DRIVER_JUMP: &str = "DRIVER_JUMP";
    /// Mốc chân, góc hộp của vật hoặc một cặp bị cấm xuyên vào nhau quá ngưỡng.
    pub const PENETRATION: &str = "PENETRATION";
    /// Vật không có tay giữ, mặt đỡ, quỹ đạo tự do hay ngoại lệ khai báo mà vẫn ở giữa không trung.
    pub const PROP_FLOATING: &str = "PROP_FLOATING";
    /// Root di chuyển ngược hướng dự định (đi lùi không khai báo hoặc đi tới khi khai báo lùi).
    pub const TRAVEL_REVERSED: &str = "TRAVEL_REVERSED";
    /// Root di chuyển lệch hướng dự định quá 45° (chưa tới mức ngược chiều) hoặc di chuyển khi
    /// khai báo đứng tại chỗ.
    pub const TRAVEL_MISMATCH: &str = "TRAVEL_MISMATCH";

    /// Một mốc (khớp, socket, góc hộp) không chiếu được qua camera của shot: nằm sau camera, ngoài
    /// `[near, far]` hoặc cho tọa độ không hữu hạn (cần duyệt khung hình).
    pub const PROJECTION_FAILED: &str = "PROJECTION_FAILED";
    /// Mốc nguồn và đích của tiếp xúc khóa lệch nhau trên ảnh quá `max(1 px, 0,003h)`.
    pub const LANDMARK_PIXEL_ERROR: &str = "LANDMARK_PIXEL_ERROR";
    /// Mốc của tiếp xúc đang khóa nằm ngoài khung ảnh (ghi chú cho người dựng khung).
    pub const LANDMARK_OFF_FRAME: &str = "LANDMARK_OFF_FRAME";
    /// Camera nằm khác phía trục hành động so với khai báo của shot.
    pub const AXIS_SIDE_MISMATCH: &str = "AXIS_SIDE_MISMATCH";
    /// Hai shot liền nhau trên cùng trục hành động đặt camera ở hai phía (vượt trục 180°).
    pub const AXIS_CROSSED: &str = "AXIS_CROSSED";
    /// Người giữ vật đổi đúng tại cú cắt giữa hai shot (khán giả không thấy việc trao).
    pub const CUT_HOLDER_CHANGE: &str = "CUT_HOLDER_CHANGE";
    /// Trạng thái vật (biến đổi) nhảy qua cú cắt dù hai shot cùng một take.
    pub const CUT_STATE_JUMP: &str = "CUT_STATE_JUMP";
    /// Hướng thân của diễn viên trên màn hình đổi trái/phải qua cú cắt.
    pub const CUT_SCREEN_FLIP: &str = "CUT_SCREEN_FLIP";

    // Nhập tranh 2D (E02)
    /// Tệp lớp, SVG hoặc ảnh phẳng mà bộ tranh khai báo không có trên đĩa.
    pub const ART_FILE_MISSING: &str = "ART_FILE_MISSING";
    /// Đường dẫn trong bộ tranh không an toàn: tuyệt đối, có `..`, `\`, ký tự lạ, hoặc symlink ra
    /// ngoài thư mục bộ tranh.
    pub const ART_PATH_UNSAFE: &str = "ART_PATH_UNSAFE";
    /// PNG hỏng hoặc cụt.
    pub const PNG_DECODE: &str = "PNG_DECODE";
    /// PNG không phải RGBA 8 bit (RGB, bảng màu, xám không alpha, 16 bit).
    pub const PNG_NO_ALPHA: &str = "PNG_NO_ALPHA";
    /// Kích thước PNG khác canvas của tranh.
    pub const PNG_SIZE_MISMATCH: &str = "PNG_SIZE_MISMATCH";
    /// PNG quá lớn (cạnh > 8192 hoặc > 33 554 432 điểm ảnh).
    pub const PNG_TOO_LARGE: &str = "PNG_TOO_LARGE";
    /// PNG có chunk màu (`iCCP`, `gAMA`, `cHRM`, `sRGB`) bị bỏ qua; ảnh được coi là sRGB.
    pub const PNG_COLOR_IGNORED: &str = "PNG_COLOR_IGNORED";
    /// SVG không phải XML hợp lệ, thẻ không đóng hoặc tệp quá 4 MiB.
    pub const SVG_SYNTAX: &str = "SVG_SYNTAX";
    /// Phần tử, thuộc tính hoặc lệnh path nằm ngoài tập con SVG được nhận.
    pub const SVG_UNSUPPORTED: &str = "SVG_UNSUPPORTED";
    /// `data-widths` khác số điểm trên đường.
    pub const SVG_WIDTHS_MISMATCH: &str = "SVG_WIDTHS_MISMATCH";
    /// `path` thiếu `id`, thiếu `data-layer` hoặc trỏ lớp không có trong tranh.
    pub const SVG_STROKE_UNBOUND: &str = "SVG_STROKE_UNBOUND";
    /// Mẫu nét hoặc mốc nằm ngoài mọi tam giác của lưới nghỉ.
    pub const STROKE_OUTSIDE_MESH: &str = "STROKE_OUTSIDE_MESH";
    /// Hệ của miền góc trong bộ tranh khác `ViewSpec.space` của góc tranh.
    pub const VIEW_SPACE_MISMATCH: &str = "VIEW_SPACE_MISMATCH";
    /// Lỗ trong suốt kín trong lớp tô của ảnh nguồn.
    pub const ART_ALPHA_HOLE: &str = "ART_ALPHA_HOLE";
    /// Ảnh phẳng được lưu thành bản nháp chờ họa sĩ (không phải tranh dùng được).
    pub const DRAWING_DRAFT: &str = "DRAWING_DRAFT";
    /// Mốc của tranh nằm ngoài canvas.
    pub const LANDMARK_OUTSIDE_CANVAS: &str = "LANDMARK_OUTSIDE_CANVAS";
    /// Mối nối khai báo đầu hở không có trong `Stroke.openEnds` hoặc `Style.openAllowed`.
    pub const OPEN_END_UNDECLARED: &str = "OPEN_END_UNDECLARED";
    /// Hai tranh cùng vùng, cùng góc có dải chồng miền tư thế hẹp hơn hai lần dải trễ.
    pub const POSE_BAND_NARROW: &str = "POSE_BAND_NARROW";
    /// Miền tư thế các tranh của một góc không phủ miền gập `Limb.flexDeg`.
    pub const POSE_GAP: &str = "POSE_GAP";
    /// `PoseDomain.joint` không phải khớp giữa của chi (v1 chỉ đo được góc gập).
    pub const POSE_JOINT_UNSUPPORTED: &str = "POSE_JOINT_UNSUPPORTED";
    /// Hở lớn hơn `gapW·w` tại mối phải liền.
    pub const INK_GAP: &str = "INK_GAP";
    /// Lệch tiếp tuyến lớn hơn `tangentDeg` tại mối `smooth`.
    pub const INK_TANGENT: &str = "INK_TANGENT";
    /// Nhảy bề rộng nét lớn hơn `widthJump` tại mối nối.
    pub const INK_WIDTH_JUMP: &str = "INK_WIDTH_JUMP";
    /// Nét trong không thuộc `Style.innerAllowed` nên sẽ không được vẽ.
    pub const INNER_STROKE_SKIPPED: &str = "INNER_STROKE_SKIPPED";
    /// Không có tranh dùng được cho vùng tại khung (góc, gương, tư thế, nắm, lớp hoặc quyền).
    pub const NEED_DRAWING: &str = "NEED_DRAWING";
    /// Góc tranh được dựng bằng lật gương một góc khác (ghi chú hoặc cần duyệt theo chính sách).
    pub const MIRROR_USED: &str = "MIRROR_USED";
    /// Vùng đổi tranh quá một lần trong cửa sổ `FLICKER_WINDOW_FRAMES` khung.
    pub const SELECTION_FLICKER: &str = "SELECTION_FLICKER";
    /// Góc tranh của một hệ đổi giữa shot (ghi chú cho người duyệt).
    pub const VIEW_SWITCH_IN_SHOT: &str = "VIEW_SWITCH_IN_SHOT";
    /// Tranh bị loại khỏi lần dựng vì quyền hoặc duyệt không đủ cho mục đích.
    pub const RIGHTS_EXCLUDED: &str = "RIGHTS_EXCLUDED";
    /// Phía gập trên ảnh ngược `PoseDomain.bendSign` của mọi tranh hợp miền tư thế.
    pub const BEND_SIDE_MISMATCH: &str = "BEND_SIDE_MISMATCH";
    /// Lớp ngón không nằm trước vật hoặc lớp lòng tay không nằm sau vật khi đang nắm.
    pub const FINGER_ORDER: &str = "FINGER_ORDER";
    /// Luật thứ tự lớp của shot đảo thứ tự theo độ sâu (ghi chú).
    pub const LAYER_RULE_OVERRIDES_DEPTH: &str = "LAYER_RULE_OVERRIDES_DEPTH";
    // M2 bước III (E07): dựng hình cuối.
    /// Tam giác thấy được của lưới bị lật (diện tích có dấu đổi dấu) sau biến dạng.
    pub const MESH_FLIP: &str = "MESH_FLIP";
    /// Tam giác thấy được của lưới bị ép gần như mất diện tích (tỷ lệ diện tích < 0,1).
    pub const MESH_COLLAPSE: &str = "MESH_COLLAPSE";
    /// Độ giãn dọc/ngang của khung xương 2D ngoài `[0,6; 1,4]`.
    pub const DEFORM_STRETCH: &str = "DEFORM_STRETCH";
    /// Nét viền (ngoài/che) cắt ngang trục chi trong dải khớp: khớp lộ.
    pub const JOINT_SEAM: &str = "JOINT_SEAM";
    /// Nét kín bao quanh khớp trong khi phong cách cấm `joint_ring`.
    pub const JOINT_RING: &str = "JOINT_RING";
    /// Lỗ alpha kín trong dải khớp của hình cuối.
    pub const ALPHA_HOLE: &str = "ALPHA_HOLE";
    /// Mối nét hở có chủ đích theo phong cách (ghi chú, không phải lỗi).
    pub const INK_OPEN_ALLOWED: &str = "INK_OPEN_ALLOWED";
    /// Nét rung theo pháp tuyến giữa hai khung liền nhau sau khi bù chuyển động.
    pub const INK_BOIL: &str = "INK_BOIL";
    /// Bề mặt xa hơn được vẽ đè bề mặt gần hơn mà không có luật nào cho phép.
    pub const LAYER_ORDER_DEPTH_CONFLICT: &str = "LAYER_ORDER_DEPTH_CONFLICT";
    /// Mốc nắm trên hình cuối lệch đích chiếu quá `max(1 px, 0,003h)`.
    pub const IMAGE_ANCHOR_ERROR: &str = "IMAGE_ANCHOR_ERROR";
    /// Góc cẳng tay–bàn tay trên hình cuối (mốc tranh tay và tranh bàn tay sau biến dạng) lệch góc
    /// tương ứng chiếu từ các khớp 3D quá ngưỡng suy từ dung sai mốc.
    pub const HAND_AXIS_MISMATCH: &str = "HAND_AXIS_MISMATCH";
    /// Mép mảng tô trên hình cuối (biên mã vùng với nền hoặc với bề mặt khác) chạy một đoạn dài
    /// quá `0,5w` mà không có mực nào trong `max(1,5 px; 0,25w)` (màu tràn ra ngoài nét, biên hở).
    pub const FILL_EDGE_UNINKED: &str = "FILL_EDGE_UNINKED";
    /// Viền sáng ở mép alpha khi ghép trên nền tối.
    pub const ALPHA_FRINGE: &str = "ALPHA_FRINGE";
    /// Nét mảnh hơn 0,5 px khi xem ở cỡ 25% (ghi chú).
    pub const INK_TOO_THIN: &str = "INK_TOO_THIN";
    // M2 nghiệm thu: sửa phát hiện của review.
    /// Hình bù chưa được người vẽ duyệt đang được áp (chỉ bản xem thử; bản xuất bỏ qua).
    pub const CORRECTIVE_NOT_APPROVED: &str = "CORRECTIVE_NOT_APPROVED";
    /// Góc nhìn của chi lệch hẳn khỏi góc của thân trong khi thiếu tranh: có thể pole/nhánh IK bị lật (ghi chú).
    pub const POSE_FLIP_SUSPECT: &str = "POSE_FLIP_SUSPECT";
    /// Tranh tay nắm có lớp `fingers.front` không phủ điểm nắm hoặc không vươn xa hơn lòng tay (đổi nhãn lớp).
    pub const GRIP_LAYER_MISMATCH: &str = "GRIP_LAYER_MISMATCH";
    /// Khoảng cách hai mốc của một khung xương 2D trên canvas dài hơn xương của rig (mốc đặt sai).
    pub const LANDMARK_SCALE: &str = "LANDMARK_SCALE";
    /// Ngưỡng của phong cách nới quá ngưỡng v1 mà không qua ngoại lệ có người duyệt.
    pub const STYLE_TOLERANCE_LOOSENED: &str = "STYLE_TOLERANCE_LOOSENED";
    /// Trạng thái duyệt tự khai trong bộ tranh bị bỏ khi nhập: tranh, tài sản và hình bù về bản nháp.
    pub const ART_APPROVAL_RESET: &str = "ART_APPROVAL_RESET";
    /// Tệp của bộ tranh vượt giới hạn byte trước khi đọc.
    pub const ART_FILE_TOO_LARGE: &str = "ART_FILE_TOO_LARGE";
    /// Mối hở có chủ đích bị biến dạng làm khe hở rộng quá giới hạn.
    pub const INK_OPEN_TOO_WIDE: &str = "INK_OPEN_TOO_WIDE";
    /// Luồng dựng của một khung bị lỗi (panic); khung đó không có ảnh.
    pub const RENDER_FAILED: &str = "RENDER_FAILED";
    // Revision và một writer (M3)
    /// Một tiến trình hoặc luồng khác đang giữ khóa ghi của dự án; không ghi gì, thử lại sau.
    pub const PROJECT_LOCKED: &str = "PROJECT_LOCKED";
    /// Manifest bị đổi giữa lúc đọc và lúc ghi (bởi đường ghi không giữ khóa); không ghi gì.
    pub const REVISION_CONFLICT: &str = "REVISION_CONFLICT";
    /// Revision được nêu không có trong lịch sử hiện hành, hoặc không còn gì để hoàn tác.
    pub const REVISION_NOT_FOUND: &str = "REVISION_NOT_FOUND";
    /// Kết quả sau khi áp bản vá có lỗi chặn mới (kiểm tĩnh hoặc bộ giải) mà trước đó không có.
    pub const PATCH_RESULT_INVALID: &str = "PATCH_RESULT_INVALID";

    /// Toàn bộ mã do crate phát ra (không gồm mã của bộ chạy lab, xem `fixture::lab::LabCode`).
    pub const ALL: &[&str] = &[
        JSON_SYNTAX,
        SCHEMA_MISMATCH,
        SCHEMA_VERSION_UNSUPPORTED,
        IO_ERROR,
        OBJECT_MISSING,
        OBJECT_CORRUPT,
        DIGEST_MISMATCH,
        BAD_DIGEST,
        NON_FINITE_NUMBER,
        DUPLICATE_ID,
        EMPTY_ID,
        BAD_ID,
        BAD_REFERENCE,
        UNPINNED_REFERENCE,
        PIN_CONFLICT,
        BAD_RANGE,
        RANGE_OUT_OF_TAKE,
        TICK_OFF_FRAME,
        FPS_UNSUPPORTED,
        KEY_ORDER,
        QUAT_NOT_UNIT,
        BAD_VECTOR,
        BAD_VALUE,
        UNIT_MISMATCH,
        LINK_PROJECT_ID_MISMATCH,
        LINK_TITLE_CHANGED,
        LINK_FPS_MISMATCH,
        LINK_SCENE_MISSING,
        LINK_SCENE_AMBIGUOUS,
        LINK_SCENE_CHANGED,
        LINK_DURATION_MISMATCH,
        MISSING_ROOT,
        CONTACT_OVERLAP,
        CONTACT_SLIDE_RULE,
        BAD_TOLERANCE,
        PROP_DRIVER_GAP,
        PROP_DRIVER_OVERLAP,
        DRIVER_WITHOUT_CONTACT,
        SUPPORT_OVERLAP,
        LOCK_CONFLICT,
        BEAT_STATE_MISMATCH,
        SHOT_OVERLAP,
        SHOT_GAP,
        BAD_CAMERA,
        LAYER_ORDER_CYCLE,
        SKELETON_MISSING,
        BONE_CYCLE,
        LIMB_CHAIN,
        LIMB_LENGTH_MISMATCH,
        SIDE_MISMATCH,
        VIEW_MISSING,
        VIEW_INCOMPLETE,
        VIEW_NOT_APPROVED,
        MIRROR_FORBIDDEN,
        MESH_INDEX,
        MESH_WEIGHTS,
        MESH_DEGENERATE,
        EXCEPTION_INCOMPLETE,
        ASSET_DIGEST_PENDING,
        RIGHTS_UNKNOWN,
        RIGHTS_DENIED,
        RIGHTS_EVIDENCE_MISSING,
        NOT_APPROVED,
        PATCH_BASE_PENDING,
        PATCH_STALE,
        PATCH_SCOPE,
        PATCH_LOCKED,
        PATCH_NO_TARGET,
        AXIS_MISMATCH,
        BONE_LENGTH,
        BEND_SIDE,
        CONTACT_RESIDUAL,
        PHASE_MISMATCH,
        DRIVER_CYCLE,
        SPAN_OVERLAP,
        CONTACT_OFF_LIMB,
        GRIP_SIDE_MISMATCH,
        VIEW_OVERLAP,
        VIEW_DOMAIN_MISMATCH,
        APPROVAL_INCOMPLETE,
        PATCH_CONTEXT_MISSING,
        PATCH_NOT_APPLICABLE,
        IK_TOO_FAR,
        IK_TOO_NEAR,
        IK_SINGULAR,
        IK_JOINT_LIMIT,
        IK_POLE_DEGENERATE,
        IK_BRANCH_HELD,
        IK_ORIENTATION_LIMIT,
        BONE_STRETCH,
        BEND_FLIP,
        FLEX_OUT_OF_RANGE,
        JOINT_LIMIT_EXCEEDED,
        FOOT_SLIDE,
        SUPPORT_WRONG_FOOT,
        AUTHORED_FOOT_DRIFT,
        CONTACT_POSITION_ERROR,
        CONTACT_ANGLE_ERROR,
        CONTACT_RELEASE_JUMP,
        CONTACT_ENGAGE_JUMP,
        CONTACT_EVENT_MISMATCH,
        DRIVER_JUMP,
        PENETRATION,
        PROP_FLOATING,
        TRAVEL_REVERSED,
        TRAVEL_MISMATCH,
        PROJECTION_FAILED,
        LANDMARK_PIXEL_ERROR,
        LANDMARK_OFF_FRAME,
        AXIS_SIDE_MISMATCH,
        AXIS_CROSSED,
        CUT_HOLDER_CHANGE,
        CUT_STATE_JUMP,
        CUT_SCREEN_FLIP,
        ART_FILE_MISSING,
        ART_PATH_UNSAFE,
        PNG_DECODE,
        PNG_NO_ALPHA,
        PNG_SIZE_MISMATCH,
        PNG_TOO_LARGE,
        PNG_COLOR_IGNORED,
        SVG_SYNTAX,
        SVG_UNSUPPORTED,
        SVG_WIDTHS_MISMATCH,
        SVG_STROKE_UNBOUND,
        STROKE_OUTSIDE_MESH,
        VIEW_SPACE_MISMATCH,
        ART_ALPHA_HOLE,
        DRAWING_DRAFT,
        LANDMARK_OUTSIDE_CANVAS,
        OPEN_END_UNDECLARED,
        POSE_BAND_NARROW,
        POSE_GAP,
        POSE_JOINT_UNSUPPORTED,
        INK_GAP,
        INK_TANGENT,
        INK_WIDTH_JUMP,
        INNER_STROKE_SKIPPED,
        NEED_DRAWING,
        MIRROR_USED,
        SELECTION_FLICKER,
        VIEW_SWITCH_IN_SHOT,
        RIGHTS_EXCLUDED,
        BEND_SIDE_MISMATCH,
        FINGER_ORDER,
        LAYER_RULE_OVERRIDES_DEPTH,
        MESH_FLIP,
        MESH_COLLAPSE,
        DEFORM_STRETCH,
        JOINT_SEAM,
        JOINT_RING,
        ALPHA_HOLE,
        INK_OPEN_ALLOWED,
        INK_BOIL,
        LAYER_ORDER_DEPTH_CONFLICT,
        IMAGE_ANCHOR_ERROR,
        HAND_AXIS_MISMATCH,
        FILL_EDGE_UNINKED,
        ALPHA_FRINGE,
        INK_TOO_THIN,
        CORRECTIVE_NOT_APPROVED,
        POSE_FLIP_SUSPECT,
        GRIP_LAYER_MISMATCH,
        LANDMARK_SCALE,
        STYLE_TOLERANCE_LOOSENED,
        ART_APPROVAL_RESET,
        ART_FILE_TOO_LARGE,
        INK_OPEN_TOO_WIDE,
        RENDER_FAILED,
        PROJECT_LOCKED,
        REVISION_CONFLICT,
        REVISION_NOT_FOUND,
        PATCH_RESULT_INVALID,
    ];
}

/// Mức độ lỗi, cùng tập giá trị với hợp đồng `issue` của bộ khởi động.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "hybrid/")]
pub enum Severity {
    /// Ghi chú, không chặn.
    Note,
    /// Cần người duyệt bằng mắt hoặc quyết định.
    Review,
    /// Chặn chạy, duyệt và phát hành.
    Block,
}

/// Trạng thái của một phép kiểm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export, export_to = "hybrid/")]
pub enum CheckStatus {
    /// Đã chạy và đạt trong phạm vi đã kiểm.
    Validated,
    /// Chưa chạy. Không được hiểu là đạt.
    NotRun,
    /// Đã chạy, cần người duyệt.
    Review,
    /// Đã chạy, bài toán vô nghiệm với ràng buộc hiện tại.
    Infeasible,
    /// Đã chạy, thiếu tranh cho góc hoặc tư thế.
    NeedDrawing,
    /// Đã chạy và không đạt.
    Failed,
}

impl CheckStatus {
    /// Mọi trạng thái theo thứ hạng tăng dần.
    pub const ALL: [CheckStatus; 6] = [
        CheckStatus::NotRun,
        CheckStatus::Validated,
        CheckStatus::Review,
        CheckStatus::NeedDrawing,
        CheckStatus::Infeasible,
        CheckStatus::Failed,
    ];

    /// Tên trong JSON (`SCREAMING_SNAKE`).
    pub fn as_str(self) -> &'static str {
        match self {
            CheckStatus::NotRun => "NOT_RUN",
            CheckStatus::Validated => "VALIDATED",
            CheckStatus::Review => "REVIEW",
            CheckStatus::NeedDrawing => "NEED_DRAWING",
            CheckStatus::Infeasible => "INFEASIBLE",
            CheckStatus::Failed => "FAILED",
        }
    }

    /// Thứ tự gộp: giá trị lớn hơn lấn át khi tính huy hiệu chung.
    pub fn rank(self) -> u8 {
        match self {
            CheckStatus::NotRun => 0,
            CheckStatus::Validated => 1,
            CheckStatus::Review => 2,
            CheckStatus::NeedDrawing => 3,
            CheckStatus::Infeasible => 4,
            CheckStatus::Failed => 5,
        }
    }
}

/// Một lỗi hoặc cảnh báo có mã ổn định.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct Issue {
    /// Mã `SCREAMING_SNAKE` ổn định, xem [`codes`].
    pub code: String,
    pub severity: Severity,
    /// Thông báo tiếng Việt cho người dựng.
    pub message: String,
    /// ID của tài liệu, đối tượng hoặc đường dẫn trường liên quan, theo thứ tự từ ngoài vào trong.
    /// `ids[0]` luôn là tài liệu chứa lỗi (`take@1`, `hybrid/project.json`, …); lỗi của một cảnh
    /// trong manifest có `ids[1]` là `sceneId`.
    #[serde(default)]
    pub ids: Vec<String>,
    /// Tên phép kiểm đã phát hiện lỗi này (trùng `CheckRecord.name`). Rỗng khi lỗi chưa được ghi
    /// vào báo cáo; [`ValidationReport::record_as`] điền khi ghi.
    #[serde(default)]
    pub check: String,
    /// Khoảng tick nửa mở bị ảnh hưởng, nếu có.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub range: Option<TickRange>,
    /// Khung tệ nhất (chỉ số khung trên take), nếu có.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub worst_frame: Option<i64>,
    /// Bằng chứng: giá trị đo, ngưỡng, đường dẫn tệp hoặc ID bằng chứng.
    #[serde(default)]
    pub evidence: Vec<String>,
}

impl Issue {
    pub fn new(code: &str, severity: Severity, message: impl Into<String>) -> Self {
        Issue {
            code: code.to_string(),
            severity,
            message: message.into(),
            ids: Vec::new(),
            check: String::new(),
            range: None,
            worst_frame: None,
            evidence: Vec::new(),
        }
    }

    pub fn block(code: &str, message: impl Into<String>) -> Self {
        Issue::new(code, Severity::Block, message)
    }

    pub fn review(code: &str, message: impl Into<String>) -> Self {
        Issue::new(code, Severity::Review, message)
    }

    pub fn note(code: &str, message: impl Into<String>) -> Self {
        Issue::new(code, Severity::Note, message)
    }

    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.ids.push(id.into());
        self
    }

    pub fn ids<I: IntoIterator<Item = S>, S: Into<String>>(mut self, ids: I) -> Self {
        self.ids.extend(ids.into_iter().map(Into::into));
        self
    }

    pub fn range(mut self, range: TickRange) -> Self {
        self.range = Some(range);
        self
    }

    pub fn frame(mut self, frame: i64) -> Self {
        self.worst_frame = Some(frame);
        self
    }

    pub fn evidence(mut self, e: impl Into<String>) -> Self {
        self.evidence.push(e.into());
        self
    }
}

/// `CODE: thông báo [id1, id2]`, dùng cho log và cho `Result<_, String>` của `Host`.
impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)?;
        if !self.ids.is_empty() {
            write!(f, " [{}]", self.ids.join(", "))?;
        }
        Ok(())
    }
}

impl std::error::Error for Issue {}

impl From<Issue> for String {
    fn from(issue: Issue) -> String {
        issue.to_string()
    }
}

/// Kết quả của một phép kiểm có tên.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct CheckRecord {
    /// Tên phép kiểm, `SCREAMING_SNAKE`, ổn định.
    pub name: String,
    pub status: CheckStatus,
    /// Phạm vi đã kiểm hoặc lý do chưa chạy.
    pub detail: String,
    /// Số lỗi mà phép kiểm này phát hiện.
    pub issue_count: u32,
}

/// Báo cáo kiểm: danh sách phép kiểm và mọi lỗi tìm thấy.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct ValidationReport {
    pub checks: Vec<CheckRecord>,
    pub issues: Vec<Issue>,
}

/// Tóm tắt báo cáo để CLI và UI không phải tự xếp hạng lại trạng thái.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct ReportSummary {
    /// Huy hiệu chung; chỉ phản ánh các phép kiểm đã chạy.
    pub badge: CheckStatus,
    /// Tên các phép kiểm chưa chạy. Huy hiệu `VALIDATED` luôn phải đọc kèm danh sách này.
    pub not_run: Vec<String>,
    pub blocking: u32,
    pub review: u32,
    pub notes: u32,
}

impl ValidationReport {
    /// Ghi một phép kiểm đã chạy. Trạng thái suy từ mức độ lỗi nặng nhất:
    /// `block` → `FAILED`, `review` → `REVIEW`, còn lại → `VALIDATED`.
    pub fn record(&mut self, name: &str, detail: impl Into<String>, issues: Vec<Issue>) {
        let status = match issues.iter().map(|i| i.severity).max() {
            Some(Severity::Block) => CheckStatus::Failed,
            Some(Severity::Review) => CheckStatus::Review,
            _ => CheckStatus::Validated,
        };
        self.record_as(name, status, detail, issues);
    }

    /// Ghi một phép kiểm với trạng thái chỉ định (ví dụ `NEED_DRAWING`, `INFEASIBLE`).
    pub fn record_as(
        &mut self,
        name: &str,
        status: CheckStatus,
        detail: impl Into<String>,
        issues: Vec<Issue>,
    ) {
        self.checks.push(CheckRecord {
            name: name.to_string(),
            status,
            detail: detail.into(),
            issue_count: issues.len() as u32,
        });
        self.issues.extend(issues.into_iter().map(|mut i| {
            i.check = name.to_string();
            i
        }));
    }

    /// Ghi kết quả của một phép kiểm, THAY bản ghi cùng tên (và các lỗi của nó) nếu đã có. Bộ
    /// giải, camera và renderer dùng hàm này để thay các bản ghi `NOT_RUN` bằng kết quả thật;
    /// vị trí của phép kiểm trong báo cáo được giữ nguyên.
    pub fn set(
        &mut self,
        name: &str,
        status: CheckStatus,
        detail: impl Into<String>,
        issues: Vec<Issue>,
    ) {
        self.issues.retain(|i| i.check != name);
        let record = CheckRecord {
            name: name.to_string(),
            status,
            detail: detail.into(),
            issue_count: issues.len() as u32,
        };
        match self.checks.iter().position(|c| c.name == name) {
            Some(first) => {
                self.checks[first] = record;
                let mut seen = false;
                self.checks.retain(|c| c.name != name || !std::mem::replace(&mut seen, true));
            }
            None => self.checks.push(record),
        }
        self.issues.extend(issues.into_iter().map(|mut i| {
            i.check = name.to_string();
            i
        }));
    }

    /// Ghi `NOT_RUN` kèm lý do cho từng phép kiểm chưa có trong báo cáo; phép đã có giữ nguyên.
    pub fn mark_deferred(&mut self, deferred: &[(&str, &str)]) {
        for (name, reason) in deferred {
            if self.check(name).is_none() {
                self.not_run(name, *reason);
            }
        }
    }

    /// Các lỗi do phép kiểm `name` phát hiện.
    pub fn issues_of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Issue> {
        self.issues.iter().filter(move |i| i.check == name)
    }

    /// Tóm tắt: huy hiệu, phép chưa chạy và số lỗi theo mức.
    pub fn summary(&self) -> ReportSummary {
        let count = |s: Severity| self.issues.iter().filter(|i| i.severity == s).count() as u32;
        ReportSummary {
            badge: self.badge(),
            not_run: self.not_run_checks().into_iter().map(str::to_string).collect(),
            blocking: count(Severity::Block),
            review: count(Severity::Review),
            notes: count(Severity::Note),
        }
    }

    /// Ghi một phép kiểm chưa chạy kèm lý do.
    pub fn not_run(&mut self, name: &str, reason: impl Into<String>) {
        self.record_as(name, CheckStatus::NotRun, reason, Vec::new());
    }

    /// Huy hiệu chung, chỉ tính các phép kiểm đã chạy. `NOT_RUN` nếu chưa phép nào chạy.
    /// Luôn đọc kèm [`ValidationReport::not_run_checks`].
    pub fn badge(&self) -> CheckStatus {
        self.checks
            .iter()
            .map(|c| c.status)
            .max_by_key(|s| s.rank())
            .unwrap_or(CheckStatus::NotRun)
    }

    /// Tên các phép kiểm chưa chạy.
    pub fn not_run_checks(&self) -> Vec<&str> {
        self.checks
            .iter()
            .filter(|c| c.status == CheckStatus::NotRun)
            .map(|c| c.name.as_str())
            .collect()
    }

    pub fn has_blocking(&self) -> bool {
        self.issues.iter().any(|i| i.severity == Severity::Block)
    }

    pub fn has_code(&self, code: &str) -> bool {
        self.issues.iter().any(|i| i.code == code)
    }

    pub fn check(&self, name: &str) -> Option<&CheckRecord> {
        self.checks.iter().find(|c| c.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Tick;
    use std::collections::BTreeSet;

    #[test]
    fn codes_are_screaming_snake_and_unique() {
        let set: BTreeSet<_> = codes::ALL.iter().collect();
        assert_eq!(set.len(), codes::ALL.len());
        for c in codes::ALL {
            assert!(!c.is_empty() && !c.starts_with('_') && !c.ends_with('_'));
            assert!(c
                .chars()
                .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_'));
        }
    }

    #[test]
    fn issue_json_shape() {
        let i = Issue::block(codes::BAD_RANGE, "Khoảng đảo")
            .ids(["handoff", "c1"])
            .range(TickRange::new(Tick(72_000), Tick(96_000)))
            .frame(42)
            .evidence("start=96000 end=72000");
        let v = serde_json::to_value(&i).unwrap();
        assert_eq!(v["code"], "BAD_RANGE");
        assert_eq!(v["severity"], "block");
        assert_eq!(v["worstFrame"], 42);
        assert_eq!(v["range"]["start"], 72_000);
        let back: Issue = serde_json::from_value(v).unwrap();
        assert_eq!(back, i);
        let bare = serde_json::to_value(Issue::note(codes::SHOT_GAP, "x")).unwrap();
        assert!(bare.get("range").is_none() && bare.get("worstFrame").is_none());
        assert_eq!(
            serde_json::to_string(&CheckStatus::NeedDrawing).unwrap(),
            "\"NEED_DRAWING\""
        );
        assert_eq!(
            serde_json::to_string(&CheckStatus::NotRun).unwrap(),
            "\"NOT_RUN\""
        );
    }

    #[test]
    fn badge_reflects_only_run_checks() {
        let mut r = ValidationReport::default();
        assert_eq!(r.badge(), CheckStatus::NotRun);
        r.not_run("IK_REACH", "Chưa có bộ giải 3D");
        assert_eq!(r.badge(), CheckStatus::NotRun);
        r.record("UNIQUE_IDS", "2 tài liệu", vec![]);
        assert_eq!(r.badge(), CheckStatus::Validated);
        assert_eq!(r.not_run_checks(), vec!["IK_REACH"]);
        r.record("RIGHTS", "1 tài sản", vec![Issue::review(codes::RIGHTS_UNKNOWN, "?")]);
        assert_eq!(r.badge(), CheckStatus::Review);
        r.record_as("VIEWS", CheckStatus::NeedDrawing, "", vec![]);
        assert_eq!(r.badge(), CheckStatus::NeedDrawing);
        r.record("RANGES", "", vec![Issue::block(codes::BAD_RANGE, "x")]);
        assert_eq!(r.badge(), CheckStatus::Failed);
        assert!(r.has_blocking() && r.has_code("BAD_RANGE") && !r.has_code("KEY_ORDER"));
        assert_eq!(r.check("RANGES").unwrap().issue_count, 1);
        assert_eq!(r.check("RIGHTS").unwrap().status, CheckStatus::Review);
        // Mỗi lỗi mang tên phép kiểm đã ghi nó.
        assert_eq!(r.issues[0].check, "RIGHTS");
        assert_eq!(r.issues_of("RANGES").count(), 1);
        let s = r.summary();
        assert_eq!((s.badge, s.blocking, s.review, s.notes), (CheckStatus::Failed, 1, 1, 0));
        assert_eq!(s.not_run, vec!["IK_REACH"]);
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["badge"], "FAILED");
        assert_eq!(v["notRun"][0], "IK_REACH");
    }

    #[test]
    fn set_replaces_a_not_run_record_in_place() {
        let mut r = ValidationReport::default();
        r.record("UNIQUE_IDS", "", vec![]);
        r.mark_deferred(&[("IK_REACH", "Chưa có bộ giải"), ("FOOT_LOCK", "Chưa có bộ giải")]);
        assert_eq!(r.not_run_checks(), vec!["IK_REACH", "FOOT_LOCK"]);
        // Bộ giải ghi kết quả thật: bản ghi NOT_RUN bị thay, không nhân đôi.
        let found = vec![Issue::block(codes::BONE_LENGTH, "x").id("lan")];
        r.set("IK_REACH", CheckStatus::Infeasible, "2 chi", found);
        assert_eq!(r.checks.iter().filter(|c| c.name == "IK_REACH").count(), 1);
        assert_eq!(r.check("IK_REACH").unwrap().status, CheckStatus::Infeasible);
        assert_eq!(r.checks[1].name, "IK_REACH");
        assert_eq!(r.not_run_checks(), vec!["FOOT_LOCK"]);
        assert_eq!(r.badge(), CheckStatus::Infeasible);
        // Chạy lại: lỗi cũ của phép kiểm bị gỡ cùng bản ghi cũ.
        r.set("IK_REACH", CheckStatus::Validated, "2 chi", vec![]);
        assert!(r.issues.is_empty());
        assert_eq!(r.badge(), CheckStatus::Validated);
        // mark_deferred không ghi đè phép đã có kết quả.
        r.mark_deferred(&[("IK_REACH", "lý do cũ"), ("PROJECTION", "Chưa có camera")]);
        assert_eq!(r.check("IK_REACH").unwrap().status, CheckStatus::Validated);
        assert_eq!(r.not_run_checks(), vec!["FOOT_LOCK", "PROJECTION"]);
        // Bản ghi trùng tên do `record` thêm vào cũng được gộp lại khi `set`.
        r.record("UNIQUE_IDS", "lần hai", vec![Issue::block(codes::DUPLICATE_ID, "x")]);
        r.set("UNIQUE_IDS", CheckStatus::Validated, "gộp", vec![]);
        assert_eq!(r.checks.iter().filter(|c| c.name == "UNIQUE_IDS").count(), 1);
        assert!(r.issues.is_empty());
    }

    #[test]
    fn issue_is_an_error_with_readable_text() {
        let i = Issue::block(codes::BAD_RANGE, "Khoảng đảo").ids(["take@1", "c1"]);
        assert_eq!(i.to_string(), "BAD_RANGE: Khoảng đảo [take@1, c1]");
        assert_eq!(Issue::note(codes::SHOT_GAP, "x").to_string(), "SHOT_GAP: x");
        let as_string: String = i.clone().into();
        assert_eq!(as_string, i.to_string());
        let boxed: Box<dyn std::error::Error> = Box::new(i);
        assert!(boxed.to_string().starts_with("BAD_RANGE"));
        for s in CheckStatus::ALL {
            assert_eq!(serde_json::to_string(&s).unwrap(), format!("\"{}\"", s.as_str()));
        }
        assert!(CheckStatus::ALL.windows(2).all(|w| w[0].rank() < w[1].rank()));
    }
}
