//! Đồng hồ nguyên của chế độ hybrid.
//!
//! `Tick` là số nguyên, 48 000 tick mỗi giây. Mọi khoảng là nửa mở `[start, end)`.
//! Cổng hybrid v1 chỉ nhận fps nguyên 24/25/30, tương ứng 2000/1920/1600 tick mỗi khung.
//! Quy đổi khung ↔ tick chỉ làm ở biên (UI, tài liệu nhập, fixture). Khi cần số khung mà
//! tick không nằm trên biên khung thì trả lỗi, không làm tròn ngầm.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use ts_rs::TS;

pub const TICKS_PER_SECOND: i64 = 48_000;

/// Biên của miền tick hợp lệ: `|tick| ≤ 2⁵³` (khoảng 5 900 năm). Đây cũng là miền số nguyên mà
/// kiểu `number` của binding TypeScript biểu diễn chính xác. Dữ liệu ngoài (JSON) vượt miền này bị
/// bộ kiểm từ chối bằng `BAD_RANGE`; các phép tính trong miền không thể tràn `i64`.
pub const MAX_TICK: i64 = 1 << 53;

/// Thời điểm nguyên, 48 000 tick mỗi giây. Xuất sang TypeScript là `number`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(with = "i64"))]
#[ts(export, export_to = "hybrid/", type = "number")]
pub struct Tick(pub i64);

impl Serialize for Tick {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(self.0)
    }
}

impl<'de> Deserialize<'de> for Tick {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        i64::deserialize(d).map(Tick)
    }
}

impl Tick {
    /// Tick nằm trong miền hợp lệ `|tick| ≤ MAX_TICK`.
    pub fn in_domain(self) -> bool {
        (-MAX_TICK..=MAX_TICK).contains(&self.0)
    }
}

/// Dịch một thời điểm đi `rhs` tick. Bão hòa ở hai cực `i64` thay vì tràn.
impl std::ops::Add<i64> for Tick {
    type Output = Tick;
    fn add(self, rhs: i64) -> Tick {
        Tick(self.0.saturating_add(rhs))
    }
}

/// Lùi một thời điểm đi `rhs` tick. Bão hòa ở hai cực `i64` thay vì tràn.
impl std::ops::Sub<i64> for Tick {
    type Output = Tick;
    fn sub(self, rhs: i64) -> Tick {
        Tick(self.0.saturating_sub(rhs))
    }
}

/// Số tick giữa hai thời điểm (`self − rhs`), bão hòa thay vì tràn.
impl std::ops::Sub<Tick> for Tick {
    type Output = i64;
    fn sub(self, rhs: Tick) -> i64 {
        self.0.saturating_sub(rhs.0)
    }
}

impl fmt::Display for Tick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Lỗi quy đổi thời gian ở biên.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockError {
    /// Tick không nằm trên biên khung của fps đã cho.
    OffFrame { tick: Tick, fps: Fps },
    /// fps ngoài tập 24/25/30.
    UnsupportedFps(u32),
    /// Số giây không hữu hạn hoặc vượt miền biểu diễn.
    BadSeconds,
    /// Số khung hoặc tick vượt miền `|tick| ≤ MAX_TICK`.
    OutOfRange,
}

impl ClockError {
    /// Mã lỗi ổn định, dùng làm `Issue.code`.
    pub fn code(&self) -> &'static str {
        match self {
            ClockError::OffFrame { .. } => crate::issue::codes::TICK_OFF_FRAME,
            ClockError::UnsupportedFps(_) => crate::issue::codes::FPS_UNSUPPORTED,
            ClockError::BadSeconds => crate::issue::codes::NON_FINITE_NUMBER,
            ClockError::OutOfRange => crate::issue::codes::BAD_RANGE,
        }
    }
}

impl fmt::Display for ClockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClockError::OffFrame { tick, fps } => write!(
                f,
                "Tick {tick} không nằm trên biên khung ở {} fps ({} tick mỗi khung)",
                fps.as_u32(),
                fps.ticks_per_frame()
            ),
            ClockError::UnsupportedFps(v) => {
                write!(f, "fps {v} chưa được hỗ trợ; chế độ hybrid nhận 24, 25 hoặc 30")
            }
            ClockError::BadSeconds => write!(f, "Số giây không hữu hạn hoặc quá lớn"),
            ClockError::OutOfRange => {
                write!(f, "Thời điểm vượt miền hợp lệ |tick| ≤ 2^53 ({MAX_TICK})")
            }
        }
    }
}

impl std::error::Error for ClockError {}

/// Tốc độ khung nguyên mà cổng hybrid v1 nhận. JSON ghi là số `24`, `25` hoặc `30`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(with = "u32"))]
#[ts(export, export_to = "hybrid/", type = "24 | 25 | 30")]
pub enum Fps {
    F24,
    F25,
    F30,
}

impl Serialize for Fps {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(self.as_u32())
    }
}

impl<'de> Deserialize<'de> for Fps {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = u32::deserialize(d)?;
        Fps::from_u32(v).map_err(serde::de::Error::custom)
    }
}

impl Fps {
    pub fn from_u32(v: u32) -> Result<Fps, ClockError> {
        match v {
            24 => Ok(Fps::F24),
            25 => Ok(Fps::F25),
            30 => Ok(Fps::F30),
            other => Err(ClockError::UnsupportedFps(other)),
        }
    }

    /// Nhận fps hữu tỉ `tử/mẫu` như hợp đồng take của bộ khởi động; chỉ chấp nhận khi quy về 24/25/30.
    pub fn from_ratio(num: u32, den: u32) -> Result<Fps, ClockError> {
        if den == 0 || num % den != 0 {
            return Err(ClockError::UnsupportedFps(num));
        }
        Fps::from_u32(num / den)
    }

    pub fn as_u32(self) -> u32 {
        match self {
            Fps::F24 => 24,
            Fps::F25 => 25,
            Fps::F30 => 30,
        }
    }

    pub fn ticks_per_frame(self) -> i64 {
        TICKS_PER_SECOND / self.as_u32() as i64
    }

    /// Tick tại đầu khung `frame`. Dùng cho số khung do chương trình tạo ra; số khung ngoài miền
    /// bão hòa ở cực `i64` (không tràn, không quấn vòng) và sẽ bị bộ kiểm báo `BAD_RANGE`.
    /// Với số khung đọc từ dữ liệu ngoài, dùng [`Fps::try_frame_to_tick`].
    pub fn frame_to_tick(self, frame: i64) -> Tick {
        Tick(frame.saturating_mul(self.ticks_per_frame()))
    }

    /// Như [`Fps::frame_to_tick`] nhưng từ chối kết quả ngoài miền `|tick| ≤ MAX_TICK`.
    pub fn try_frame_to_tick(self, frame: i64) -> Result<Tick, ClockError> {
        frame
            .checked_mul(self.ticks_per_frame())
            .map(Tick)
            .filter(|t| t.in_domain())
            .ok_or(ClockError::OutOfRange)
    }

    /// Số khung của tick nằm đúng biên khung; ngược lại trả lỗi.
    pub fn tick_to_frame(self, tick: Tick) -> Result<i64, ClockError> {
        let tpf = self.ticks_per_frame();
        if tick.0.rem_euclid(tpf) != 0 {
            return Err(ClockError::OffFrame { tick, fps: self });
        }
        Ok(tick.0.div_euclid(tpf))
    }

    pub fn is_on_frame(self, tick: Tick) -> bool {
        tick.0.rem_euclid(self.ticks_per_frame()) == 0
    }

    /// Khung chứa tick (làm tròn xuống). Chỉ dùng để hiển thị, không dùng để ghi dữ liệu.
    pub fn frame_containing(self, tick: Tick) -> i64 {
        tick.0.div_euclid(self.ticks_per_frame())
    }

    /// Khung của thời gian giây dạng `f64` từ renderer v5: `floor(t·fps + 1e-6)`,
    /// cùng epsilon với nhịp giữ hình của renderer.
    pub fn frame_of_seconds(self, seconds: f64) -> Result<i64, ClockError> {
        let f = (seconds * self.as_u32() as f64 + 1e-6).floor();
        if !f.is_finite() || f.abs() > 9.0e15 {
            return Err(ClockError::BadSeconds);
        }
        Ok(f as i64)
    }
}

/// Đổi giây sang tick gần nhất. Chỉ dùng ở biên với dữ liệu v5.
pub fn seconds_to_tick(seconds: f64) -> Result<Tick, ClockError> {
    let t = (seconds * TICKS_PER_SECOND as f64).round();
    if !t.is_finite() || t.abs() > 9.0e15 {
        return Err(ClockError::BadSeconds);
    }
    Ok(Tick(t as i64))
}

/// Đổi tick sang giây để hiển thị hoặc gọi renderer v5.
pub fn tick_to_seconds(tick: Tick) -> f64 {
    tick.0 as f64 / TICKS_PER_SECOND as f64
}

/// Khoảng thời gian nửa mở `[start, end)` theo tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, export_to = "hybrid/")]
pub struct TickRange {
    pub start: Tick,
    pub end: Tick,
}

impl TickRange {
    pub const fn new(start: Tick, end: Tick) -> Self {
        TickRange { start, end }
    }

    /// Khoảng `[first, end_exclusive)` theo khung.
    pub fn from_frames(fps: Fps, first: i64, end_exclusive: i64) -> Self {
        TickRange::new(fps.frame_to_tick(first), fps.frame_to_tick(end_exclusive))
    }

    /// Như [`TickRange::from_frames`] cho số khung đọc từ dữ liệu ngoài: lỗi `OutOfRange` nếu một
    /// đầu vượt miền `|tick| ≤ MAX_TICK`.
    pub fn try_from_frames(fps: Fps, first: i64, end_exclusive: i64) -> Result<Self, ClockError> {
        Ok(TickRange::new(
            fps.try_frame_to_tick(first)?,
            fps.try_frame_to_tick(end_exclusive)?,
        ))
    }

    /// Cả hai đầu nằm trong miền `|tick| ≤ MAX_TICK`.
    pub fn in_domain(&self) -> bool {
        self.start.in_domain() && self.end.in_domain()
    }

    /// Các khung `(chỉ số khung, tick đầu khung)` có đầu khung nằm trong khoảng, theo thứ tự tăng.
    /// Đầu khoảng lệch khung thì bắt đầu từ khung kế tiếp. Khoảng ngoài miền cho dãy rỗng.
    pub fn frames(&self, fps: Fps) -> impl Iterator<Item = (i64, Tick)> {
        let tpf = fps.ticks_per_frame();
        let (first, end) = if self.in_domain() && self.is_valid() {
            // ceil(start / tpf) và ceil(end / tpf): khung f thuộc khoảng khi start ≤ f·tpf < end.
            (
                -(-self.start.0).div_euclid(tpf),
                -(-self.end.0).div_euclid(tpf),
            )
        } else {
            (0, 0)
        };
        (first..end).map(move |f| (f, Tick(f * tpf)))
    }

    /// Cặp khung `(first, end_exclusive)`; lỗi nếu một đầu không nằm trên biên khung.
    pub fn to_frames(&self, fps: Fps) -> Result<(i64, i64), ClockError> {
        Ok((fps.tick_to_frame(self.start)?, fps.tick_to_frame(self.end)?))
    }

    /// Khoảng hợp lệ khi `start < end`.
    pub fn is_valid(&self) -> bool {
        self.start < self.end
    }

    /// Độ dài theo tick. Bão hòa thay vì tràn khi hai đầu nằm ngoài miền hợp lệ.
    pub fn len(&self) -> i64 {
        self.end.0.saturating_sub(self.start.0)
    }

    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    /// `end` không thuộc khoảng.
    pub fn contains(&self, t: Tick) -> bool {
        self.start <= t && t < self.end
    }

    pub fn contains_range(&self, o: &TickRange) -> bool {
        self.start <= o.start && o.end <= self.end
    }

    /// Hai khoảng nửa mở chạm đầu mút không tính là chồng.
    pub fn overlaps(&self, o: &TickRange) -> bool {
        self.start < o.end && o.start < self.end
    }

    pub fn intersect(&self, o: &TickRange) -> Option<TickRange> {
        let r = TickRange::new(self.start.max(o.start), self.end.min(o.end));
        r.is_valid().then_some(r)
    }
}

impl fmt::Display for TickRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}, {})", self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_per_frame_divide_evenly() {
        for (fps, tpf) in [(Fps::F24, 2000), (Fps::F25, 1920), (Fps::F30, 1600)] {
            assert_eq!(fps.ticks_per_frame(), tpf);
            assert_eq!(tpf * fps.as_u32() as i64, TICKS_PER_SECOND);
            assert_eq!(fps.tick_to_frame(fps.frame_to_tick(37)).unwrap(), 37);
            assert_eq!(fps.tick_to_frame(fps.frame_to_tick(-3)).unwrap(), -3);
        }
    }

    #[test]
    fn off_frame_ticks_are_rejected() {
        let err = Fps::F24.tick_to_frame(Tick(2001)).unwrap_err();
        assert_eq!(err.code(), "TICK_OFF_FRAME");
        assert!(err.to_string().contains("2001"));
        assert!(Fps::F24.tick_to_frame(Tick(-1)).is_err());
        assert_eq!(Fps::F24.frame_containing(Tick(2001)), 1);
        assert_eq!(Fps::F24.frame_containing(Tick(-1)), -1);
        assert!(Fps::F24.is_on_frame(Tick(4000)) && !Fps::F25.is_on_frame(Tick(4000)));
        assert!(TickRange::new(Tick(0), Tick(1000))
            .to_frames(Fps::F24)
            .is_err());
    }

    #[test]
    fn only_integer_24_25_30() {
        assert_eq!(Fps::from_u32(24), Ok(Fps::F24));
        assert_eq!(Fps::from_u32(60).unwrap_err().code(), "FPS_UNSUPPORTED");
        assert_eq!(Fps::from_ratio(24, 1), Ok(Fps::F24));
        assert_eq!(Fps::from_ratio(60, 2), Ok(Fps::F30));
        assert!(Fps::from_ratio(24000, 1001).is_err());
        assert!(Fps::from_ratio(24, 0).is_err());
        assert_eq!(serde_json::to_string(&Fps::F25).unwrap(), "25");
        assert_eq!(serde_json::from_str::<Fps>("30").unwrap(), Fps::F30);
        assert!(serde_json::from_str::<Fps>("23.976").is_err());
        assert!(serde_json::from_str::<Fps>("12").is_err());
    }

    #[test]
    fn half_open_ranges() {
        let fps = Fps::F24;
        let a = TickRange::from_frames(fps, 0, 48);
        let b = TickRange::from_frames(fps, 36, 96);
        // Lệch một khung: [36,48) không gồm khung 48.
        assert!(a.contains(fps.frame_to_tick(47)));
        assert!(!a.contains(fps.frame_to_tick(48)));
        assert!(b.contains(fps.frame_to_tick(36)) && !b.contains(fps.frame_to_tick(35)));
        assert_eq!(a.intersect(&b), Some(TickRange::from_frames(fps, 36, 48)));
        assert_eq!(a.intersect(&b).unwrap().to_frames(fps).unwrap(), (36, 48));
        let c = TickRange::from_frames(fps, 48, 60);
        assert!(!a.overlaps(&c) && a.intersect(&c).is_none());
        assert!(a.overlaps(&b) && TickRange::from_frames(fps, 0, 96).contains_range(&b));
        assert!(!TickRange::new(Tick(5), Tick(5)).is_valid());
        assert!(!TickRange::new(Tick(9), Tick(5)).is_valid());
        assert!(TickRange::new(Tick(9), Tick(5)).is_empty());
        assert_eq!(a.len(), 96_000);
        assert_eq!(a.to_string(), "[0, 96000)");
        let json = serde_json::to_string(&a).unwrap();
        assert_eq!(json, r#"{"start":0,"end":96000}"#);
        assert!(serde_json::from_str::<TickRange>(r#"{"start":0,"end":1,"x":2}"#).is_err());
    }

    #[test]
    fn out_of_domain_ticks_never_overflow() {
        // Số khung cực lớn từ dữ liệu ngoài: bản `try_*` trả lỗi, bản thường bão hòa, không panic.
        for frame in [i64::MAX, i64::MIN, 1 << 62, 4_611_686_018_427_388] {
            assert_eq!(Fps::F24.try_frame_to_tick(frame), Err(ClockError::OutOfRange));
            assert!(!Fps::F24.frame_to_tick(frame).in_domain());
        }
        assert_eq!(ClockError::OutOfRange.code(), "BAD_RANGE");
        assert!(ClockError::OutOfRange.to_string().contains("2^53"));
        let edge = MAX_TICK / 2000;
        assert_eq!(Fps::F24.try_frame_to_tick(edge), Ok(Tick(edge * 2000)));
        assert!(Fps::F24.try_frame_to_tick(edge + 1).is_err());
        assert!(TickRange::try_from_frames(Fps::F24, 0, 96).is_ok());
        assert!(TickRange::try_from_frames(Fps::F24, 0, i64::MAX).is_err());
        let huge = TickRange::new(Tick(i64::MIN), Tick(i64::MAX));
        assert_eq!(huge.len(), i64::MAX);
        assert!(!huge.in_domain() && huge.frames(Fps::F24).next().is_none());
        assert!(Tick(MAX_TICK).in_domain() && !Tick(MAX_TICK + 1).in_domain());
        assert_eq!(Tick(i64::MAX) + 1, Tick(i64::MAX));
        assert_eq!(Tick(i64::MIN) - 1, Tick(i64::MIN));
        assert_eq!(Tick(i64::MAX) - Tick(i64::MIN), i64::MAX);
    }

    #[test]
    fn tick_arithmetic_and_frame_iteration() {
        assert_eq!(Tick(2000) + 500, Tick(2500));
        assert_eq!(Tick(2000) - 500, Tick(1500));
        assert_eq!(Tick(6000) - Tick(2000), 4000);
        let r = TickRange::from_frames(Fps::F24, 36, 39);
        let got: Vec<_> = r.frames(Fps::F24).collect();
        assert_eq!(got, vec![(36, Tick(72_000)), (37, Tick(74_000)), (38, Tick(76_000))]);
        // Đầu khoảng lệch khung: chỉ lấy các khung có đầu khung nằm trong khoảng.
        let odd = TickRange::new(Tick(1), Tick(4001));
        let got: Vec<_> = odd.frames(Fps::F24).map(|(f, _)| f).collect();
        assert_eq!(got, vec![1, 2]);
        let neg = TickRange::new(Tick(-4000), Tick(1));
        let got: Vec<_> = neg.frames(Fps::F24).map(|(f, _)| f).collect();
        assert_eq!(got, vec![-2, -1, 0]);
        assert!(TickRange::new(Tick(5), Tick(5)).frames(Fps::F24).next().is_none());
    }

    #[test]
    fn seconds_only_at_the_boundary() {
        assert_eq!(seconds_to_tick(4.0), Ok(Tick(192_000)));
        assert_eq!(tick_to_seconds(Tick(24_000)), 0.5);
        assert_eq!(seconds_to_tick(f64::NAN), Err(ClockError::BadSeconds));
        // 0.1 + 0.2 chưa tới 0.3 trong f64 nhưng vẫn là khung 9 ở 30 fps.
        assert_eq!(Fps::F30.frame_of_seconds(0.1 + 0.2).unwrap(), 9);
        assert_eq!(Fps::F24.frame_of_seconds(1.999999999).unwrap(), 48);
        assert_eq!(Fps::F24.frame_of_seconds(1.99).unwrap(), 47);
        assert!(Fps::F24.frame_of_seconds(f64::INFINITY).is_err());
    }
}
