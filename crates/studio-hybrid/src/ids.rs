//! Định danh, tham chiếu có phiên bản và digest.
//!
//! - [`DocRef`] là tham chiếu logic `id@version` giữa các tài liệu.
//! - [`Pin`] ghim `{id, version, digest}` trong manifest; digest là địa chỉ trong kho đối tượng.
//! - [`SocketRef`] trỏ tới một socket của một thực thể trong take (`chủ.socket`).
//! - ID có hậu tố `.L` / `.R` chỉ bên trái / phải THEO CƠ THỂ.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use ts_rs::TS;

/// SHA-256 dạng 64 ký tự hex thường.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(with = "String"))]
#[ts(export, export_to = "hybrid/", type = "string")]
pub struct Digest(String);

impl Digest {
    /// Nhận chuỗi 64 ký tự hex thường; ngược lại trả `None`.
    pub fn parse(s: &str) -> Option<Digest> {
        (s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
            .then(|| Digest(s.to_string()))
    }

    pub(crate) fn from_hex_unchecked(hex: String) -> Digest {
        Digest(hex)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for Digest {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Digest {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Digest::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!("digest phải là 64 ký tự hex thường, nhận '{s}'"))
        })
    }
}

/// Tham chiếu logic tới một tài liệu có phiên bản, viết tắt `id@version`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct DocRef {
    pub id: String,
    pub version: u32,
}

impl DocRef {
    pub fn new(id: impl Into<String>, version: u32) -> Self {
        DocRef {
            id: id.into(),
            version,
        }
    }

    /// Đọc `id@version`, ví dụ `lan@1`. ID không được rỗng hay chứa `@`.
    pub fn parse(s: &str) -> Option<DocRef> {
        let (id, version) = s.rsplit_once('@')?;
        if id.is_empty() || id.contains('@') {
            return None;
        }
        let ok = !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit());
        ok.then(|| version.parse().ok())
            .flatten()
            .map(|v| DocRef::new(id, v))
    }

    /// Đọc `id@version.thành.phần`, ví dụ `lan@1.grip.R` → (`lan@1`, `grip.R`).
    pub fn parse_member(s: &str) -> Option<(DocRef, String)> {
        let (id, rest) = s.split_once('@')?;
        let (version, member) = rest.split_once('.')?;
        if member.is_empty() {
            return None;
        }
        DocRef::parse(&format!("{id}@{version}")).map(|r| (r, member.to_string()))
    }
}

impl fmt::Display for DocRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.id, self.version)
    }
}

/// Ghim một phiên bản tài liệu bằng digest của JSON chuẩn.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct Pin {
    pub id: String,
    pub version: u32,
    pub digest: Digest,
}

impl Pin {
    pub fn doc_ref(&self) -> DocRef {
        DocRef::new(self.id.clone(), self.version)
    }

    pub fn matches(&self, r: &DocRef) -> bool {
        self.id == r.id && self.version == r.version
    }
}

impl fmt::Display for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.id, self.version)
    }
}

/// Socket của một thực thể trong take: `owner` là ID diễn viên hoặc đạo cụ trong take.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct SocketRef {
    pub owner: String,
    pub socket: String,
}

impl SocketRef {
    pub fn new(owner: impl Into<String>, socket: impl Into<String>) -> Self {
        SocketRef {
            owner: owner.into(),
            socket: socket.into(),
        }
    }
}

impl fmt::Display for SocketRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.owner, self.socket)
    }
}

/// Bên cơ thể suy từ hậu tố ID: `.L` là trái, `.R` là phải. Không suy từ vị trí trên màn hình.
pub fn side_suffix(id: &str) -> Option<crate::model::BodySide> {
    use crate::model::BodySide;
    match id.rsplit('.').next() {
        Some("L") if id.contains('.') => Some(BodySide::Left),
        Some("R") if id.contains('.') => Some(BodySide::Right),
        _ => None,
    }
}

/// Độ dài tối đa của một ID dùng làm thành phần đường dẫn.
pub const PATH_SEGMENT_MAX: usize = 64;

/// Tên thiết bị dành riêng của Windows (không phân biệt hoa thường, kể cả khi có phần mở rộng).
const WINDOWS_RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// ID có dùng được làm MỘT thành phần đường dẫn trên mọi hệ điều hành không: chỉ gồm
/// `[A-Za-z0-9._@-]`, không rỗng, không bắt đầu bằng `.`, không kết thúc bằng `.`, không là tên
/// dành riêng của Windows và không dài quá [`PATH_SEGMENT_MAX`]. Trả lý do khi không dùng được.
pub fn path_segment_problem(id: &str) -> Option<&'static str> {
    if id.is_empty() {
        return Some("rỗng");
    }
    if id.len() > PATH_SEGMENT_MAX {
        return Some("dài quá 64 ký tự");
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | '-'))
    {
        return Some("có ký tự ngoài [A-Za-z0-9._@-]");
    }
    if id.starts_with('.') || id.ends_with('.') {
        return Some("bắt đầu hoặc kết thúc bằng dấu chấm");
    }
    let stem = id.split('.').next().unwrap_or(id).to_ascii_uppercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        return Some("là tên dành riêng của Windows");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BodySide;

    #[test]
    fn digest_is_strict() {
        let hex = "ab".repeat(32);
        assert_eq!(Digest::parse(&hex).unwrap().as_str(), hex);
        assert!(Digest::parse("PENDING").is_none());
        assert!(Digest::parse(&"AB".repeat(32)).is_none());
        assert!(Digest::parse(&"ab".repeat(31)).is_none());
        assert!(serde_json::from_str::<Digest>("\"PENDING\"").is_err());
        let d: Digest = serde_json::from_str(&format!("\"{hex}\"")).unwrap();
        assert_eq!(serde_json::to_string(&d).unwrap(), format!("\"{hex}\""));
    }

    #[test]
    fn doc_ref_parsing() {
        assert_eq!(DocRef::parse("lan@1"), Some(DocRef::new("lan", 1)));
        assert_eq!(DocRef::parse("lan.art@12"), Some(DocRef::new("lan.art", 12)));
        assert_eq!(DocRef::new("box", 3).to_string(), "box@3");
        for bad in ["lan", "@1", "lan@", "lan@x", "lan@-1", "a@b@1", "lan@1.5"] {
            assert!(DocRef::parse(bad).is_none(), "{bad}");
        }
        assert_eq!(
            DocRef::parse_member("lan@1.grip.R"),
            Some((DocRef::new("lan", 1), "grip.R".to_string()))
        );
        assert_eq!(
            DocRef::parse_member("box@1.world_curve"),
            Some((DocRef::new("box", 1), "world_curve".to_string()))
        );
        assert!(DocRef::parse_member("lan@1").is_none());
        assert!(DocRef::parse_member("lan@1.").is_none());
        assert!(DocRef::parse_member("audio").is_none());
    }

    #[test]
    fn side_comes_from_body_suffix() {
        assert_eq!(side_suffix("grip.R"), Some(BodySide::Right));
        assert_eq!(side_suffix("wrist.L"), Some(BodySide::Left));
        assert_eq!(side_suffix("spine"), None);
        assert_eq!(side_suffix("R"), None);
        assert_eq!(side_suffix("box.left"), None);
        assert_eq!(SocketRef::new("lan", "grip.R").to_string(), "lan.grip.R");
    }

    #[test]
    fn pin_matches_doc_ref() {
        let pin = Pin {
            id: "lan".into(),
            version: 1,
            digest: Digest::parse(&"0".repeat(64)).unwrap(),
        };
        assert!(pin.matches(&DocRef::new("lan", 1)) && !pin.matches(&DocRef::new("lan", 2)));
        assert_eq!(pin.doc_ref().to_string(), pin.to_string());
        assert!(serde_json::from_str::<Pin>(r#"{"id":"a","version":1,"digest":"x"}"#).is_err());
    }

    #[test]
    fn path_segments_reject_traversal_and_reserved_names() {
        for ok in ["handoff", "t03-ink_tall@1", "s01", "a.b-c_d"] {
            assert_eq!(path_segment_problem(ok), None, "{ok}");
        }
        for bad in [
            "",
            ".",
            "..",
            "../../../../project",
            ".hidden",
            "a/b",
            "a\\b",
            "a:b",
            "x*",
            "end.",
            "CON",
            "nul.txt",
            "Lpt1",
            "cảnh",
            "a b",
        ] {
            assert!(path_segment_problem(bad).is_some(), "{bad}");
        }
        assert!(path_segment_problem(&"a".repeat(65)).is_some());
        assert!(path_segment_problem(&"a".repeat(64)).is_none());
    }
}
