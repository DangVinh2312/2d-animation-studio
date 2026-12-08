//! Dựng hình khối 3D rồi ép về nét 2D: thân người là các khối trụ thuôn (SDF) hòa vào nhau theo nhóm (áo, quần, từng tay, từng chân…).
//! Chiếu trực giao lên lưới → mỗi ô biết nhóm nào ở gần mắt nhất → dò biên thành đường viền liền mạch.
//! Trong một nhóm không có nét (khuỷu, vai, gối không còn "khớp"); nét chỉ xuất hiện ở mép nhóm, do nhóm đứng trước vẽ một lần.
use studio_core::V;
use std::collections::BTreeMap;

/// Khối trụ thuôn từ a (bán kính ra) tới b (bán kính rb); z hướng về người xem. `zs` < 1 = dẹt theo chiều sâu, `cut` = cắt phẳng tại b (gấu áo, ống quần).
#[derive(Clone, Copy)]
pub struct Prim { pub a: [f64; 3], pub b: [f64; 3], pub ra: f64, pub rb: f64, pub zs: f64, pub cut: bool }
pub fn prim(a: [f64; 3], b: [f64; 3], ra: f64, rb: f64) -> Prim { Prim { a, b, ra, rb, zs: 1.0, cut: false } }
/// Một nhóm = một mảng liền nét. `k` = độ hòa trộn giữa các khối trong nhóm (px).
pub struct Group { pub prims: Vec<Prim>, pub k: f64 }
#[derive(Default, Clone)]
pub struct Outline { /** (nhóm, các vòng kín của vùng nhìn thấy) */ pub fills: Vec<(usize, Vec<Vec<V>>)>, /** (điểm, kín?) */ pub lines: Vec<(Vec<V>, bool)> }

fn sd(p: [f64; 3], q: &Prim) -> f64 {
    let ab = [q.b[0] - q.a[0], q.b[1] - q.a[1], (q.b[2] - q.a[2]) / q.zs];
    let ap = [p[0] - q.a[0], p[1] - q.a[1], (p[2] - q.a[2]) / q.zs];
    let l2 = (ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2]).max(1e-9);
    let t = (ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / l2;
    let tc = t.clamp(0.0, 1.0);
    let d = ((ap[0] - ab[0] * tc).powi(2) + (ap[1] - ab[1] * tc).powi(2) + (ap[2] - ab[2] * tc).powi(2)).sqrt() - (q.ra + (q.rb - q.ra) * tc);
    if q.cut { d.max((t - 1.0) * l2.sqrt()) } else { d }
}
fn group_sd(p: [f64; 3], g: &Group) -> f64 {
    let mut d = f64::INFINITY;
    for q in &g.prims {
        let e = sd(p, q);
        d = if d.is_infinite() || g.k <= 0.0 { d.min(e) } else { let h = (0.5 + 0.5 * (e - d) / g.k).clamp(0.0, 1.0); e + (d - e) * h - g.k * h * (1.0 - h) };
    }
    d
}

/// Chiếu các nhóm lên lưới ô `cell` (đơn vị rig) và dò đường viền.
pub fn project(groups: &[Group], cell: f64) -> Outline {
    let bb = |g: &Group| g.prims.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN, f64::MAX], |m, q| {
        let r = q.ra.max(q.rb) + g.k + 1.0;
        [m[0].min(q.a[0].min(q.b[0]) - r), m[1].min(q.a[1].min(q.b[1]) - r), m[2].max(q.a[0].max(q.b[0]) + r), m[3].max(q.a[1].max(q.b[1]) + r), m[4].max(q.a[2].max(q.b[2]) + r), m[5].min(q.a[2].min(q.b[2]) - r)]
    });
    let boxes: Vec<[f64; 6]> = groups.iter().map(bb).collect();
    if boxes.is_empty() { return Outline::default(); }
    let (x0, y0, x1, y1) = boxes.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |m, b| (m.0.min(b[0]), m.1.min(b[1]), m.2.max(b[2]), m.3.max(b[3])));
    let (w, h) = (((x1 - x0) / cell).ceil() as i32 + 2, ((y1 - y0) / cell).ceil() as i32 + 2);
    if w <= 2 || h <= 2 || w as i64 * h as i64 > 4_000_000 { return Outline::default(); }
    const NONE: u8 = 255;
    let (mut ids, mut dep, mut seen) = (vec![NONE; (w * h) as usize], vec![f32::MIN; (w * h) as usize], vec![0u32; (w * h) as usize]);
    for gy in 0..h { for gx in 0..w {
        let (x, y) = (x0 + (gx as f64 + 0.5) * cell, y0 + (gy as f64 + 0.5) * cell);
        for (gi, g) in groups.iter().enumerate() {
            let b = &boxes[gi];
            if x < b[0] || x > b[2] || y < b[1] || y > b[3] { continue; }
            // Dò dọc tia nhìn từ gần tới xa; bước rút ngắn vì khối dẹt làm sai lệch khoảng cách
            let (mut z, mut hit) = (b[4], None);
            for _ in 0..64 { let d = group_sd([x, y, z], g); if d < 0.15 { hit = Some(z); break; } z -= (d * 0.5).max(0.3); if z < b[5] { break; } }
            if let Some(z) = hit { let i = (gy * w + gx) as usize; seen[i] |= 1 << gi; if z as f32 > dep[i] { dep[i] = z as f32; ids[i] = gi as u8; } }
        }
    } }
    let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= w || y >= h { NONE } else { ids[(y * w + x) as usize] };
    let mut out = Outline::default();
    for gi in 0..groups.len() as u8 {
        // Cạnh biên có hướng (vùng của nhóm luôn nằm bên phải khi đi) + cờ "nhóm này vẽ nét": giáp nền, hoặc nhóm này che hàng xóm
        // (hàng xóm còn chạy tiếp phía sau ô của mình). Hai nhóm chỉ chạm nhau thì nhóm số lớn hơn vẽ — mỗi mép đúng một nét.
        let mut edges: BTreeMap<(i32, i32), Vec<((i32, i32), bool)>> = BTreeMap::new();
        for y in 0..h { for x in 0..w {
            if at(x, y) != gi { continue; }
            for (nx, ny, a, b) in [(x, y - 1, (x, y), (x + 1, y)), (x + 1, y, (x + 1, y), (x + 1, y + 1)), (x, y + 1, (x + 1, y + 1), (x, y + 1)), (x - 1, y, (x, y + 1), (x, y))] {
                let n = at(nx, ny);
                if n == gi { continue; }
                let own = n == NONE || seen[(y * w + x) as usize] >> n & 1 == 1 || (seen[(ny * w + nx) as usize] >> gi & 1 == 0 && gi > n);
                edges.entry(a).or_default().push((b, own));
            }
        } }
        let mut loops = vec![];
        while let Some((&start, _)) = edges.iter().next() {
            let (mut cur, mut pts, mut own) = (start, vec![], vec![]);
            while let Some(v) = edges.get_mut(&cur) {
                let (next, o) = v.pop().unwrap();
                if v.is_empty() { edges.remove(&cur); }
                pts.push([x0 + cur.0 as f64 * cell, y0 + cur.1 as f64 * cell]); own.push(o);
                cur = next;
                if cur == start { break; }
            }
            if pts.len() < 8 { loops.push(pts); continue; } // vụn vài ô: vẫn tô (kẻo hở nền thành đốm) nhưng không viền
            // Làm mượt bậc thang của lưới
            let n = pts.len();
            for _ in 0..5 { let s = pts.clone(); for i in 0..n { let (a, b, c) = (s[(i + n - 1) % n], s[i], s[(i + 1) % n]); pts[i] = [(a[0] + 2.0 * b[0] + c[0]) / 4.0, (a[1] + 2.0 * b[1] + c[1]) / 4.0]; } }
            // Hai nhóm gần trùng độ sâu thì cờ nhấp nháy từng ô → lọc đa số theo cửa sổ để không sinh vạch đứt lấm tấm
            if own.iter().any(|&o| !o) { let s = own.clone(); for i in 0..n { own[i] = (0..9).filter(|k| s[(i + n + k - 4) % n]).count() >= 5; } }
            if (n as f64) * cell < 22.0 { loops.push(pts); continue; } // mảnh tí hon (hai khối trùng độ sâu): tô nhưng không viền, kẻo thành đốm mực
            if own.iter().all(|&o| o) { out.lines.push((pts.iter().step_by(2).copied().collect(), true)); }
            else if let Some(first) = (0..n).find(|&i| own[i] && !own[(i + n - 1) % n]) {
                let mut i = 0;
                while i < n {
                    if !own[(first + i) % n] { i += 1; continue; }
                    let s = i;
                    while i < n && own[(first + i) % n] { i += 1; }
                    if (i - s) as f64 * cell >= 4.0 { let run: Vec<V> = (s..=i).map(|k| pts[(first + k) % n]).collect(); let last = *run.last().unwrap(); let mut dec: Vec<V> = run.iter().step_by(2).copied().collect(); if (run.len() - 1) % 2 != 0 { dec.push(last); } out.lines.push((dec, false)); }
                }
            }
            loops.push(pts);
        }
        // Lỗ thủng li ti (mảnh nhóm khác lọt vào giữa do trùng độ sâu) → lấp luôn, kẻo hở nền thành đốm
        let area = |l: &Vec<V>| (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2.0;
        let sign = loops.iter().map(area).fold(0.0f64, |m, a| if a.abs() > m.abs() { a } else { m }).signum();
        loops.retain(|l| { let a = area(l); a * sign > 0.0 || a.abs() > 60.0 * cell * cell });
        if !loops.is_empty() { out.fills.push((gi as usize, loops)); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Hai khối trụ gập khuỷu cùng nhóm → đúng MỘT đường viền kín (không có nét ở khuỷu); tách hai nhóm chồng nhau → nhóm trước vẽ kín, nhóm sau chỉ còn nét hở.
    #[test]
    fn joint_merges_into_one_outline() {
        let (up, fore) = (prim([0.0, 0.0, 0.0], [0.0, 40.0, 0.0], 8.0, 7.0), prim([0.0, 40.0, 0.0], [30.0, 60.0, 0.0], 7.0, 6.0));
        let one = project(&[Group { prims: vec![up, fore], k: 3.0 }], 0.8);
        assert_eq!((one.lines.len(), one.lines[0].1, one.fills.len()), (1, true, 1));
        let fore_front = Prim { a: [0.0, 40.0, 5.0], b: [30.0, 60.0, 5.0], ..fore };
        let two = project(&[Group { prims: vec![up], k: 0.0 }, Group { prims: vec![fore_front], k: 0.0 }], 0.8);
        assert_eq!(two.lines.iter().filter(|l| l.1).count(), 1, "khối đứng trước giữ viền kín");
        assert!(two.lines.iter().any(|l| !l.1), "khối phía sau bị che một phần → nét hở");
    }
}
