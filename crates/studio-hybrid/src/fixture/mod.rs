//! Fixture của bài thử trao hộp.
//!
//! - [`lab`]: bộ chạy tham chiếu 2D trong tọa độ sơ đồ, tái hiện `tools/lab.py`.
//! - [`world`]: bộ chuyển sơ đồ → thế giới với tỷ lệ khai báo, dựng `Take` / `Character` / `Prop`
//!   tương ứng và kiểm trục, bên, pha.
//! - [`scenes`]: cảnh thử 3D dựng bằng hàm tham số (T01 đi tới/dừng/đi lùi, T03 trao hộp) trên hai
//!   tỷ lệ cơ thể, cùng các biến thể lỗi; T02 (khuỷu gập sâu) cho dựng hình cuối.
//! - [`art`]: bộ tranh thử sinh bằng mã; [`staged`]: cảnh thử đã khoác tranh qua đường nhập.
//!
//! `transfer.json` và `fix.json` được nhúng nguyên văn từ bộ khởi động.
pub mod art;
pub mod lab;
pub mod scenes;
pub mod staged;
pub mod world;

/// `examples/transfer.json` của bộ khởi động.
pub const TRANSFER_JSON: &str = include_str!("../../fixtures/lab/transfer.json");
/// `examples/fix.json` của bộ khởi động.
pub const FIX_JSON: &str = include_str!("../../fixtures/lab/fix.json");

/// Fixture trao hộp 96 khung.
pub fn transfer() -> lab::Transfer {
    crate::canon::from_str_strict(TRANSFER_JSON).expect("fixture transfer.json hợp lệ")
}

/// Bản vá nâng cung của fixture.
pub fn fix() -> lab::Fix {
    crate::canon::from_str_strict(FIX_JSON).expect("fixture fix.json hợp lệ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_fixtures_load() {
        let c = super::transfer();
        assert_eq!((c.frames, c.fps, c.half_width), (96, 24.0, 32.0));
        assert_eq!(c.arms.a.grip, [0, 48]);
        assert_eq!(c.arms.b.grip, [36, 96]);
        let p = super::fix();
        assert_eq!((p.scope, p.delta), ([12, 36], 9.0));
    }
}
