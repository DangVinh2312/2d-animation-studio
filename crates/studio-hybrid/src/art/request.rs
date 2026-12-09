//! Phiếu yêu cầu vẽ (`NEED_DRAWING` → `DrawingRequest`) từ các mẫu thiếu tranh của kế hoạch.
//!
//! Mẫu cùng shot, cùng thực thể, cùng vùng, cùng loại thiếu và ở các khung liên tiếp gộp thành một
//! phiếu. Phiếu mang khoảng khung, mô tả góc bằng lời, miền góc (làm tròn 5° và nới 5° mỗi phía),
//! mốc phải khớp, lớp phải giao, điều chưa biết, tiêu chí nhận và khung đại diện (đầu, giữa, tệ
//! nhất, cuối). Dạng hợp đồng snake_case là `contract::DrawingRequestContract::from_request`.
use std::collections::BTreeMap;

use crate::clock::TickRange;
use crate::ids::{path_segment_problem, DocRef};
use crate::library::Library;
use crate::model::view::wrap_deg;
use crate::model::{DrawingDomain, DrawingRequest, GripCondition, PoseDomain, Take};

use super::select::{space_name, NeedKind, NeedSample, ALL_REGIONS};

/// Bước làm tròn và độ nới của miền góc trong phiếu (độ).
pub const REQUEST_DOMAIN_STEP_DEG: f64 = 5.0;

/// Nhóm các mẫu thành dải khung liên tiếp cùng (shot, thực thể, vùng, loại).
pub fn group_needs(needs: &[NeedSample]) -> Vec<Vec<&NeedSample>> {
    let mut sorted: Vec<&NeedSample> = needs.iter().collect();
    sorted.sort_by(|a, b| {
        (&a.entity, &a.region, a.kind, &a.shot, a.frame).cmp(&(
            &b.entity,
            &b.region,
            b.kind,
            &b.shot,
            b.frame,
        ))
    });
    let mut out: Vec<Vec<&NeedSample>> = Vec::new();
    for n in sorted {
        if let Some(last) = out.last_mut() {
            let l = last[last.len() - 1];
            if l.entity == n.entity
                && l.region == n.region
                && l.kind == n.kind
                && l.shot == n.shot
                && l.frame + 1 == n.frame
            {
                last.push(n);
                continue;
            }
        }
        out.push(vec![n]);
    }
    out.sort_by(|a, b| {
        (a[0].frame, &a[0].entity, &a[0].region).cmp(&(b[0].frame, &b[0].entity, &b[0].region))
    });
    out
}

/// ID phiếu: `need-<thực thể>-<vùng>-<loại>-<khung đầu>-<khung cuối>`, chỉ ký tự an toàn cho
/// đường dẫn, tối đa 64 ký tự.
pub fn request_id(entity: &str, region: &str, kind: NeedKind, first: i64, last: i64) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    let mut tail = format!("-{}-{first:04}-{last:04}", kind.as_str());
    let full = format!("need-{}-{}", clean(entity), clean(region));
    let raw = format!("need-{entity}-{region}");
    let room = 64usize.saturating_sub(tail.len());
    // Bị cắt hoặc bị thay ký tự: thêm hậu tố băm của ID gốc để hai vùng khác nhau không bao giờ ra
    // cùng ID (review M2, đúng đắn 12).
    let lossy = full.len() > room || full != raw;
    let mut head = full;
    if lossy {
        let h = crate::canon::digest_bytes(
            format!("{entity}\u{0}{region}\u{0}{}\u{0}{first}\u{0}{last}", kind.as_str()).as_bytes(),
        );
        tail = format!("-{}{tail}", &h.as_str()[h.as_str().len() - 8..]);
    }
    let room = 64usize.saturating_sub(tail.len());
    while head.len() > room {
        head.pop();
    }
    let id = format!("{}{tail}", head.trim_end_matches('.'));
    debug_assert!(path_segment_problem(&id).is_none(), "{id}");
    id
}

fn round_band(lo: f64, hi: f64) -> [f64; 2] {
    let s = REQUEST_DOMAIN_STEP_DEG;
    // Góc đúng bằng bội của bước (sai số dấu phẩy động 1e-6) không bị đẩy sang bước kế.
    let snap = |q: f64| if (q - q.round()).abs() < 1e-6 { q.round() } else { q };
    [snap(lo / s).floor() * s - s, snap(hi / s).ceil() * s + s]
}

/// Miền yaw phủ các mẫu (gỡ quấn quanh mẫu đầu), làm tròn 5° và nới 5°, đưa về
/// `−180 ≤ lo < hi ≤ lo + 360`. Rỗng → `[−180, 180]`.
pub fn yaw_band(yaws: &[f64]) -> [f64; 2] {
    let Some(&y0) = yaws.first() else {
        return [-180.0, 180.0];
    };
    let un: Vec<f64> = yaws.iter().map(|y| y0 + wrap_deg(y - y0)).collect();
    let lo = un.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = un.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let [mut a, mut b] = round_band(lo, hi);
    if b - a >= 360.0 {
        return [-180.0, 180.0];
    }
    while a < -180.0 {
        a += 360.0;
        b += 360.0;
    }
    while a >= 180.0 {
        a -= 360.0;
        b -= 360.0;
    }
    [a, b]
}

/// Mô tả hướng nhìn bằng lời (yaw dương là phía phải của chủ).
pub fn describe_yaw(yaw: f64) -> String {
    let a = yaw.abs();
    let side = if yaw >= 0.0 { "phải" } else { "trái" };
    match a {
        a if a < 15.0 => "chính diện".to_string(),
        a if a < 75.0 => format!("ba phần tư bên {side}"),
        a if a < 105.0 => format!("nghiêng bên {side}"),
        a if a < 165.0 => format!("ba phần tư sau, bên {side}"),
        _ => "sau lưng".to_string(),
    }
}

fn describe_pitch(pitch: f64) -> &'static str {
    match pitch {
        p if p > 20.0 => "nhìn từ trên cao",
        p if p < -20.0 => "nhìn từ dưới lên",
        _ => "ngang tầm",
    }
}

fn existing(lib: &Library, owner: &DocRef, region: &str) -> (Vec<String>, Vec<String>) {
    let mut anchors = Vec::new();
    let mut layers = Vec::new();
    for d in lib.drawings_of(owner).filter(|d| d.region == region) {
        anchors.extend(d.landmarks.iter().map(|l| l.id.clone()));
        layers.extend(d.layers.iter().map(|l| l.surface.clone()));
    }
    anchors.sort();
    anchors.dedup();
    layers.sort();
    layers.dedup();
    (anchors, layers)
}

/// Dựng một phiếu từ một nhóm mẫu liên tiếp.
pub fn build_request(lib: &Library, take: &Take, group: &[&NeedSample]) -> Option<DrawingRequest> {
    let first = *group.first()?;
    let last = *group.last()?;
    let owner = DocRef::parse(&first.owner)?;
    let (f0, f1) = (first.frame, last.frame);
    let yaws: Vec<f64> = group.iter().map(|n| n.yaw_deg).collect();
    let pitches: Vec<f64> = group.iter().map(|n| n.pitch_deg).collect();
    let yaw = yaw_band(&yaws);
    let (p_lo, p_hi) = (
        pitches.iter().copied().fold(f64::INFINITY, f64::min),
        pitches.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let pb = round_band(p_lo, p_hi);
    let pitch = [pb[0].max(-90.0), pb[1].min(90.0)];
    // Dải góc gập theo khớp.
    let mut joints: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for n in group {
        for (j, a) in &n.joints {
            let e = joints.entry(j.clone()).or_insert((*a, *a));
            e.0 = e.0.min(*a);
            e.1 = e.1.max(*a);
        }
    }
    let poses: Vec<PoseDomain> = if first.kind == NeedKind::Pose {
        joints
            .iter()
            .filter(|(j, _)| {
                lib.drawings_of(&owner)
                    .filter(|d| d.region == first.region)
                    .any(|d| d.domain.poses.iter().any(|p| &p.joint == *j))
            })
            .map(|(j, (lo, hi))| {
                let b = round_band(*lo, *hi);
                PoseDomain {
                    joint: j.clone(),
                    angle_deg: [b[0].max(0.0), b[1].min(180.0)],
                    bend_sign: None,
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    let grips: Vec<GripCondition> = if matches!(first.kind, NeedKind::Grip | NeedKind::Layers) {
        first
            .grips
            .iter()
            .map(|(s, g)| GripCondition {
                socket: s.clone(),
                gripping: *g,
            })
            .collect()
    } else {
        Vec::new()
    };
    let (mut anchors, known_layers) = existing(lib, &owner, &first.region);
    if anchors.is_empty() {
        if lib.prop(&owner).is_some() {
            anchors.push(crate::model::PROP_CENTER_LANDMARK.to_string());
        } else if let Some(c) = lib.character(&owner) {
            anchors.extend(c.sockets.iter().map(|s| s.id.clone()));
            anchors.sort();
        }
    }
    if anchors.is_empty() {
        anchors.push("root".to_string());
    }
    let mut layers: Vec<String> = known_layers.clone();
    for n in group {
        layers.extend(n.layers.iter().cloned());
    }
    layers.sort();
    layers.dedup();
    if layers.is_empty() {
        layers.push(first.region.clone());
    }
    let mid_yaw = (yaw[0] + yaw[1]) * 0.5;
    let mid_pitch = (pitch[0] + pitch[1]) * 0.5;
    let region_text = if first.region == ALL_REGIONS {
        "mọi vùng".to_string()
    } else {
        format!("vùng {}", first.region)
    };
    let mut view = format!(
        "{} · {} · hệ {}: {}, {} (yaw {:.0}…{:.0}°, pitch {:.0}…{:.0}°)",
        first.entity,
        region_text,
        space_name(first.space),
        describe_yaw(wrap_deg(mid_yaw)),
        describe_pitch(mid_pitch),
        yaw[0],
        yaw[1],
        pitch[0],
        pitch[1]
    );
    match first.kind {
        NeedKind::Pose => {
            let bands: Vec<String> = poses
                .iter()
                .map(|p| format!("{} {:.0}…{:.0}°", p.joint, p.angle_deg[0], p.angle_deg[1]))
                .collect();
            view += &format!("; tư thế gập {}", bands.join(", "));
        }
        NeedKind::Mirror => view += "; vẽ riêng phía gương (cấm lật)",
        NeedKind::Grip | NeedKind::Layers => {
            let g: Vec<String> = grips.iter().map(|g| g.socket.clone()).collect();
            view += &format!("; đang nắm bằng {}", g.join(", "));
        }
        NeedKind::View | NeedKind::Excluded => {}
    }
    let mut preserve = vec![
        "Phong cách, màu và độ rộng nét của các tranh đã có cùng chủ".to_string(),
        "Tỷ lệ theo chiều cao nhân vật và referenceHeightPx của vùng".to_string(),
    ];
    if let Some(c) = lib.character(&owner) {
        preserve.extend(c.identity.iter().map(|i| format!("Nhận dạng: {i}")));
    }
    let unknowns = vec![match first.kind {
        NeedKind::View => "Hình dạng vùng ở góc chưa có tranh".to_string(),
        NeedKind::Mirror => {
            "Chi tiết bất đối xứng (ngôi tóc, tay thuận) khi nhìn từ phía gương".to_string()
        }
        NeedKind::Pose => "Nếp gấp và che khuất ở khớp khi gập ngoài miền đã vẽ".to_string(),
        NeedKind::Grip => "Dáng bàn tay ở trạng thái nắm/thả này".to_string(),
        NeedKind::Layers => "Ranh giới giữa lớp ngón (trước vật) và lòng tay (sau vật)".to_string(),
        NeedKind::Excluded => "Nguồn tranh có quyền và duyệt cho mục đích dựng".to_string(),
    }];
    let mut acceptance = vec![
        "Mốc sau chiếu lệch ≤ max(1 px, 0,003h)".to_string(),
        format!(
            "Phủ miền yaw [{:.0}, {:.0}]°, pitch [{:.0}, {:.0}]°",
            yaw[0], yaw[1], pitch[0], pitch[1]
        ),
        "Liền nét: hở ≤ 0,5w, lệch tiếp tuyến ≤ 15°, nhảy bề rộng ≤ 25%".to_string(),
        "Rung nét giữa các khung ≤ 0,5w".to_string(),
    ];
    for p in &poses {
        acceptance.push(format!(
            "Phủ góc gập {} [{:.0}, {:.0}]°",
            p.joint, p.angle_deg[0], p.angle_deg[1]
        ));
    }
    if first.kind == NeedKind::Layers {
        acceptance.push("Lớp ngón vẽ trước vật, lòng tay sau vật (LAYER_PLAN đạt)".to_string());
    }
    acceptance.push("Duyệt hình đầu, giữa, tệ nhất và cuối của khoảng".to_string());
    let worst = group
        .iter()
        .fold(first, |w, n| if n.outside_deg > w.outside_deg { n } else { w });
    let mut frames = vec![f0, (f0 + f1) / 2, worst.frame, f1];
    frames.sort();
    frames.dedup();
    let mut evidence = vec![
        format!("shot={} kind={}", first.shot, first.kind.as_str()),
        format!(
            "yaw=[{:.2}, {:.2}]° pitch=[{:.2}, {:.2}]° space={}",
            yaws.iter().copied().fold(f64::INFINITY, f64::min),
            yaws.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            p_lo,
            p_hi,
            space_name(first.space)
        ),
        format!("worst frame={} outside={:.2}°", worst.frame, worst.outside_deg),
    ];
    for (j, (lo, hi)) in &joints {
        evidence.push(format!("{j}=[{lo:.2}, {hi:.2}]°"));
    }
    if let Some(v) = &first.view {
        evidence.push(format!("view={v}"));
    }
    if let Some(n) = &first.nearest {
        evidence.push(format!("nearest={n}"));
    }
    evidence.push(first.detail.clone());
    Some(DrawingRequest {
        id: request_id(&first.entity, &first.region, first.kind, f0, f1),
        character: owner,
        range: TickRange::from_frames(take.fps, f0, f1 + 1),
        view,
        domain: Some(DrawingDomain {
            yaw_deg: yaw,
            pitch_deg: pitch,
            poses,
            grips,
        }),
        anchors,
        preserve,
        layers,
        unknowns,
        acceptance,
        frames,
        evidence,
    })
}

/// Mọi phiếu của các mẫu thiếu tranh, theo khung đầu rồi thực thể, vùng.
pub fn build_requests(lib: &Library, take: &Take, needs: &[NeedSample]) -> Vec<DrawingRequest> {
    group_needs(needs)
        .iter()
        .filter_map(|g| build_request(lib, take, g))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_ids_never_collide_when_truncated_or_cleaned() {
        // Review M2 (đúng đắn 12): thực thể có ID dài làm hai vùng bị cắt về cùng tiền tố.
        let e = "nhan-vat-rat-dai-de-cat-cut-tien-to-chung-cho-ca-hai-tay-12345";
        let a = request_id(e, "arm.R", NeedKind::View, 0, 47);
        let b = request_id(e, "arm.L", NeedKind::View, 0, 47);
        assert_ne!(a, b);
        assert!(a.len() <= 64 && b.len() <= 64, "{a} {b}");
        assert!(path_segment_problem(&a).is_none() && path_segment_problem(&b).is_none());
        // Ký tự bị thay: "a/b" và "a_b" không trùng.
        assert_ne!(
            request_id("a/b", "x", NeedKind::Pose, 1, 2),
            request_id("a_b", "x", NeedKind::Pose, 1, 2)
        );
        // ID ngắn, sạch: giữ nguyên dạng cũ.
        assert_eq!(request_id("lan", "torso", NeedKind::View, 40, 95), "need-lan-torso-view-0040-0095");
    }
}
