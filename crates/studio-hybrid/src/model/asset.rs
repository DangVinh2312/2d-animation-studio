//! `Asset` (nguồn, digest, quyền theo từng mục đích) và `Style` (luật nét).
use super::common::Approval;
use crate::ids::{Digest, DocRef};

choice!(
    /// Trạng thái của một quyền. `unknown` được giữ riêng cho từng mục đích, không suy ra `yes`.
    "snake_case" pub enum RightState { Yes, No, Unknown }
);

choice!(
    /// Mục đích sử dụng cần kiểm quyền riêng.
    "snake_case" pub enum RightPurpose {
        /// Biến đổi, sửa tranh.
        Adapt,
        /// Phát hành trong phim thương mại.
        CommercialFilm,
        /// Chia sẻ tệp nguồn.
        RedistributeSource,
        /// Gửi qua dịch vụ suy luận bên ngoài.
        ExternalInference,
        /// Dùng để huấn luyện mô hình.
        Train,
    }
);

impl RightPurpose {
    pub const ALL: [RightPurpose; 5] = [
        RightPurpose::Adapt,
        RightPurpose::CommercialFilm,
        RightPurpose::RedistributeSource,
        RightPurpose::ExternalInference,
        RightPurpose::Train,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RightPurpose::Adapt => "adapt",
            RightPurpose::CommercialFilm => "commercial_film",
            RightPurpose::RedistributeSource => "redistribute_source",
            RightPurpose::ExternalInference => "external_inference",
            RightPurpose::Train => "train",
        }
    }
}

model!(
    /// Quyền theo từng mục đích.
    pub struct Rights {
        pub adapt: RightState,
        pub commercial_film: RightState,
        pub redistribute_source: RightState,
        pub external_inference: RightState,
        pub train: RightState,
    }
);

impl Rights {
    pub fn state(&self, purpose: RightPurpose) -> RightState {
        match purpose {
            RightPurpose::Adapt => self.adapt,
            RightPurpose::CommercialFilm => self.commercial_film,
            RightPurpose::RedistributeSource => self.redistribute_source,
            RightPurpose::ExternalInference => self.external_inference,
            RightPurpose::Train => self.train,
        }
    }
}

model!(
    /// Tài sản nguồn có phiên bản: tệp gốc, tác giả, quyền và trạng thái duyệt.
    pub struct Asset {
        pub id: String,
        pub version: u32,
        pub author: String,
        /// Đường dẫn tương đối hoặc mô tả nguồn.
        pub source: String,
        /// SHA-256 của tệp nguồn. Bỏ trống khi còn nháp (`PENDING` trong hợp đồng của bộ khởi động).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub sha256: Option<Digest>,
        pub license_evidence: String,
        pub attribution: String,
        /// Ngày lấy nguồn, dạng `YYYY-MM-DD`, nếu biết.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub acquired: Option<String>,
        pub rights: Rights,
        pub approval: Approval,
        #[serde(default)]
        pub tags: Vec<String>,
        /// Chủ sở hữu quyền (người hoặc tổ chức).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub rights_holder: Option<String>,
        /// Mã hoặc tên giấy phép, ví dụ `project-owned`, `CC0-1.0`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub license: Option<String>,
    }
);

impl Asset {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }
}

model!(
    /// Miền bề rộng nét ngoài và nét trong (pixel ở `referenceHeightPx`).
    pub struct StrokeWidths {
        pub outer: [f64; 2],
        pub inner: [f64; 2],
    }
);

model!(
    /// Ngưỡng kiểm nét, tính theo bề rộng nét cục bộ `w`.
    pub struct InkTolerances {
        /// Hở tối đa tại mối phải liền, theo `w`.
        pub gap_w: f64,
        /// Lệch tiếp tuyến tối đa tại mối nối (độ).
        pub tangent_deg: f64,
        /// Nhảy bề rộng tối đa tại mối nối (tỷ lệ).
        pub width_jump: f64,
        /// Rung pháp tuyến tối đa sau bù chuyển động, theo `w`.
        pub boil_w: f64,
    }
);

impl Default for InkTolerances {
    fn default() -> Self {
        InkTolerances {
            gap_w: 0.5,
            tangent_deg: 15.0,
            width_jump: 0.25,
            boil_w: 0.5,
        }
    }
}

model!(
    /// Phong cách nét có phiên bản.
    pub struct Style {
        pub id: String,
        pub version: u32,
        pub reference_height_px: f64,
        pub width_px: StrokeWidths,
        /// Tên các đầu nét được phép hở.
        #[serde(default)]
        pub open_allowed: Vec<String>,
        /// Điều cấm, ví dụ `joint_ring`, `double_face`.
        #[serde(default)]
        pub forbidden: Vec<String>,
        #[serde(default)]
        pub identity_exceptions: Vec<String>,
        /// Các nhịp giữ hình cho phép, tính bằng số khung.
        pub exposure_frames: Vec<u32>,
        #[serde(default)]
        pub tolerances: InkTolerances,
        pub approval: Approval,
        /// Màu nét `#rrggbb`; bỏ trống là `#1c1c1c`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub ink_color: Option<String>,
        /// Nhóm nét trong (`Stroke.class`) được phép vẽ; nét `inner` khác bị bỏ qua.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<String>>", optional)]
        pub inner_allowed: Vec<String>,
    }
);

/// Màu nét mặc định khi phong cách không nêu `inkColor`.
pub const DEFAULT_INK_COLOR: &str = "#1c1c1c";

/// Màu dạng `#rrggbb` (chữ thường hoặc hoa) có hợp lệ không.
pub fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Style {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }

    /// Màu nét thực dùng.
    pub fn ink(&self) -> &str {
        self.ink_color.as_deref().unwrap_or(DEFAULT_INK_COLOR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rights_are_per_purpose() {
        let r = Rights {
            adapt: RightState::Yes,
            commercial_film: RightState::Unknown,
            redistribute_source: RightState::No,
            external_inference: RightState::Unknown,
            train: RightState::No,
        };
        assert_eq!(r.state(RightPurpose::Adapt), RightState::Yes);
        assert_eq!(r.state(RightPurpose::Train), RightState::No);
        assert_eq!(r.state(RightPurpose::CommercialFilm), RightState::Unknown);
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["redistributeSource"], "no");
        for p in RightPurpose::ALL {
            assert_eq!(serde_json::to_value(p).unwrap(), p.as_str());
        }
    }

    #[test]
    fn style_defaults_follow_spec_thresholds() {
        let s: Style = crate::canon::from_str_strict(
            r#"{"id":"ink","version":1,"referenceHeightPx":800,
                "widthPx":{"outer":[3,5],"inner":[1,3]},
                "exposureFrames":[1,2,3,6],"approval":"draft"}"#,
        )
        .unwrap();
        assert_eq!(s.tolerances, InkTolerances::default());
        assert_eq!(
            (s.tolerances.gap_w, s.tolerances.tangent_deg, s.tolerances.width_jump),
            (0.5, 15.0, 0.25)
        );
        assert_eq!(s.doc_ref().to_string(), "ink@1");
    }
}
