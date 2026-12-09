//! `Patch`, `IssueTicket`, `DrawingRequest`, `AgentResult`: trao đổi giữa agent, người duyệt và engine.
use super::drawing::DrawingDomain;
use super::shot::LayerRef;
use super::take::LockTarget;
use crate::clock::TickRange;
use crate::ids::{Digest, DocRef};
use crate::issue::{CheckStatus, Issue, Severity};
use crate::math::{Transform, Vec3};

choice!(
    /// Trạng thái của bản vá. `verified` chỉ đặt sau khi các phép kiểm của bản vá đã chạy.
    "snake_case" pub enum PatchStatus { Proposed, Verified, Rejected }
);

tagged!(
    /// Phép đổi của bản vá.
    pub enum PatchOp {
        /// Nâng cung đường vật dọc `axis` (hệ thế giới): tại khung `t` với `i < t < j − 1` của
        /// khoảng `[i, j)`, cộng `delta · sin²(π (t − i) / (j − i − 1))`. Hai khung biên `i` và
        /// `j − 1` giữ nguyên. Cùng công thức với `offset_arc_y` của bài thử trao hộp.
        OffsetPropArc { prop: String, axis: Vec3, delta: f64 },
        /// Như trên cho đường root của diễn viên.
        OffsetRootArc {
            actor: String,
            axis: Vec3,
            delta: f64,
        },
        /// Đổi khoảng của một tiếp xúc.
        SetContactRange { contact: String, range: TickRange },
        /// Đổi offset của một tiếp xúc.
        SetContactOffset { contact: String, offset: Transform },
        /// Thay tranh của một vùng.
        ReplaceDrawing {
            owner: String,
            region: String,
            from: DocRef,
            to: DocRef,
        },
        /// Đổi thứ tự che giữa hai lớp trong một shot.
        ReorderLayers {
            shot: String,
            front: LayerRef,
            behind: LayerRef,
        },
        /// Phép đổi chưa được engine mô hình hóa; chỉ để lưu đề xuất, không áp được.
        Other {
            operation: String,
            before: String,
            after: String,
        },
    }
);

choice!(
    /// Tài liệu mà một phép đổi sửa; `Patch.baseHash` là digest hiện hành của đúng tài liệu này.
    "snake_case" pub enum PatchBase {
        /// Take (đường vật, đường root, tiếp xúc).
        Take,
        /// Đối tượng cảnh `HybridScene` trong manifest (shot, thứ tự lớp).
        Scene,
        /// Tài liệu tranh đang bị thay (`from`).
        Drawing,
    }
);

impl PatchOp {
    /// Tài liệu mà phép đổi sửa. `None` với phép chưa được mô hình hóa (`other`).
    pub fn base(&self) -> Option<PatchBase> {
        match self {
            PatchOp::OffsetPropArc { .. }
            | PatchOp::OffsetRootArc { .. }
            | PatchOp::SetContactRange { .. }
            | PatchOp::SetContactOffset { .. } => Some(PatchBase::Take),
            PatchOp::ReorderLayers { .. } => Some(PatchBase::Scene),
            PatchOp::ReplaceDrawing { .. } => Some(PatchBase::Drawing),
            PatchOp::Other { .. } => None,
        }
    }

    /// ID các thực thể mà phép đổi chạm vào (đạo cụ, diễn viên, tiếp xúc, shot, chủ lớp, tranh).
    pub fn touched_ids(&self) -> Vec<&str> {
        match self {
            PatchOp::OffsetPropArc { prop, .. } => vec![prop],
            PatchOp::OffsetRootArc { actor, .. } => vec![actor],
            PatchOp::SetContactRange { contact, .. }
            | PatchOp::SetContactOffset { contact, .. } => vec![contact],
            PatchOp::ReplaceDrawing {
                owner, from, to, ..
            } => vec![owner, &from.id, &to.id],
            PatchOp::ReorderLayers {
                shot,
                front,
                behind,
            } => vec![shot, &front.owner, &behind.owner],
            PatchOp::Other { .. } => vec![],
        }
    }
}

model!(
    /// Bản vá có phạm vi. Áp chỉ khi `baseHash` trùng digest hiện hành của tài liệu bị sửa, phép
    /// đổi nằm trong `range`, không chạm khóa của take và không chạm mục trong `protect`.
    pub struct Patch {
        pub id: String,
        /// Digest hiện hành của tài liệu mà phép đổi sửa (xem [`PatchOp::base`]): take cho phép
        /// đổi chuyển động, đối tượng cảnh trong manifest cho `reorder_layers`, tranh `from` cho
        /// `replace_drawing`. Bỏ trống là chưa ghim (`PENDING`), không áp được.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub base_hash: Option<Digest>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub take: Option<DocRef>,
        /// ID phiếu lỗi mà bản vá xử lý.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub issue: Option<String>,
        pub range: TickRange,
        /// Các nút bị đổi; phải có ít nhất một.
        pub targets: Vec<String>,
        /// Các thứ bản vá cam kết giữ nguyên, cùng kiểu với đích khóa. Phép đổi chạm một mục ở đây
        /// là bản vá tự mâu thuẫn và bị từ chối bằng `PATCH_LOCKED`. Phần ngoài `range` và các
        /// khóa của take luôn được bảo vệ, không cần liệt kê.
        #[serde(default)]
        pub protect: Vec<LockTarget>,
        pub op: PatchOp,
        #[serde(default)]
        pub evidence: Vec<String>,
        /// Các phép kiểm phải chạy trước khi duyệt; phải có ít nhất một.
        pub tests: Vec<String>,
        pub rollback: String,
        pub status: PatchStatus,
        /// Người hoặc agent đề xuất bản vá.
        #[serde(default)]
        pub author: String,
    }
);

model!(
    /// Phiếu lỗi ở mức sản xuất (hợp đồng `issue` của bộ khởi động).
    pub struct IssueTicket {
        pub id: String,
        pub take: DocRef,
        pub range: TickRange,
        #[ts(type = "number")]
        pub worst_frame: i64,
        pub severity: Severity,
        pub kind: String,
        pub target: String,
        pub observed: String,
        pub expected: String,
        #[serde(default)]
        pub evidence: Vec<String>,
        #[serde(default)]
        pub hypotheses: Vec<String>,
        pub next_check: String,
    }
);

impl IssueTicket {
    /// Chuyển thành [`Issue`] để gộp vào báo cáo; `kind` thành mã viết hoa.
    pub fn to_issue(&self) -> Issue {
        let code: String = self
            .kind
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        let mut issue = Issue::new(
            &code,
            self.severity,
            format!("{} Mong đợi: {}", self.observed, self.expected),
        )
        .ids([self.id.clone(), self.take.to_string(), self.target.clone()])
        .range(self.range)
        .frame(self.worst_frame);
        issue.evidence = self.evidence.clone();
        issue
    }
}

model!(
    /// Phiếu yêu cầu vẽ bổ sung cho góc hoặc tư thế ngoài miền.
    pub struct DrawingRequest {
        pub id: String,
        pub character: DocRef,
        pub range: TickRange,
        /// Mô tả góc bằng lời cho họa sĩ.
        pub view: String,
        /// Miền góc và tư thế cần phủ, nếu đã tính được.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub domain: Option<DrawingDomain>,
        /// Mốc phải khớp sau chiếu; ít nhất một.
        pub anchors: Vec<String>,
        #[serde(default)]
        pub preserve: Vec<String>,
        /// Các lớp phải giao riêng; ít nhất một.
        pub layers: Vec<String>,
        #[serde(default)]
        pub unknowns: Vec<String>,
        pub acceptance: Vec<String>,
        /// Khung đại diện (đầu, giữa, tệ nhất, cuối) để họa sĩ xem.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<i32>>", optional)]
        pub frames: Vec<i64>,
        /// Bằng chứng đo: góc nhìn, góc khớp, shot, góc tranh gần nhất.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<String>>", optional)]
        pub evidence: Vec<String>,
    }
);

choice!(
    /// Trạng thái kết quả của agent (hợp đồng `agent-result`).
    "SCREAMING_SNAKE_CASE" pub enum AgentStatus {
        Proposed,
        Review,
        NeedDrawing,
        Infeasible,
        Blocked,
        Validated,
    }
);

model!(
    /// Một phép kiểm trong kết quả của agent.
    pub struct AgentCheck {
        pub name: String,
        pub status: CheckStatus,
        pub detail: String,
    }
);

model!(
    /// Vỏ kết quả của agent cho 12 quy trình. `payload` được kiểm riêng theo tác vụ.
    pub struct AgentResult {
        pub task: String,
        pub status: AgentStatus,
        #[serde(default)]
        pub sources: Vec<String>,
        #[serde(default)]
        pub evidence: Vec<String>,
        #[serde(default)]
        pub assumptions: Vec<String>,
        #[serde(default)]
        pub unknowns: Vec<String>,
        #[ts(type = "Record<string, unknown>")]
        pub payload: serde_json::Map<String, serde_json::Value>,
        #[serde(default)]
        pub checks: Vec<AgentCheck>,
    }
);

impl AgentResult {
    /// `VALIDATED` chỉ hợp lệ khi có ít nhất một phép kiểm và mọi phép kiểm đều `VALIDATED`.
    pub fn validated_claim_is_supported(&self) -> bool {
        self.status != AgentStatus::Validated
            || (!self.checks.is_empty()
                && self
                    .checks
                    .iter()
                    .all(|c| c.status == CheckStatus::Validated))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Tick;

    #[test]
    fn patch_ops_are_tagged() {
        let op = PatchOp::OffsetPropArc {
            prop: "box".into(),
            axis: Vec3::Z,
            delta: 0.045,
        };
        let v = serde_json::to_value(&op).unwrap();
        assert_eq!(v["kind"], "offset_prop_arc");
        assert_eq!(serde_json::from_value::<PatchOp>(v).unwrap(), op);
        let other: PatchOp = serde_json::from_str(
            r#"{"kind":"other","operation":"reorder_mask","before":"behind_box","after":"ahead_of_box"}"#,
        )
        .unwrap();
        assert!(matches!(other, PatchOp::Other { .. }));
        assert_eq!(
            serde_json::to_string(&AgentStatus::NeedDrawing).unwrap(),
            "\"NEED_DRAWING\""
        );
    }

    #[test]
    fn validated_needs_run_checks() {
        let mut r = AgentResult {
            task: "06-contact".into(),
            status: AgentStatus::Validated,
            sources: vec![],
            evidence: vec![],
            assumptions: vec![],
            unknowns: vec![],
            payload: serde_json::Map::new(),
            checks: vec![],
        };
        assert!(!r.validated_claim_is_supported());
        r.checks.push(AgentCheck {
            name: "render".into(),
            status: CheckStatus::NotRun,
            detail: String::new(),
        });
        assert!(!r.validated_claim_is_supported());
        r.checks[0].status = CheckStatus::Validated;
        assert!(r.validated_claim_is_supported());
        r.status = AgentStatus::Review;
        r.checks.clear();
        assert!(r.validated_claim_is_supported());
    }

    #[test]
    fn ticket_becomes_issue() {
        let t = IssueTicket {
            id: "demo-001".into(),
            take: DocRef::new("handoff", 1),
            range: TickRange::new(Tick(72_000), Tick(96_000)),
            worst_frame: 42,
            severity: Severity::Review,
            kind: "visibility".into(),
            target: "minh.hand.L".into(),
            observed: "Ngón bị hộp che.".into(),
            expected: "Ngón trước nằm trên cạnh hộp.".into(),
            evidence: vec![],
            hypotheses: vec![],
            next_check: String::new(),
        };
        let i = t.to_issue();
        assert_eq!(i.code, "VISIBILITY");
        assert_eq!(i.worst_frame, Some(42));
        assert_eq!(i.ids, vec!["demo-001", "handoff@1", "minh.hand.L"]);
    }
}
