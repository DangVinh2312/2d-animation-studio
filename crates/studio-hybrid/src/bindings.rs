//! Hằng số cho giao diện TypeScript, sinh từ chính các hằng của Rust.
//!
//! ts-rs chỉ xuất KIỂU. Mã lỗi, tên phép kiểm, số tick mỗi giây và thứ hạng trạng thái là GIÁ TRỊ
//! mà UI cần so sánh; chép tay sang TypeScript thì sớm muộn sẽ lệch. [`constants_ts`] dựng nội
//! dung tệp `hybrid/constants.ts` một cách tất định; test của module ghi tệp đó vào thư mục
//! binding (cùng lúc ts-rs xuất kiểu) và kiểm tệp đang có trùng với nội dung sinh ra.
use crate::clock::{Fps, MAX_TICK, TICKS_PER_SECOND};
use crate::issue::{codes, CheckStatus};
use crate::model::SCHEMA_VERSION;
use crate::store::{CHECK_MANIFEST_READ, CHECK_V5_PROJECT_READ};
use crate::validate::checks;

/// Các phép kiểm ngoài `STATIC` và `DEFERRED` có thể xuất hiện trong báo cáo.
pub const EXTRA_CHECKS: &[&str] = &[
    checks::V5_LINK,
    checks::APPROVAL,
    checks::RIGHTS_PURPOSE,
    checks::OBJECT_STORE,
    CHECK_V5_PROJECT_READ,
    CHECK_MANIFEST_READ,
    checks::PATCH_GATE,
    checks::LAB_FIXTURE,
    checks::CUT_CONTINUITY,
    checks::ART_IMPORT,
    checks::ART_OBJECTS,
    checks::LAYER_PLAN,
    checks::OTHER,
];

fn list(name: &str, items: impl IntoIterator<Item = String>) -> String {
    let body: String = items.into_iter().map(|i| format!("  {i},\n")).collect();
    format!("export const {name} = [\n{body}] as const;\n")
}

fn quoted<'a>(items: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    items.into_iter().map(|i| format!("\"{i}\"")).collect()
}

/// Nội dung tệp `hybrid/constants.ts`.
pub fn constants_ts() -> String {
    let mut out = String::from(
        "// Tệp này do `cargo test -p studio-hybrid` sinh từ các hằng của Rust. Không sửa tay.\n\
         import type { CheckStatus } from \"./CheckStatus\";\n\n",
    );
    out += &format!("/** Số tick trong một giây. */\nexport const TICKS_PER_SECOND = {TICKS_PER_SECOND};\n");
    out += &format!(
        "/** Miền tick hợp lệ: |tick| ≤ MAX_TICK (2^53, số nguyên lớn nhất `number` giữ đúng). */\n\
         export const MAX_TICK = {MAX_TICK};\n"
    );
    out += &format!("/** `schemaVersion` của manifest hybrid mà bản này đọc được. */\nexport const SCHEMA_VERSION = {SCHEMA_VERSION};\n");
    out += &list(
        "SUPPORTED_FPS",
        [Fps::F24, Fps::F25, Fps::F30].map(|f| f.as_u32().to_string()),
    );
    out += "/** Số tick của một khung theo fps: `tick = khung × TICKS_PER_FRAME[fps]`. */\n";
    out += "export const TICKS_PER_FRAME: Record<number, number> = {\n";
    for f in [Fps::F24, Fps::F25, Fps::F30] {
        out += &format!("  {}: {},\n", f.as_u32(), f.ticks_per_frame());
    }
    out += "};\n";
    out += "\n/** Mọi mã lỗi ổn định do engine phát ra. */\n";
    out += &list("ISSUE_CODES", quoted(codes::ALL.iter().copied()));
    out += "export type IssueCode = (typeof ISSUE_CODES)[number];\n";
    out += "\n/** Phép kiểm tĩnh, theo thứ tự trong báo cáo. */\n";
    out += &list("STATIC_CHECKS", quoted(checks::STATIC.iter().copied()));
    out += "\n/** Phép kiểm cần bộ giải, camera hoặc renderer; `NOT_RUN` cho tới khi có kết quả thật. */\n";
    out += &list("DEFERRED_CHECKS", quoted(checks::DEFERRED.iter().map(|(n, _)| *n)));
    out += "\n/** Phép kiểm khác có thể xuất hiện trong báo cáo. */\n";
    out += &list("EXTRA_CHECKS", quoted(EXTRA_CHECKS.iter().copied()));
    out += "\n/** Thứ hạng gộp huy hiệu: trạng thái có số lớn hơn lấn át. */\n";
    out += "export const CHECK_STATUS_RANK: Record<CheckStatus, number> = {\n";
    for s in CheckStatus::ALL {
        out += &format!("  {}: {},\n", s.as_str(), s.rank());
    }
    out += "};\n";
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn constants_are_generated_from_rust_and_written_next_to_the_bindings() {
        let text = constants_ts();
        assert_eq!(text, constants_ts(), "phải tất định");
        assert!(text.contains("export const TICKS_PER_SECOND = 48000;"));
        assert!(text.contains("export const MAX_TICK = 9007199254740992;"));
        assert!(text.contains("  24,\n  25,\n  30,\n"));
        assert!(text.contains("  24: 2000,\n  25: 1920,\n  30: 1600,\n"));
        for code in codes::ALL {
            assert!(text.contains(&format!("  \"{code}\",\n")), "{code}");
        }
        for name in checks::STATIC.iter().chain(EXTRA_CHECKS) {
            assert!(text.contains(&format!("  \"{name}\",\n")), "{name}");
        }
        assert!(text.contains("  NOT_RUN: 0,\n") && text.contains("  FAILED: 5,\n"));
        // Mã và tên phép kiểm không trùng lặp.
        let unique: BTreeSet<&str> = codes::ALL.iter().copied().collect();
        assert_eq!(unique.len(), codes::ALL.len());
        // Ghi cạnh các binding của ts-rs khi thư mục xuất được cấu hình (như `cargo test` thường).
        if let Some(dir) = std::env::var_os("TS_RS_EXPORT_DIR") {
            let dir = std::path::Path::new(&dir).join("hybrid");
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("constants.ts");
            crate::store::write_atomic(&path, text.as_bytes()).unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
    }
}
