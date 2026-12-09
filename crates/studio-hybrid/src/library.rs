//! Tập tài liệu đã nạp vào bộ nhớ để kiểm và giải: thư viện và gói dự án.
use crate::canon;
use crate::ids::{DocRef, Pin, SocketRef};
use crate::math::Transform;
use crate::model::{
    Asset, Character, Drawing, DrawingDraft, Entity, HybridManifest, Prop, PropSocket, Socket,
    Style, Take,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Tài liệu có phiên bản: tự biết `id@version` của mình, nên ghim không thể lệch với nội dung.
pub trait Versioned {
    fn doc_ref(&self) -> DocRef;
}

macro_rules! versioned {
    ($($ty:ty),*) => {
        $(impl Versioned for $ty {
            fn doc_ref(&self) -> DocRef {
                DocRef::new(self.id.clone(), self.version)
            }
        })*
    };
}
versioned!(Take, Character, Prop, Drawing, Style, Asset, DrawingDraft);

/// Các tài liệu có phiên bản đã nạp. Tra cứu theo `id@version`, duyệt tuyến tính và tất định.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct Library {
    #[serde(default)]
    pub characters: Vec<Character>,
    #[serde(default)]
    pub props: Vec<Prop>,
    #[serde(default)]
    pub styles: Vec<Style>,
    #[serde(default)]
    pub drawings: Vec<Drawing>,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// Socket đã phân giải từ một [`SocketRef`] của take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ResolvedSocket<'a> {
    /// Socket trên bộ xương của nhân vật; biến đổi thế giới cần lời giải FK của diễn viên.
    Actor {
        character: &'a Character,
        socket: &'a Socket,
    },
    /// Socket trên đạo cụ; biến đổi thế giới là `prop_world ∘ local()` với socket trên thân cố
    /// định. Socket trên bộ phận có bản lề cần góc tại tick: dùng
    /// [`crate::query::prop_socket_transform`] hoặc [`Prop::socket_local_at`].
    Prop {
        prop: &'a Prop,
        socket: &'a PropSocket,
    },
}

impl ResolvedSocket<'_> {
    /// Biến đổi của socket trong hệ của khớp cha (nhân vật) hoặc hệ đạo cụ ở tư thế nghỉ.
    pub fn local(&self) -> Transform {
        match self {
            ResolvedSocket::Actor { socket, .. } => Transform::new(socket.offset, socket.rotation),
            ResolvedSocket::Prop { socket, .. } => Transform::new(socket.offset, socket.rotation),
        }
    }
}

impl Library {
    pub fn character(&self, r: &DocRef) -> Option<&Character> {
        self.characters
            .iter()
            .find(|d| d.id == r.id && d.version == r.version)
    }

    pub fn prop(&self, r: &DocRef) -> Option<&Prop> {
        self.props
            .iter()
            .find(|d| d.id == r.id && d.version == r.version)
    }

    pub fn style(&self, r: &DocRef) -> Option<&Style> {
        self.styles
            .iter()
            .find(|d| d.id == r.id && d.version == r.version)
    }

    pub fn drawing(&self, r: &DocRef) -> Option<&Drawing> {
        self.drawings
            .iter()
            .find(|d| d.id == r.id && d.version == r.version)
    }

    pub fn asset(&self, r: &DocRef) -> Option<&Asset> {
        self.assets
            .iter()
            .find(|d| d.id == r.id && d.version == r.version)
    }

    /// Tranh hoặc tài sản mà một góc tranh trỏ tới.
    pub fn has_art(&self, r: &DocRef) -> bool {
        self.drawing(r).is_some() || self.asset(r).is_some()
    }

    /// Các tranh của chủ sở hữu `owner` thuộc góc tranh `view`, theo thứ tự nạp. Một góc gồm nhiều
    /// tranh, mỗi tranh một vùng (`Drawing.region`).
    pub fn drawings_for<'a>(
        &'a self,
        owner: &'a DocRef,
        view: &'a str,
    ) -> impl Iterator<Item = &'a Drawing> {
        self.drawings
            .iter()
            .filter(move |d| d.owner == *owner && d.view == view)
    }

    /// Mọi tranh của chủ sở hữu `owner`, theo thứ tự nạp.
    pub fn drawings_of<'a>(&'a self, owner: &'a DocRef) -> impl Iterator<Item = &'a Drawing> {
        self.drawings.iter().filter(move |d| d.owner == *owner)
    }

    /// Các vùng có tranh của chủ sở hữu `owner`, sắp xếp, không trùng.
    pub fn regions_of(&self, owner: &DocRef) -> Vec<String> {
        let mut v: Vec<String> = self.drawings_of(owner).map(|d| d.region.clone()).collect();
        v.sort();
        v.dedup();
        v
    }

    /// Nhân vật của diễn viên `actor` trong take.
    pub fn character_of(&self, take: &Take, actor: &str) -> Option<&Character> {
        self.character(&take.actor(actor)?.character)
    }

    /// Đạo cụ của rãnh `prop` trong take.
    pub fn prop_of(&self, take: &Take, prop: &str) -> Option<&Prop> {
        self.prop(&take.prop(prop)?.prop)
    }

    /// Phân giải một `SocketRef` của take thành socket của nhân vật hoặc đạo cụ. `None` nếu chủ
    /// không có trong take, tài liệu của chủ không có trong thư viện, hoặc socket không tồn tại.
    pub fn resolve_socket<'a>(&'a self, take: &Take, r: &SocketRef) -> Option<ResolvedSocket<'a>> {
        match take.entity(&r.owner)? {
            Entity::Actor(a) => {
                let character = self.character(&a.character)?;
                let socket = character.socket(&r.socket)?;
                Some(ResolvedSocket::Actor { character, socket })
            }
            Entity::Prop(p) => {
                let prop = self.prop(&p.prop)?;
                let socket = prop.socket(&r.socket)?;
                Some(ResolvedSocket::Prop { prop, socket })
            }
        }
    }
}

/// Manifest cùng mọi tài liệu mà nó ghim, đã nạp từ kho đối tượng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct Bundle {
    pub manifest: HybridManifest,
    #[serde(default)]
    pub takes: Vec<Take>,
    #[serde(default)]
    pub library: Library,
    /// Bản nháp từ ảnh phẳng mà manifest ghim (`drafts`); không phải tranh dùng được.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<DrawingDraft>>", optional)]
    pub drafts: Vec<DrawingDraft>,
}

impl Bundle {
    /// Take đầu tiên mang `id@version`. Khi manifest ghim (sai luật) hai nội dung khác nhau dưới
    /// cùng `id@version`, dùng [`Bundle::take_by_pin`] để lấy đúng bản theo digest.
    pub fn take(&self, r: &DocRef) -> Option<&Take> {
        self.takes
            .iter()
            .find(|t| t.id == r.id && t.version == r.version)
    }

    /// Take khớp cả `id@version` lẫn digest của ghim; nếu không bản nào khớp digest thì trả bản
    /// đầu tiên theo `id@version` (bộ kiểm sẽ báo `DIGEST_MISMATCH`).
    pub fn take_by_pin(&self, pin: &Pin) -> Option<&Take> {
        let r = pin.doc_ref();
        self.takes
            .iter()
            .filter(|t| t.id == r.id && t.version == r.version)
            .find(|t| canon::digest_of(*t).is_ok_and(|d| d == pin.digest))
            .or_else(|| self.take(&r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::world::{build_world, DiagramMap};

    #[test]
    fn sockets_resolve_through_take_entities() {
        let w = build_world(&crate::fixture::transfer(), &DiagramMap::declared()).unwrap();
        let lib = w.library();
        let hand = lib.resolve_socket(&w.take, &SocketRef::new("lan", "grip.R")).unwrap();
        assert!(matches!(hand, ResolvedSocket::Actor { character, .. } if character.id == "lan"));
        let grip = lib.resolve_socket(&w.take, &SocketRef::new("box", "left")).unwrap();
        assert!(matches!(grip, ResolvedSocket::Prop { prop, .. } if prop.id == "box"));
        assert!(grip.local().translation.x < 0.0);
        assert!(lib.resolve_socket(&w.take, &SocketRef::new("box", "top")).is_none());
        assert!(lib.resolve_socket(&w.take, &SocketRef::new("ai", "grip.R")).is_none());
        assert!(Library::default()
            .resolve_socket(&w.take, &SocketRef::new("lan", "grip.R"))
            .is_none());
        assert_eq!(lib.character_of(&w.take, "minh").unwrap().id, "minh");
        assert_eq!(lib.prop_of(&w.take, "box").unwrap().id, "box");
        assert!(lib.character_of(&w.take, "box").is_none());
        assert_eq!(lib.drawings_for(&DocRef::new("lan", 1), "front").count(), 0);
        assert_eq!(Versioned::doc_ref(&w.take).to_string(), "transfer@1");
        assert_eq!(Versioned::doc_ref(&w.prop).to_string(), "box@1");
    }

    #[test]
    fn bundle_and_library_serialize_for_inspection() {
        let w = build_world(&crate::fixture::transfer(), &DiagramMap::declared()).unwrap();
        let bundle = Bundle {
            manifest: HybridManifest::new(crate::model::V5Link {
                project_id: "p".into(),
                title: "t".into(),
                fps: crate::Fps::F24,
            }),
            takes: vec![w.take.clone()],
            library: w.library(),
            drafts: Vec::new(),
        };
        let v = canon::to_value_checked(&bundle).unwrap();
        assert_eq!(v["takes"][0]["id"], "transfer");
        assert_eq!(v["library"]["characters"][1]["id"], "minh");
        let back: Bundle = canon::from_value_strict(v).unwrap();
        assert_eq!(back, bundle);
        // Tra theo ghim phân biệt hai nội dung cùng id@version.
        let mut edited = w.take.clone();
        edited.note = "bản đã sửa".into();
        let pin = |t: &Take| Pin {
            id: t.id.clone(),
            version: t.version,
            digest: canon::digest_of(t).unwrap(),
        };
        let two = Bundle {
            takes: vec![w.take.clone(), edited.clone()],
            ..bundle
        };
        assert_eq!(two.take_by_pin(&pin(&edited)).unwrap().note, "bản đã sửa");
        assert_eq!(two.take_by_pin(&pin(&w.take)).unwrap().note, w.take.note);
        assert_eq!(two.take(&edited.doc_ref()).unwrap().note, w.take.note);
        let stale = Pin {
            digest: canon::digest_bytes(b"khong co"),
            ..pin(&edited)
        };
        assert_eq!(two.take_by_pin(&stale).unwrap().note, w.take.note);
    }
}
