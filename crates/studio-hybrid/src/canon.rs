//! JSON chuẩn hóa và digest.
//!
//! - [`parse_strict`] đọc JSON thành `serde_json::Value`, từ chối khóa trùng, số không hữu hạn và
//!   dữ liệu thừa sau tài liệu. Số thực được đọc bằng bộ phân tích làm tròn đúng của thư viện
//!   chuẩn nên `đọc(ghi(x)) == x` từng bit, không phụ thuộc feature `float_roundtrip` của serde_json.
//! - [`to_canonical_string`] ghi JSON chuẩn: khóa xếp theo byte UTF-8, không khoảng trắng, số
//!   nguyên ghi không có phần thập phân (kể cả `f64` có giá trị nguyên trong ±2⁵³), số thực ghi
//!   dạng ngắn nhất đọc lại đúng. Hai cách viết `1` và `1.0` cho cùng một digest.
//! - Digest của tài liệu là SHA-256 của JSON chuẩn của giá trị ĐÃ ĐỌC VÀO KIỂU (trường mặc định
//!   được điền trước khi băm). Không có thời gian hệ thống hay thứ tự băm ngẫu nhiên trong dữ liệu băm.
use crate::ids::Digest;
use crate::issue::{codes, Issue};
use serde::de::DeserializeOwned;
use serde::ser::{self, Serialize};
use serde_json::{Map, Number, Value};
use sha2::{Digest as _, Sha256};
use std::fmt;

/// Lỗi đọc, ghi hoặc băm JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonError {
    /// Mã ổn định: `JSON_SYNTAX`, `SCHEMA_MISMATCH` hoặc `NON_FINITE_NUMBER`.
    pub code: &'static str,
    pub message: String,
}

impl CanonError {
    fn syntax(message: impl Into<String>) -> Self {
        CanonError {
            code: codes::JSON_SYNTAX,
            message: message.into(),
        }
    }

    pub fn to_issue(&self) -> Issue {
        Issue::block(self.code, self.message.clone())
    }
}

impl fmt::Display for CanonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for CanonError {}

const MAX_DEPTH: usize = 128;

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn err<T>(&self, what: &str) -> Result<T, CanonError> {
        Err(CanonError::syntax(format!(
            "JSON không hợp lệ tại byte {}: {what}",
            self.pos
        )))
    }

    fn ws(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, lit: &str) -> bool {
        let ok = self.src[self.pos..].starts_with(lit);
        if ok {
            self.pos += lit.len();
        }
        ok
    }

    fn value(&mut self, depth: usize) -> Result<Value, CanonError> {
        if depth > MAX_DEPTH {
            return self.err("lồng quá sâu");
        }
        self.ws();
        match self.bytes.get(self.pos) {
            None => self.err("hết dữ liệu"),
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => self.string().map(Value::String),
            Some(b't') if self.eat("true") => Ok(Value::Bool(true)),
            Some(b'f') if self.eat("false") => Ok(Value::Bool(false)),
            Some(b'n') if self.eat("null") => Ok(Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => self.err("ký tự không mong đợi"),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, CanonError> {
        self.pos += 1;
        let mut map = Map::new();
        self.ws();
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            return Ok(Value::Object(map));
        }
        loop {
            self.ws();
            if self.bytes.get(self.pos) != Some(&b'"') {
                return self.err("cần tên khóa");
            }
            let key = self.string()?;
            self.ws();
            if self.bytes.get(self.pos) != Some(&b':') {
                return self.err("cần dấu ':'");
            }
            self.pos += 1;
            let v = self.value(depth + 1)?;
            if map.insert(key.clone(), v).is_some() {
                return self.err(&format!("khóa trùng '{key}'"));
            }
            self.ws();
            match self.bytes.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(map));
                }
                _ => return self.err("cần ',' hoặc '}'"),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, CanonError> {
        self.pos += 1;
        let mut items = Vec::new();
        self.ws();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.value(depth + 1)?);
            self.ws();
            match self.bytes.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                _ => return self.err("cần ',' hoặc ']'"),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, CanonError> {
        let Some(h) = self.src.get(self.pos..self.pos + 4) else {
            return self.err("chuỗi \\u thiếu chữ số");
        };
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return self.err("chuỗi \\u sai");
        }
        self.pos += 4;
        Ok(u32::from_str_radix(h, 16).unwrap_or(0))
    }

    fn string(&mut self) -> Result<String, CanonError> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let start = self.pos;
            while let Some(&b) = self.bytes.get(self.pos) {
                if b == b'"' || b == b'\\' || b < 0x20 {
                    break;
                }
                self.pos += 1;
            }
            out.push_str(&self.src[start..self.pos]);
            match self.bytes.get(self.pos) {
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.pos += 1;
                    let Some(&e) = self.bytes.get(self.pos) else {
                        return self.err("chuỗi chưa đóng");
                    };
                    self.pos += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let cp = if (0xD800..0xDC00).contains(&hi) {
                                if !self.eat("\\u") {
                                    return self.err("thiếu nửa sau của cặp surrogate");
                                }
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return self.err("cặp surrogate sai");
                                }
                                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                            } else {
                                hi
                            };
                            match char::from_u32(cp) {
                                Some(c) => out.push(c),
                                None => return self.err("mã Unicode không hợp lệ"),
                            }
                        }
                        _ => return self.err("ký tự thoát không hợp lệ"),
                    }
                }
                Some(_) => return self.err("ký tự điều khiển trong chuỗi"),
                None => return self.err("chuỗi chưa đóng"),
            }
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        self.pos - start
    }

    fn number(&mut self) -> Result<Value, CanonError> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        let int_start = self.pos;
        let n = self.digits();
        if n == 0 || (n > 1 && self.bytes[int_start] == b'0') {
            return self.err("số sai định dạng");
        }
        let mut is_float = false;
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            is_float = true;
            if self.digits() == 0 {
                return self.err("thiếu chữ số sau dấu chấm");
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            is_float = true;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if self.digits() == 0 {
                return self.err("thiếu số mũ");
            }
        }
        let text = &self.src[start..self.pos];
        if !is_float {
            if let Ok(i) = text.parse::<i64>() {
                return Ok(Value::Number(i.into()));
            }
            if let Ok(u) = text.parse::<u64>() {
                return Ok(Value::Number(u.into()));
            }
        }
        match text.parse::<f64>().ok().and_then(Number::from_f64) {
            Some(n) => Ok(Value::Number(n)),
            None => self.err("số vượt miền hữu hạn của f64"),
        }
    }
}

/// Đọc JSON nghiêm: từ chối khóa trùng, số không hữu hạn, dữ liệu thừa. Số thực đọc đúng từng bit.
pub fn parse_strict(text: &str) -> Result<Value, CanonError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut p = Parser {
        src: text,
        bytes: text.as_bytes(),
        pos: 0,
    };
    let v = p.value(0)?;
    p.ws();
    if p.pos != p.bytes.len() {
        return p.err("còn dữ liệu sau tài liệu JSON");
    }
    Ok(v)
}

/// Đọc JSON nghiêm rồi chuyển sang kiểu Rust. Trường lạ bị từ chối bởi `deny_unknown_fields` của kiểu.
pub fn from_str_strict<T: DeserializeOwned>(text: &str) -> Result<T, CanonError> {
    from_value_strict(parse_strict(text)?)
}

/// Chuyển `Value` sang kiểu Rust, lỗi mang mã `SCHEMA_MISMATCH`.
pub fn from_value_strict<T: DeserializeOwned>(value: Value) -> Result<T, CanonError> {
    serde_json::from_value(value).map_err(|e| CanonError {
        code: codes::SCHEMA_MISMATCH,
        message: format!("JSON không khớp schema: {e}"),
    })
}

fn write_f64(x: f64, out: &mut String) {
    use fmt::Write;
    if x == 0.0 {
        out.push('0');
    } else if x.fract() == 0.0 && x.abs() < 9_007_199_254_740_992.0 {
        let _ = write!(out, "{}", x as i64);
    } else if (1e-6..1e21).contains(&x.abs()) {
        let _ = write!(out, "{x}");
    } else {
        let _ = write!(out, "{x:e}");
    }
}

fn write_number(n: &Number, out: &mut String) {
    use fmt::Write;
    if let Some(i) = n.as_i64() {
        let _ = write!(out, "{i}");
    } else if let Some(u) = n.as_u64() {
        let _ = write!(out, "{u}");
    } else {
        write_f64(n.as_f64().unwrap_or(0.0), out);
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string()));
}

fn write_value(v: &Value, indent: Option<usize>, level: usize, out: &mut String) {
    let newline = |out: &mut String, level: usize| {
        if let Some(n) = indent {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', n * level));
        }
    };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => write_number(n, out),
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, level + 1);
                write_value(item, indent, level + 1, out);
            }
            if !items.is_empty() {
                newline(out, level);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, level + 1);
                write_string(k, out);
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
                write_value(&map[*k], indent, level + 1, out);
            }
            if !keys.is_empty() {
                newline(out, level);
            }
            out.push('}');
        }
    }
}

/// JSON chuẩn một dòng: khóa xếp thứ tự, không khoảng trắng, số ở dạng chuẩn.
pub fn to_canonical_string(v: &Value) -> String {
    let mut out = String::new();
    write_value(v, None, 0, &mut out);
    out
}

/// Cùng nội dung với [`to_canonical_string`] nhưng thụt lề 2 dấu cách cho người đọc; kết thúc bằng xuống dòng.
pub fn to_pretty_string(v: &Value) -> String {
    let mut out = String::new();
    write_value(v, Some(2), 0, &mut out);
    out.push('\n');
    out
}

/// Chuyển giá trị Rust sang `Value` sau khi kiểm mọi số đều hữu hạn.
pub fn to_value_checked<T: Serialize>(value: &T) -> Result<Value, CanonError> {
    check_finite(value)?;
    serde_json::to_value(value).map_err(|e| CanonError {
        code: codes::SCHEMA_MISMATCH,
        message: format!("Không ghi được JSON: {e}"),
    })
}

/// Byte JSON chuẩn của một giá trị Rust. Lỗi `NON_FINITE_NUMBER` nếu có NaN hoặc vô cực.
pub fn canonical_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, CanonError> {
    Ok(to_canonical_string(&to_value_checked(value)?).into_bytes())
}

/// SHA-256 của dãy byte.
pub fn digest_bytes(bytes: &[u8]) -> Digest {
    use fmt::Write;
    let mut hex = String::with_capacity(64);
    for b in Sha256::digest(bytes).iter() {
        let _ = write!(hex, "{b:02x}");
    }
    Digest::from_hex_unchecked(hex)
}

/// Digest của một tài liệu: SHA-256 của JSON chuẩn.
pub fn digest_of<T: Serialize>(value: &T) -> Result<Digest, CanonError> {
    Ok(digest_bytes(&canonical_bytes(value)?))
}

/// Kiểm mọi số thực trong giá trị đều hữu hạn; lỗi nêu đường dẫn trường đầu tiên vi phạm.
pub fn check_finite<T: Serialize>(value: &T) -> Result<(), CanonError> {
    let mut probe = Probe {
        path: Vec::new(),
        bad: None,
    };
    value.serialize(&mut probe).map_err(|e| CanonError {
        code: codes::SCHEMA_MISMATCH,
        message: e.0,
    })?;
    match probe.bad {
        None => Ok(()),
        Some(path) => Err(CanonError {
            code: codes::NON_FINITE_NUMBER,
            message: format!("Số không hữu hạn tại '{path}'"),
        }),
    }
}

/// Đường dẫn của số không hữu hạn đầu tiên, nếu có.
pub fn first_non_finite<T: Serialize>(value: &T) -> Option<String> {
    let mut probe = Probe {
        path: Vec::new(),
        bad: None,
    };
    value.serialize(&mut probe).ok()?;
    probe.bad
}

/// Serializer chỉ để dò số không hữu hạn; không sinh đầu ra.
struct Probe {
    path: Vec<String>,
    bad: Option<String>,
}

#[derive(Debug)]
struct ProbeError(String);

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ProbeError {}

impl ser::Error for ProbeError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        ProbeError(msg.to_string())
    }
}

impl Probe {
    fn float(&mut self, v: f64) {
        if !v.is_finite() && self.bad.is_none() {
            self.bad = Some(if self.path.is_empty() {
                "$".to_string()
            } else {
                self.path.concat()
            });
        }
    }

    fn within<T: ?Sized + Serialize>(&mut self, seg: String, v: &T) -> Result<(), ProbeError> {
        self.path.push(seg);
        let r = v.serialize(&mut *self);
        self.path.pop();
        r
    }
}

struct Compound<'a> {
    probe: &'a mut Probe,
    index: usize,
    key: Option<String>,
}

impl<'a> Compound<'a> {
    fn item<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), ProbeError> {
        let seg = format!("[{}]", self.index);
        self.index += 1;
        self.probe.within(seg, v)
    }

    fn field<T: ?Sized + Serialize>(&mut self, key: &str, v: &T) -> Result<(), ProbeError> {
        let seg = if self.probe.path.is_empty() {
            key.to_string()
        } else {
            format!(".{key}")
        };
        self.probe.within(seg, v)
    }
}

macro_rules! probe_ignore {
    ($($method:ident($ty:ty)),* $(,)?) => {
        $(fn $method(self, _v: $ty) -> Result<(), ProbeError> { Ok(()) })*
    };
}

impl<'a> ser::Serializer for &'a mut Probe {
    type Ok = ();
    type Error = ProbeError;
    type SerializeSeq = Compound<'a>;
    type SerializeTuple = Compound<'a>;
    type SerializeTupleStruct = Compound<'a>;
    type SerializeTupleVariant = Compound<'a>;
    type SerializeMap = Compound<'a>;
    type SerializeStruct = Compound<'a>;
    type SerializeStructVariant = Compound<'a>;

    probe_ignore!(
        serialize_bool(bool),
        serialize_i8(i8),
        serialize_i16(i16),
        serialize_i32(i32),
        serialize_i64(i64),
        serialize_u8(u8),
        serialize_u16(u16),
        serialize_u32(u32),
        serialize_u64(u64),
        serialize_char(char),
        serialize_str(&str),
        serialize_bytes(&[u8]),
        serialize_unit_struct(&'static str),
    );

    fn serialize_f32(self, v: f32) -> Result<(), ProbeError> {
        self.float(v as f64);
        Ok(())
    }

    fn serialize_f64(self, v: f64) -> Result<(), ProbeError> {
        self.float(v);
        Ok(())
    }

    fn serialize_none(self) -> Result<(), ProbeError> {
        Ok(())
    }

    fn serialize_some<T: ?Sized + Serialize>(self, v: &T) -> Result<(), ProbeError> {
        v.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), ProbeError> {
        Ok(())
    }

    fn serialize_unit_variant(
        self,
        _n: &'static str,
        _i: u32,
        _v: &'static str,
    ) -> Result<(), ProbeError> {
        Ok(())
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _n: &'static str,
        v: &T,
    ) -> Result<(), ProbeError> {
        v.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _n: &'static str,
        _i: u32,
        _variant: &'static str,
        v: &T,
    ) -> Result<(), ProbeError> {
        v.serialize(self)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Compound<'a>, ProbeError> {
        Ok(Compound {
            probe: self,
            index: 0,
            key: None,
        })
    }

    fn serialize_tuple(self, len: usize) -> Result<Compound<'a>, ProbeError> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_struct(
        self,
        _n: &'static str,
        len: usize,
    ) -> Result<Compound<'a>, ProbeError> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_variant(
        self,
        _n: &'static str,
        _i: u32,
        _v: &'static str,
        len: usize,
    ) -> Result<Compound<'a>, ProbeError> {
        self.serialize_seq(Some(len))
    }

    fn serialize_map(self, len: Option<usize>) -> Result<Compound<'a>, ProbeError> {
        self.serialize_seq(len)
    }

    fn serialize_struct(self, _n: &'static str, len: usize) -> Result<Compound<'a>, ProbeError> {
        self.serialize_seq(Some(len))
    }

    fn serialize_struct_variant(
        self,
        _n: &'static str,
        _i: u32,
        _v: &'static str,
        len: usize,
    ) -> Result<Compound<'a>, ProbeError> {
        self.serialize_seq(Some(len))
    }
}

impl ser::SerializeSeq for Compound<'_> {
    type Ok = ();
    type Error = ProbeError;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), ProbeError> {
        self.item(v)
    }
    fn end(self) -> Result<(), ProbeError> {
        Ok(())
    }
}

impl ser::SerializeTuple for Compound<'_> {
    type Ok = ();
    type Error = ProbeError;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), ProbeError> {
        self.item(v)
    }
    fn end(self) -> Result<(), ProbeError> {
        Ok(())
    }
}

impl ser::SerializeTupleStruct for Compound<'_> {
    type Ok = ();
    type Error = ProbeError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), ProbeError> {
        self.item(v)
    }
    fn end(self) -> Result<(), ProbeError> {
        Ok(())
    }
}

impl ser::SerializeTupleVariant for Compound<'_> {
    type Ok = ();
    type Error = ProbeError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), ProbeError> {
        self.item(v)
    }
    fn end(self) -> Result<(), ProbeError> {
        Ok(())
    }
}

impl ser::SerializeMap for Compound<'_> {
    type Ok = ();
    type Error = ProbeError;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, k: &T) -> Result<(), ProbeError> {
        // Khóa map là chuỗi trong mọi kiểu của crate; lấy qua serde_json để ghi đường dẫn.
        self.key = Some(match serde_json::to_value(k) {
            Ok(Value::String(s)) => s,
            Ok(other) => other.to_string(),
            Err(_) => "?".to_string(),
        });
        Ok(())
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), ProbeError> {
        let key = self.key.take().unwrap_or_default();
        self.field(&key, v)
    }
    fn end(self) -> Result<(), ProbeError> {
        Ok(())
    }
}

impl ser::SerializeStruct for Compound<'_> {
    type Ok = ();
    type Error = ProbeError;
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        v: &T,
    ) -> Result<(), ProbeError> {
        self.field(key, v)
    }
    fn end(self) -> Result<(), ProbeError> {
        Ok(())
    }
}

impl ser::SerializeStructVariant for Compound<'_> {
    type Ok = ();
    type Error = ProbeError;
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        v: &T,
    ) -> Result<(), ProbeError> {
        self.field(key, v)
    }
    fn end(self) -> Result<(), ProbeError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_form_sorts_keys_and_normalizes_numbers() {
        let a = parse_strict(r#"{ "b": 1.0, "a": [1, 2.50, -0.0, 1e2], "c": "Tiếng Việt" }"#)
            .unwrap();
        let b = parse_strict(r#"{"c":"Tiếng Việt","a":[1.0,2.5,0,100],"b":1}"#).unwrap();
        let ca = to_canonical_string(&a);
        assert_eq!(ca, r#"{"a":[1,2.5,0,100],"b":1,"c":"Tiếng Việt"}"#);
        assert_eq!(ca, to_canonical_string(&b));
        assert_eq!(digest_bytes(ca.as_bytes()), digest_of(&b).unwrap());
        let reparsed = parse_strict(&to_pretty_string(&a)).unwrap();
        assert_eq!(to_canonical_string(&reparsed), ca);
        assert!(to_pretty_string(&a).contains("\n  \"a\": [\n    1,"));
        assert_eq!(to_pretty_string(&json!({})), "{}\n");
    }

    #[test]
    fn known_sha256_vector() {
        assert_eq!(
            digest_bytes(b"abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            digest_bytes(b"").as_str(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn floats_round_trip_bit_exact() {
        let mut values = vec![
            47.972464882880395,
            -114.0962100018269,
            0.1 + 0.2,
            1e-7,
            1.5e-300,
            1.2345678901234567e19,
            9_007_199_254_740_993.0,
            1e21,
            1.7976931348623157e308,
            5e-324,
            -39.0,
            0.005,
        ];
        // Dãy giả ngẫu nhiên tất định phủ nhiều bậc độ lớn.
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..2000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let v = f64::from_bits(s);
            if v.is_finite() {
                values.push(v);
            }
        }
        for v in values {
            let text = to_canonical_string(&json!([v]));
            let back = parse_strict(&text).unwrap();
            let got = back[0].as_f64().unwrap();
            assert_eq!(got.to_bits(), v.to_bits(), "{v:e} -> {text}");
            assert_eq!(to_canonical_string(&back), text);
        }
    }

    #[test]
    fn strict_parser_rejects_bad_input() {
        for bad in [
            r#"{"a":1,"a":2}"#,
            r#"{"a":1} x"#,
            r#"{"a":01}"#,
            r#"{"a":1.}"#,
            r#"{"a":1e999}"#,
            r#"{"a":NaN}"#,
            r#"{"a":"\ud800"}"#,
            r#"{"a":"x"#,
            r#"[1,]"#,
            r#"{'a':1}"#,
            "",
            "\"a\nb\"",
        ] {
            let e = parse_strict(bad).unwrap_err();
            assert_eq!(e.code, "JSON_SYNTAX", "{bad}");
        }
        let deep = "[".repeat(200) + &"]".repeat(200);
        assert!(parse_strict(&deep).is_err());
    }

    #[test]
    fn strict_parser_matches_serde_json_on_valid_input() {
        let text = r#"{"s":"a\"b\\c\/d\n\té😀","n":[0,-1,18446744073709551615,-9223372036854775808,3.25e2,1E-2],"t":true,"f":false,"z":null,"o":{}}"#;
        let ours = parse_strict(text).unwrap();
        let theirs: Value = serde_json::from_str(text).unwrap();
        assert_eq!(ours, theirs);
        assert_eq!(ours["s"], "a\"b\\c/d\n\té😀");
        assert_eq!(parse_strict("\u{feff} 7 ").unwrap(), json!(7));
    }

    #[test]
    fn non_finite_numbers_are_caught_with_path() {
        #[derive(serde::Serialize)]
        struct Inner {
            offset: [f64; 3],
        }
        #[derive(serde::Serialize)]
        struct Doc {
            id: String,
            items: Vec<Inner>,
            map: std::collections::BTreeMap<String, f64>,
        }
        let mut d = Doc {
            id: "x".into(),
            items: vec![
                Inner {
                    offset: [0.0, 1.0, 2.0],
                },
                Inner {
                    offset: [0.0, f64::NAN, 2.0],
                },
            ],
            map: [("k".to_string(), 1.0)].into_iter().collect(),
        };
        let e = canonical_bytes(&d).unwrap_err();
        assert_eq!(e.code, "NON_FINITE_NUMBER");
        assert!(e.message.contains("items[1].offset[1]"), "{}", e.message);
        d.items[1].offset[1] = 1.0;
        assert!(check_finite(&d).is_ok());
        d.map.insert("k".into(), f64::INFINITY);
        assert_eq!(first_non_finite(&d).unwrap(), "map.k");
        assert_eq!(first_non_finite(&f64::NAN).unwrap(), "$");
    }

    #[test]
    fn schema_mismatch_has_its_own_code() {
        #[derive(Debug, serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct Small {
            a: u32,
        }
        assert_eq!(
            from_str_strict::<Small>(r#"{"a":1,"b":2}"#).unwrap_err().code,
            "SCHEMA_MISMATCH"
        );
        assert_eq!(
            from_str_strict::<Small>(r#"{"a":1.5}"#).unwrap_err().code,
            "SCHEMA_MISMATCH"
        );
        assert_eq!(from_str_strict::<Small>("{").unwrap_err().code, "JSON_SYNTAX");
        assert_eq!(from_str_strict::<Small>(r#"{"a":3}"#).unwrap().a, 3);
    }
}
