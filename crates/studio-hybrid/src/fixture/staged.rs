//! Cảnh thử đã khoác bộ tranh thử, dựng trong bộ nhớ cho bài kiểm dựng hình cuối (M2 bước III).
//!
//! Bộ tranh được ghi ra một thư mục tạm như của họa sĩ rồi đi qua CHÍNH đường nhập
//! ([`plan_import`]), nên tranh có điểm ảnh, nét SVG và lưới thật. Kết quả là thư viện + take +
//! các cảnh, cùng byte của mọi đối tượng (PNG lớp) theo digest. Tranh là "tranh thử do dự án sở
//! hữu, chưa duyệt mỹ thuật".
use std::collections::BTreeMap;
use std::path::Path;

use super::art::{dress_character, dress_prop, test_art, write_artset, ArtFaults, ArtLook, CastMember};
use super::scenes::{t02_with, t03_with, ElbowOptions, HandoffOptions, Proportions};
use crate::art::artset::{plan_import, ArtSource};
use crate::issue::{codes, Issue, ValidationReport};
use crate::library::{Bundle, Library};
use crate::model::{
    BodySide, Character, HybridManifest, HybridShot, Prop, Style, Take, V5Link, ViewFrame,
    ViewSpace,
};

/// Một cảnh thử đã có tranh.
#[derive(Debug, Clone)]
pub struct StagedArt {
    pub proportions: Proportions,
    pub library: Library,
    pub take: Take,
    /// `(ID cảnh, các shot)`.
    pub scenes: Vec<(String, Vec<HybridShot>)>,
    /// Digest (hex) → byte của mọi đối tượng mà kế hoạch nhập sẽ ghi.
    pub objects: BTreeMap<String, Vec<u8>>,
    /// Báo cáo của đường nhập (tranh thử sạch thì không có lỗi chặn).
    pub import: ValidationReport,
}

impl StagedArt {
    /// Các shot của cảnh `scene`.
    pub fn shots(&self, scene: &str) -> Vec<HybridShot> {
        self.scenes
            .iter()
            .find(|(id, _)| id == scene)
            .map(|(_, s)| s.clone())
            .unwrap_or_default()
    }
}

/// Phía máy của diễn viên trong bộ tranh thử (Minh nhìn từ trái, còn lại từ phải).
pub fn camera_side(actor: &str) -> BodySide {
    if actor == "minh" {
        BodySide::Left
    } else {
        BodySide::Right
    }
}

fn with_view_frames(mut c: Character) -> Character {
    for (space, bone) in [
        (ViewSpace::Head, "head"),
        (ViewSpace::ArmLeft, "shoulder.L"),
        (ViewSpace::ArmRight, "shoulder.R"),
    ] {
        if c.bone(bone).is_some() && c.view_frame_bone(space).is_none() {
            c.view_frames.push(ViewFrame {
                space,
                bone: bone.to_string(),
            });
        }
    }
    c
}

/// Khoác bộ tranh thử lên cảnh rồi nhập qua đường nhập. `dir` là thư mục tạm (sẽ được ghi).
#[allow(clippy::too_many_arguments)]
pub fn stage(
    p: &Proportions,
    take: Take,
    characters: Vec<Character>,
    props: Vec<Prop>,
    style: Style,
    scenes: Vec<(String, Vec<HybridShot>)>,
    faults: &ArtFaults,
    dir: &Path,
) -> Result<StagedArt, Issue> {
    let look = ArtLook::of(p);
    let characters: Vec<Character> = characters
        .into_iter()
        .map(|c| {
            let side = camera_side(&c.id);
            dress_character(&with_view_frames(c), side, look)
        })
        .collect();
    let props: Vec<Prop> = props.iter().map(|pr| dress_prop(pr, look)).collect();
    let cast: Vec<CastMember> = characters
        .iter()
        .map(|c| CastMember {
            character: c,
            camera_side: camera_side(&c.id),
        })
        .collect();
    let set = test_art(look, p, &cast, props.first(), faults)?;
    write_artset(&set, dir)?;
    let library = Library {
        characters: characters.clone(),
        props: props.clone(),
        styles: vec![style],
        ..Library::default()
    };
    let bundle = Bundle {
        manifest: HybridManifest::new(V5Link {
            project_id: "fixture-staged".into(),
            title: "fixture".into(),
            fps: take.fps,
        }),
        takes: vec![take.clone()],
        library: library.clone(),
        drafts: Vec::new(),
    };
    let src = ArtSource::open(dir)?;
    let (plan, import) = plan_import(&src, &bundle);
    let plan = plan.ok_or_else(|| {
        let mut i = Issue::block(codes::BAD_VALUE, "Bộ tranh thử không nhập được");
        i.evidence
            .extend(import.issues.iter().map(|x| format!("{}: {}", x.code, x.message)));
        i
    })?;
    let mut library = library;
    library.assets.push(plan.asset.clone());
    if let Some(st) = &plan.style {
        library.styles.push(st.clone());
    }
    library.drawings.extend(plan.drawings.iter().cloned());
    let objects = plan
        .objects
        .iter()
        .map(|(_, d, b)| (d.as_str().to_string(), b.clone()))
        .collect();
    Ok(StagedArt {
        proportions: p.clone(),
        library,
        take,
        scenes,
        objects,
        import,
    })
}

/// T02 đã khoác tranh.
pub fn t02_staged(
    p: &Proportions,
    opt: &ElbowOptions,
    faults: &ArtFaults,
    dir: &Path,
) -> Result<StagedArt, Issue> {
    let s = t02_with(p, opt)?;
    let scenes = s.scenes.into_iter().map(|(id, shot)| (id, vec![shot])).collect();
    stage(p, s.take, s.characters, Vec::new(), s.style, scenes, faults, dir)
}

/// T03 đã khoác tranh (một cảnh `handoff`, hai shot).
pub fn t03_staged(
    p: &Proportions,
    opt: &HandoffOptions,
    faults: &ArtFaults,
    dir: &Path,
) -> Result<StagedArt, Issue> {
    let s = t03_with(p, opt)?;
    let scenes = vec![("handoff".to_string(), s.shots)];
    stage(p, s.take, s.characters, vec![s.prop], s.style, scenes, faults, dir)
}
