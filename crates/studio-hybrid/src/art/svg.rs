//! Bộ đọc/ghi SVG nét theo TẬP CON đã chuẩn hóa.
//!
//! Tập con được nhận (mọi thứ khác bị từ chối bằng `SVG_UNSUPPORTED`, kèm phần tử, thuộc tính
//! hoặc lệnh và số dòng):
//!
//! - Mở đầu tùy chọn `<?xml …?>` và chú thích `<!-- -->`. `<!DOCTYPE`, CDATA, chỉ thị xử lý khác,
//!   thực thể ngoài năm thực thể XML chuẩn và tham chiếu ký tự số đều bị từ chối (không mở rộng
//!   thực thể).
//! - `<svg>` gốc: `xmlns` (đúng `http://www.w3.org/2000/svg`), `width`, `height` (bắt buộc, số trần
//!   hoặc `px`, phải bằng canvas), `viewBox` (nếu có phải là `0 0 W H`), `version`, `id`, `data-*`.
//! - `<g>`: chỉ `id`, `data-*`; KHÔNG `transform`, `style`, `class`.
//! - `<title>`, `<desc>`, `<metadata>`: bỏ qua nội dung.
//! - `<path>`: `id` (bắt buộc, là `Stroke.id`), `d` (bắt buộc), `data-layer` (bắt buộc, ID lớp của
//!   tranh), `data-role` (`outer|inner|occlusion`, mặc định `outer`), `data-class`,
//!   `data-anchors`, `data-open-ends`, `data-corners` (danh sách cách nhau bởi khoảng trắng),
//!   `stroke-width` (một số dương) HOẶC `data-widths` (một số dương cho mỗi điểm trên đường),
//!   `fill` chỉ nhận `none`, `stroke`/`stroke-linecap`/`stroke-linejoin` (bỏ qua: màu và đầu nét do
//!   phong cách quyết định).
//! - `d`: chỉ lệnh tuyệt đối `M L C Q Z`; đúng một `M` ở đầu; `Z` chỉ ở cuối (nét kín). Lệnh chữ
//!   thường và `H V S T A` bị từ chối. Mọi tọa độ phải hữu hạn và nằm trong `[−W, 2W] × [−H, 2H]`.
//!
//! Chuyển sang `StrokePoint`: mỗi điểm trên đường (sau `M`, mỗi `L/C/Q`) là một điểm; với
//! `C c1 c2 p`, `handleOut` của điểm trước là `c1` và `handleIn` của `p` là `c2`; `Q q p` được nâng
//! bậc chính xác: `c1 = p0 + ⅔(q − p0)`, `c2 = p + ⅔(q − p)`. Tay nắm trùng đúng điểm của nó được
//! chuẩn hóa thành "không có tay nắm", nên `parse_strokes(write_strokes(s)) == s` với mọi nét đã
//! chuẩn hóa ([`normalize_stroke`]).
use crate::issue::{codes, Issue};
use crate::model::{ImageSize, Stroke, StrokePoint, StrokeRole};

/// Kích thước tối đa của một tệp SVG nét.
pub const SVG_MAX_BYTES: usize = 4 * 1024 * 1024;
/// Không gian tên SVG duy nhất được nhận.
pub const SVG_NS: &str = "http://www.w3.org/2000/svg";

#[derive(Debug)]
struct Attr {
    name: String,
    value: String,
    line: usize,
}

#[derive(Debug)]
enum Event {
    Start {
        name: String,
        attrs: Vec<Attr>,
        empty: bool,
        line: usize,
    },
    End {
        name: String,
        line: usize,
    },
    Text {
        blank: bool,
        line: usize,
    },
}

struct Lexer<'a> {
    text: &'a str,
    pos: usize,
    file: &'a str,
}

impl<'a> Lexer<'a> {
    fn line(&self, at: usize) -> usize {
        self.text[..at.min(self.text.len())].matches('\n').count() + 1
    }

    fn col(&self, at: usize) -> usize {
        let at = at.min(self.text.len());
        at - self.text[..at].rfind('\n').map_or(0, |i| i + 1) + 1
    }

    fn syntax(&self, at: usize, what: &str) -> Issue {
        Issue::block(codes::SVG_SYNTAX, format!("SVG không phải XML hợp lệ: {what}"))
            .id(self.file)
            .evidence(format!("line={} col={}", self.line(at), self.col(at)))
    }

    fn unsupported(&self, at: usize, what: &str, detail: String) -> Issue {
        Issue::block(
            codes::SVG_UNSUPPORTED,
            format!("SVG ngoài tập con được nhận: {what}"),
        )
        .id(self.file)
        .evidence(detail)
        .evidence(format!("line={}", self.line(at)))
    }

    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    fn name(&mut self) -> Option<String> {
        let rest = self.rest();
        let mut end = 0;
        for (i, c) in rest.char_indices() {
            let ok = c.is_ascii_alphabetic()
                || c == '_'
                || c == ':'
                || (i > 0 && (c.is_ascii_digit() || c == '-' || c == '.'));
            if !ok {
                break;
            }
            end = i + c.len_utf8();
        }
        if end == 0 {
            return None;
        }
        self.pos += end;
        Some(rest[..end].to_string())
    }

    fn skip_ws(&mut self) {
        let rest = self.rest();
        let trimmed = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        self.pos += rest.len() - trimmed.len();
    }

    /// Giải năm thực thể chuẩn; tham chiếu số và thực thể khác bị từ chối.
    fn decode(&self, raw: &str, at: usize) -> Result<String, Issue> {
        let mut out = String::new();
        let mut rest = raw;
        while let Some(i) = rest.find('&') {
            out.push_str(&rest[..i]);
            let tail = &rest[i..];
            let Some(semi) = tail.find(';') else {
                return Err(self.syntax(at, "ký tự `&` không thuộc thực thể nào"));
            };
            let entity = &tail[1..semi];
            out.push(match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                e if e.starts_with('#') => {
                    return Err(self.unsupported(
                        at,
                        "tham chiếu ký tự số",
                        format!("entity=&{e};"),
                    ))
                }
                e => {
                    return Err(self.unsupported(at, "thực thể XML lạ", format!("entity=&{e};")))
                }
            });
            rest = &tail[semi + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn events(mut self) -> Result<Vec<Event>, Issue> {
        let mut out = Vec::new();
        if self.text.starts_with('\u{feff}') {
            self.pos = 3;
        }
        // Chỉ khai báo XML (`<?xml` theo sau là khoảng trắng); `<?xml-stylesheet …?>` là chỉ thị
        // xử lý và bị từ chối như mọi chỉ thị xử lý khác.
        let decl = self
            .rest()
            .strip_prefix("<?xml")
            .is_some_and(|t| t.starts_with(|c: char| c.is_ascii_whitespace()));
        if decl {
            let Some(end) = self.rest().find("?>") else {
                return Err(self.syntax(self.pos, "khai báo `<?xml` không đóng"));
            };
            self.pos += end + 2;
        }
        while self.pos < self.text.len() {
            let start = self.pos;
            let rest = self.rest();
            if let Some(after) = rest.strip_prefix("<!--") {
                let Some(end) = after.find("-->") else {
                    return Err(self.syntax(start, "chú thích không đóng"));
                };
                self.pos += 4 + end + 3;
            } else if rest.starts_with("<!") || rest.starts_with("<?") {
                let what = rest.chars().take(9).collect::<String>();
                return Err(self.unsupported(
                    start,
                    "DOCTYPE, CDATA hoặc chỉ thị xử lý",
                    format!("element={what}"),
                ));
            } else if let Some(after) = rest.strip_prefix("</") {
                self.pos += 2;
                let _ = after;
                let name = self
                    .name()
                    .ok_or_else(|| self.syntax(start, "thẻ đóng thiếu tên"))?;
                self.skip_ws();
                if !self.rest().starts_with('>') {
                    return Err(self.syntax(self.pos, "thẻ đóng thiếu `>`"));
                }
                self.pos += 1;
                out.push(Event::End {
                    name,
                    line: self.line(start),
                });
            } else if rest.starts_with('<') {
                self.pos += 1;
                let name = self
                    .name()
                    .ok_or_else(|| self.syntax(start, "thẻ mở thiếu tên"))?;
                let mut attrs: Vec<Attr> = Vec::new();
                loop {
                    let before = self.pos;
                    self.skip_ws();
                    let r = self.rest();
                    if r.starts_with("/>") {
                        self.pos += 2;
                        out.push(Event::Start {
                            name,
                            attrs,
                            empty: true,
                            line: self.line(start),
                        });
                        break;
                    }
                    if r.starts_with('>') {
                        self.pos += 1;
                        out.push(Event::Start {
                            name,
                            attrs,
                            empty: false,
                            line: self.line(start),
                        });
                        break;
                    }
                    if r.is_empty() {
                        return Err(self.syntax(start, "thẻ mở không đóng"));
                    }
                    if self.pos == before {
                        return Err(self.syntax(self.pos, "thiếu khoảng trắng giữa thuộc tính"));
                    }
                    let at = self.pos;
                    let attr = self
                        .name()
                        .ok_or_else(|| self.syntax(at, "tên thuộc tính không hợp lệ"))?;
                    self.skip_ws();
                    if !self.rest().starts_with('=') {
                        return Err(self.syntax(self.pos, "thuộc tính thiếu `=`"));
                    }
                    self.pos += 1;
                    self.skip_ws();
                    let quote = self.rest().chars().next();
                    let Some(q) = quote.filter(|q| *q == '"' || *q == '\'') else {
                        return Err(self.syntax(self.pos, "giá trị thuộc tính phải trong ngoặc kép"));
                    };
                    self.pos += 1;
                    let Some(end) = self.rest().find(q) else {
                        return Err(self.syntax(at, "giá trị thuộc tính không đóng"));
                    };
                    let raw = &self.rest()[..end];
                    if raw.contains('<') {
                        return Err(self.syntax(at, "ký tự `<` trong giá trị thuộc tính"));
                    }
                    let value = self.decode(raw, at)?;
                    self.pos += end + 1;
                    if attrs.iter().any(|a| a.name == attr) {
                        return Err(self.syntax(at, &format!("thuộc tính `{attr}` bị lặp")));
                    }
                    attrs.push(Attr {
                        name: attr,
                        value,
                        line: self.line(at),
                    });
                }
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                let chunk = &rest[..end];
                if chunk.contains('&') {
                    self.decode(chunk, start)?;
                }
                out.push(Event::Text {
                    blank: chunk.trim().is_empty(),
                    line: self.line(start),
                });
                self.pos += end;
            }
        }
        Ok(out)
    }
}

/// Số theo ngữ pháp SVG, bắt đầu ở `s[*i]`. Trả `None` nếu không có số.
fn scan_number(s: &[u8], i: &mut usize) -> Option<f64> {
    let start = *i;
    let mut j = *i;
    if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
        j += 1;
    }
    let int_start = j;
    while j < s.len() && s[j].is_ascii_digit() {
        j += 1;
    }
    let mut digits = j > int_start;
    if j < s.len() && s[j] == b'.' {
        let f = j + 1;
        let mut k = f;
        while k < s.len() && s[k].is_ascii_digit() {
            k += 1;
        }
        if k > f || digits {
            digits = digits || k > f;
            j = k;
        }
    }
    if !digits {
        return None;
    }
    if j < s.len() && (s[j] == b'e' || s[j] == b'E') {
        let mut k = j + 1;
        if k < s.len() && (s[k] == b'+' || s[k] == b'-') {
            k += 1;
        }
        let e = k;
        while k < s.len() && s[k].is_ascii_digit() {
            k += 1;
        }
        if k > e {
            j = k;
        }
    }
    let text = std::str::from_utf8(&s[start..j]).ok()?;
    *i = j;
    text.parse::<f64>().ok()
}

/// Lỗi khi đọc `d`: (mã, mô tả, bằng chứng).
type DError = (&'static str, String, String);

/// Đọc `d` thành dãy điểm (vị trí, handleIn, handleOut) và cờ kín.
#[allow(clippy::type_complexity)]
fn parse_d(d: &str) -> Result<(Vec<(f64, f64, Option<[f64; 2]>, Option<[f64; 2]>)>, bool), DError> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut cmd: Option<u8> = None;
    let mut pts: Vec<(f64, f64, Option<[f64; 2]>, Option<[f64; 2]>)> = Vec::new();
    let mut closed = false;
    let skip = |i: &mut usize| {
        while *i < b.len() && (b[*i].is_ascii_whitespace() || b[*i] == b',') {
            *i += 1;
        }
    };
    let bad_cmd = |c: u8, why: &str| -> DError {
        (
            codes::SVG_UNSUPPORTED,
            format!("lệnh path `{}` không được nhận: {why}", c as char),
            format!("command={}", c as char),
        )
    };
    loop {
        skip(&mut i);
        if i >= b.len() {
            break;
        }
        let c = b[i];
        if c.is_ascii_alphabetic() && c != b'e' && c != b'E' {
            i += 1;
            match c {
                b'M' if cmd.is_none() => cmd = Some(b'M'),
                b'M' => return Err(bad_cmd(c, "chỉ được một đường con (một `M` ở đầu)")),
                _ if cmd.is_none() => return Err(bad_cmd(c, "đường phải bắt đầu bằng `M`")),
                _ if closed => return Err(bad_cmd(c, "`Z` chỉ được ở cuối")),
                b'L' | b'C' | b'Q' => cmd = Some(c),
                b'Z' => {
                    closed = true;
                    cmd = Some(b'Z');
                }
                _ if c.is_ascii_lowercase() => {
                    return Err(bad_cmd(c, "chỉ nhận lệnh tuyệt đối (chữ hoa)"))
                }
                _ => return Err(bad_cmd(c, "chỉ nhận M, L, C, Q, Z")),
            }
            continue;
        }
        let Some(current) = cmd else {
            return Err((
                codes::SVG_UNSUPPORTED,
                "đường phải bắt đầu bằng `M`".to_string(),
                "command=".to_string(),
            ));
        };
        if closed {
            return Err(bad_cmd(b'Z', "`Z` chỉ được ở cuối"));
        }
        let arity = match current {
            b'M' | b'L' => 2,
            b'Q' => 4,
            _ => 6,
        };
        let mut v = [0.0; 6];
        for slot in v.iter_mut().take(arity) {
            skip(&mut i);
            *slot = scan_number(b, &mut i).ok_or_else(|| {
                (
                    codes::SVG_SYNTAX,
                    format!("thiếu hoặc sai số sau lệnh `{}`", current as char),
                    format!("at={i}"),
                )
            })?;
            if !slot.is_finite() {
                return Err((
                    codes::SVG_UNSUPPORTED,
                    "tọa độ không hữu hạn".to_string(),
                    format!("at={i}"),
                ));
            }
        }
        match current {
            b'M' => {
                if !pts.is_empty() {
                    return Err(bad_cmd(b'M', "chỉ được một đường con"));
                }
                pts.push((v[0], v[1], None, None));
                // Cặp số tiếp theo sau `M` là `L` ngầm.
                cmd = Some(b'L');
            }
            b'L' => pts.push((v[0], v[1], None, None)),
            b'C' => {
                let last = pts.last_mut().expect("có điểm M");
                let p0 = [last.0, last.1];
                let c1 = [v[0], v[1]];
                last.3 = (c1 != p0).then_some(c1);
                let p = [v[4], v[5]];
                let c2 = [v[2], v[3]];
                pts.push((p[0], p[1], (c2 != p).then_some(c2), None));
            }
            _ => {
                let last = pts.last_mut().expect("có điểm M");
                let p0 = [last.0, last.1];
                let q = [v[0], v[1]];
                let p = [v[2], v[3]];
                let c1 = [p0[0] + 2.0 / 3.0 * (q[0] - p0[0]), p0[1] + 2.0 / 3.0 * (q[1] - p0[1])];
                let c2 = [p[0] + 2.0 / 3.0 * (q[0] - p[0]), p[1] + 2.0 / 3.0 * (q[1] - p[1])];
                last.3 = (c1 != p0).then_some(c1);
                pts.push((p[0], p[1], (c2 != p).then_some(c2), None));
            }
        }
    }
    if pts.is_empty() {
        return Err((
            codes::SVG_SYNTAX,
            "`d` rỗng".to_string(),
            "d=".to_string(),
        ));
    }
    Ok((pts, closed))
}

fn parse_len(s: &str) -> Option<f64> {
    let t = s.trim();
    let t = t.strip_suffix("px").unwrap_or(t);
    let b = t.as_bytes();
    let mut i = 0;
    let v = scan_number(b, &mut i)?;
    (i == b.len() && v.is_finite()).then_some(v)
}

fn numbers(s: &str) -> Option<Vec<f64>> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b',') {
            i += 1;
        }
        if i >= b.len() {
            return Some(out);
        }
        let v = scan_number(b, &mut i)?;
        if !v.is_finite() {
            return None;
        }
        out.push(v);
    }
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

/// Đọc SVG nét theo tập con. `layers` là ID các lớp của tranh; `file` là đường dẫn tương đối dùng
/// trong `Issue.ids`. Lỗi cú pháp dừng ngay; lỗi tập con được gom đủ rồi trả một lượt.
pub fn parse_strokes(
    text: &str,
    canvas: ImageSize,
    layers: &[String],
    file: &str,
) -> Result<Vec<Stroke>, Vec<Issue>> {
    if text.len() > SVG_MAX_BYTES {
        return Err(vec![Issue::block(
            codes::SVG_SYNTAX,
            format!("Tệp SVG lớn hơn {} MiB", SVG_MAX_BYTES / 1024 / 1024),
        )
        .id(file)
        .evidence(format!("bytes={}", text.len()))]);
    }
    let lexer = Lexer { text, pos: 0, file };
    let events = lexer.events().map_err(|i| vec![i])?;
    let lx = Lexer { text, pos: 0, file };
    let unsupported = |line: usize, what: String, detail: String| {
        Issue::block(
            codes::SVG_UNSUPPORTED,
            format!("SVG ngoài tập con được nhận: {what}"),
        )
        .id(file)
        .evidence(detail)
        .evidence(format!("line={line}"))
    };
    let mut issues = Vec::new();
    let mut strokes = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    // Độ sâu bên trong một phần tử bị bỏ qua nội dung (title/desc/metadata).
    let mut ignored: usize = 0;
    let mut root_seen = false;
    let mut root_closed = false;
    let (w, h) = (canvas.width as f64, canvas.height as f64);
    for ev in events {
        match ev {
            Event::Text { blank, line } => {
                if !blank && ignored == 0 {
                    issues.push(unsupported(
                        line,
                        "văn bản ngoài title/desc/metadata".into(),
                        "element=#text".into(),
                    ));
                }
            }
            Event::End { name, line } => {
                match stack.pop() {
                    Some(open) if open == name => {}
                    Some(open) => {
                        return Err(vec![Issue::block(
                            codes::SVG_SYNTAX,
                            format!("SVG không phải XML hợp lệ: thẻ `{open}` đóng bằng `{name}`"),
                        )
                        .id(file)
                        .evidence(format!("line={line}"))])
                    }
                    None => {
                        return Err(vec![Issue::block(
                            codes::SVG_SYNTAX,
                            format!("SVG không phải XML hợp lệ: thẻ đóng `{name}` thừa"),
                        )
                        .id(file)
                        .evidence(format!("line={line}"))])
                    }
                }
                if ignored > 0 {
                    ignored -= 1;
                }
                if stack.is_empty() {
                    root_closed = true;
                }
            }
            Event::Start {
                name,
                attrs,
                empty,
                line,
            } => {
                if root_closed {
                    return Err(vec![Issue::block(
                        codes::SVG_SYNTAX,
                        "SVG không phải XML hợp lệ: có phần tử sau phần tử gốc",
                    )
                    .id(file)
                    .evidence(format!("line={line}"))]);
                }
                if ignored > 0 {
                    if !empty {
                        stack.push(name);
                        ignored += 1;
                    }
                    continue;
                }
                let parent = stack.last().cloned();
                let bad_attr = |a: &Attr| {
                    unsupported(
                        a.line,
                        format!("thuộc tính `{}` của `<{name}>`", a.name),
                        format!("attr={}", a.name),
                    )
                };
                match (name.as_str(), parent.as_deref()) {
                    ("svg", None) if !root_seen => {
                        root_seen = true;
                        let mut size = (None, None);
                        for a in &attrs {
                            match a.name.as_str() {
                                "xmlns" if a.value == SVG_NS => {}
                                "version" | "id" => {}
                                n if n.starts_with("data-") => {}
                                "width" | "height" => {
                                    let v = parse_len(&a.value);
                                    let want = if a.name == "width" { w } else { h };
                                    if v != Some(want) {
                                        issues.push(unsupported(
                                            a.line,
                                            format!("`{}` của SVG phải bằng canvas", a.name),
                                            format!("attr={} value={} canvas={want}", a.name, a.value),
                                        ));
                                    }
                                    if a.name == "width" {
                                        size.0 = v;
                                    } else {
                                        size.1 = v;
                                    }
                                }
                                "viewBox" => {
                                    if numbers(&a.value) != Some(vec![0.0, 0.0, w, h]) {
                                        issues.push(unsupported(
                                            a.line,
                                            "`viewBox` phải là `0 0 W H` của canvas".into(),
                                            format!("attr=viewBox value={}", a.value),
                                        ));
                                    }
                                }
                                _ => issues.push(bad_attr(a)),
                            }
                        }
                        if size.0.is_none() || size.1.is_none() {
                            issues.push(unsupported(
                                line,
                                "`<svg>` phải có `width` và `height` bằng canvas".into(),
                                "attr=width,height".into(),
                            ));
                        }
                    }
                    (_, None) => {
                        issues.push(unsupported(
                            line,
                            format!("phần tử gốc phải là `<svg>` (nhận `<{name}>`)"),
                            format!("element={name}"),
                        ));
                    }
                    ("title" | "desc" | "metadata", Some(_)) => {
                        if !empty {
                            ignored = 1;
                        }
                    }
                    ("g", Some("svg" | "g")) => {
                        for a in &attrs {
                            if !(a.name == "id" || a.name.starts_with("data-")) {
                                issues.push(bad_attr(a));
                            }
                        }
                    }
                    ("path", Some("svg" | "g")) => match read_path(&attrs, line, layers, w, h, file) {
                        Ok(s) => strokes.push(s),
                        Err(mut e) => issues.append(&mut e),
                    },
                    _ => issues.push(unsupported(
                        line,
                        format!("phần tử `<{name}>`"),
                        format!("element={name}"),
                    )),
                }
                if !empty {
                    stack.push(name);
                }
            }
        }
    }
    let _ = lx;
    if !stack.is_empty() {
        return Err(vec![Issue::block(
            codes::SVG_SYNTAX,
            format!("SVG không phải XML hợp lệ: thẻ `{}` không đóng", stack.join("/")),
        )
        .id(file)]);
    }
    if !root_seen {
        return Err(vec![Issue::block(
            codes::SVG_SYNTAX,
            "SVG không có phần tử gốc `<svg>`",
        )
        .id(file)]);
    }
    if issues.is_empty() {
        Ok(strokes)
    } else {
        Err(issues)
    }
}

fn read_path(
    attrs: &[Attr],
    line: usize,
    layers: &[String],
    w: f64,
    h: f64,
    file: &str,
) -> Result<Stroke, Vec<Issue>> {
    let mut issues = Vec::new();
    let get = |n: &str| attrs.iter().find(|a| a.name == n).map(|a| a.value.as_str());
    let id = get("id").map(str::to_string);
    let at = |i: Issue| match &id {
        Some(id) => i.id(id.clone()).evidence(format!("line={line}")),
        None => i.evidence(format!("line={line}")),
    };
    let unsupported = |what: String, detail: String| {
        at(Issue::block(
            codes::SVG_UNSUPPORTED,
            format!("SVG ngoài tập con được nhận: {what}"),
        )
        .id(file)
        .evidence(detail))
    };
    for a in attrs {
        let ok = matches!(
            a.name.as_str(),
            "id" | "d"
                | "data-layer"
                | "data-role"
                | "data-class"
                | "data-anchors"
                | "data-open-ends"
                | "data-corners"
                | "stroke-width"
                | "data-widths"
                | "fill"
                | "stroke"
                | "stroke-linecap"
                | "stroke-linejoin"
        );
        if !ok {
            issues.push(unsupported(
                format!("thuộc tính `{}` của `<path>`", a.name),
                format!("attr={}", a.name),
            ));
        }
    }
    if get("fill").is_some_and(|f| f.trim() != "none") {
        issues.push(unsupported(
            "`fill` của nét chỉ nhận `none`".into(),
            "attr=fill".into(),
        ));
    }
    let layer = get("data-layer").map(str::to_string);
    let unbound = |what: &str| {
        at(Issue::block(
            codes::SVG_STROKE_UNBOUND,
            format!("Nét SVG không gắn được vào tranh: {what}"),
        )
        .id(file))
    };
    if id.as_deref().is_none_or(|s| s.trim().is_empty()) {
        issues.push(unbound("`<path>` thiếu `id`"));
    }
    match &layer {
        None => issues.push(unbound("`<path>` thiếu `data-layer`")),
        Some(l) if !layers.contains(l) => issues.push(
            unbound("`data-layer` trỏ lớp không có trong tranh").evidence(format!("layer={l}")),
        ),
        _ => {}
    }
    let role = match get("data-role").unwrap_or("outer") {
        "outer" => StrokeRole::Outer,
        "inner" => StrokeRole::Inner,
        "occlusion" => StrokeRole::Occlusion,
        other => {
            issues.push(unsupported(
                "`data-role` chỉ nhận outer, inner, occlusion".into(),
                format!("attr=data-role value={other}"),
            ));
            StrokeRole::Outer
        }
    };
    let corners: Vec<u32> = match get("data-corners") {
        None => Vec::new(),
        Some(v) => match v.split_whitespace().map(str::parse::<u32>).collect() {
            Ok(c) => c,
            Err(_) => {
                issues.push(unsupported(
                    "`data-corners` phải là các số nguyên không âm".into(),
                    format!("attr=data-corners value={v}"),
                ));
                Vec::new()
            }
        },
    };
    let parsed = match get("d") {
        None => {
            issues.push(unsupported("`<path>` thiếu `d`".into(), "attr=d".into()));
            None
        }
        Some(d) => match parse_d(d) {
            Ok(p) => Some(p),
            Err((code, what, detail)) => {
                issues.push(at(Issue::block(
                    code,
                    format!("`d` của nét không đọc được: {what}"),
                )
                .id(file)
                .evidence(detail)));
                None
            }
        },
    };
    let mut points = Vec::new();
    let mut closed = false;
    if let Some((pts, z)) = parsed {
        closed = z;
        let inside = |p: [f64; 2]| p[0] >= -w && p[0] <= 2.0 * w && p[1] >= -h && p[1] <= 2.0 * h;
        let outside = pts.iter().any(|(x, y, hi, ho)| {
            !inside([*x, *y]) || hi.is_some_and(|c| !inside(c)) || ho.is_some_and(|c| !inside(c))
        });
        if outside {
            issues.push(unsupported(
                "tọa độ nằm ngoài [−W, 2W] × [−H, 2H] của canvas (outside canvas)".into(),
                "attr=d outside canvas".into(),
            ));
        }
        let widths: Option<Vec<f64>> = match (get("stroke-width"), get("data-widths")) {
            (Some(_), Some(_)) => {
                issues.push(unsupported(
                    "chỉ dùng một trong `stroke-width` và `data-widths`".into(),
                    "attr=stroke-width,data-widths".into(),
                ));
                None
            }
            (Some(sw), None) => match parse_len(sw).filter(|v| *v > 0.0) {
                Some(v) => Some(vec![v; pts.len()]),
                None => {
                    issues.push(unsupported(
                        "`stroke-width` phải là một số dương".into(),
                        format!("attr=stroke-width value={sw}"),
                    ));
                    None
                }
            },
            (None, Some(dw)) => match numbers(dw).filter(|v| v.iter().all(|x| *x > 0.0)) {
                Some(v) if v.len() == pts.len() => Some(v),
                Some(v) => {
                    issues.push(at(Issue::block(
                        codes::SVG_WIDTHS_MISMATCH,
                        "`data-widths` phải có đúng một bề rộng cho mỗi điểm trên đường",
                    )
                    .id(file)
                    .evidence(format!("points={} widths={}", pts.len(), v.len()))));
                    None
                }
                None => {
                    issues.push(unsupported(
                        "`data-widths` phải là dãy số dương".into(),
                        format!("attr=data-widths value={dw}"),
                    ));
                    None
                }
            },
            (None, None) => {
                issues.push(unsupported(
                    "nét thiếu bề rộng (`stroke-width` hoặc `data-widths`)".into(),
                    "attr=stroke-width".into(),
                ));
                None
            }
        };
        if let Some(widths) = widths {
            points = pts
                .into_iter()
                .zip(widths)
                .map(|((x, y, hi, ho), width)| StrokePoint {
                    position: [x, y],
                    width,
                    handle_in: hi,
                    handle_out: ho,
                })
                .collect();
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(Stroke {
        id: id.unwrap_or_default(),
        layer: layer.unwrap_or_default(),
        role,
        points,
        closed,
        open_ends: get("data-open-ends").map(words).unwrap_or_default(),
        corners,
        anchors: get("data-anchors").map(words).unwrap_or_default(),
        class: get("data-class").map(str::to_string),
    })
}

/// Đưa nét về dạng biểu diễn được trong tập con: bỏ `handleIn` của điểm đầu, `handleOut` của
/// điểm cuối, và tay nắm trùng đúng điểm của nó.
pub fn normalize_stroke(s: &Stroke) -> Stroke {
    let mut s = s.clone();
    let n = s.points.len();
    for (i, p) in s.points.iter_mut().enumerate() {
        if i == 0 || p.handle_in == Some(p.position) {
            p.handle_in = None;
        }
        if i + 1 == n || p.handle_out == Some(p.position) {
            p.handle_out = None;
        }
    }
    s
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn num(v: f64) -> String {
    // `{}` của Rust là dạng ngắn nhất đọc lại đúng từng bit; `-0` giữ dấu.
    format!("{v}")
}

/// Ghi nét ra SVG tập con (sau [`normalize_stroke`]). `Q` không bao giờ được ghi; đoạn có tay nắm
/// ghi bằng `C`, đoạn thẳng bằng `L`.
pub fn write_strokes(strokes: &[Stroke], canvas: ImageSize) -> String {
    let (w, h) = (canvas.width, canvas.height);
    let mut out = format!(
        "<svg xmlns=\"{SVG_NS}\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n"
    );
    for s in strokes {
        let s = normalize_stroke(s);
        let role = match s.role {
            StrokeRole::Outer => "outer",
            StrokeRole::Inner => "inner",
            StrokeRole::Occlusion => "occlusion",
        };
        out += &format!(
            "  <path id=\"{}\" data-layer=\"{}\" data-role=\"{role}\"",
            esc(&s.id),
            esc(&s.layer)
        );
        if let Some(c) = &s.class {
            out += &format!(" data-class=\"{}\"", esc(c));
        }
        if !s.anchors.is_empty() {
            out += &format!(" data-anchors=\"{}\"", esc(&s.anchors.join(" ")));
        }
        if !s.open_ends.is_empty() {
            out += &format!(" data-open-ends=\"{}\"", esc(&s.open_ends.join(" ")));
        }
        if !s.corners.is_empty() {
            let c: Vec<String> = s.corners.iter().map(u32::to_string).collect();
            out += &format!(" data-corners=\"{}\"", c.join(" "));
        }
        let first = s.points.first().map(|p| p.width);
        if s.points.iter().all(|p| Some(p.width) == first) && first.is_some() {
            out += &format!(" stroke-width=\"{}\"", num(first.unwrap_or(1.0)));
        } else {
            let ws: Vec<String> = s.points.iter().map(|p| num(p.width)).collect();
            out += &format!(" data-widths=\"{}\"", ws.join(" "));
        }
        let mut d = String::new();
        for (i, p) in s.points.iter().enumerate() {
            if i == 0 {
                d += &format!("M {} {}", num(p.position[0]), num(p.position[1]));
                continue;
            }
            let prev = &s.points[i - 1];
            if prev.handle_out.is_some() || p.handle_in.is_some() {
                let c1 = prev.handle_out.unwrap_or(prev.position);
                let c2 = p.handle_in.unwrap_or(p.position);
                d += &format!(
                    " C {} {} {} {} {} {}",
                    num(c1[0]),
                    num(c1[1]),
                    num(c2[0]),
                    num(c2[1]),
                    num(p.position[0]),
                    num(p.position[1])
                );
            } else {
                d += &format!(" L {} {}", num(p.position[0]), num(p.position[1]));
            }
        }
        if s.closed {
            d += " Z";
        }
        out += &format!(" fill=\"none\" d=\"{d}\"/>\n");
    }
    out += "</svg>\n";
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: ImageSize = ImageSize {
        width: 100,
        height: 80,
    };

    fn layers() -> Vec<String> {
        vec!["sleeve".to_string(), "hand".to_string()]
    }

    fn svg(body: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<!-- thử -->\n<svg xmlns=\"{SVG_NS}\" width=\"100\" height=\"80px\" viewBox=\"0 0 100 80\">\n{body}\n</svg>\n"
        )
    }

    fn parse(body: &str) -> Result<Vec<Stroke>, Vec<Issue>> {
        parse_strokes(&svg(body), CANVAS, &layers(), "d/strokes.svg")
    }

    fn codes_of(r: Result<Vec<Stroke>, Vec<Issue>>) -> Vec<(String, String)> {
        r.unwrap_err()
            .into_iter()
            .map(|i| (i.code, i.evidence.join(" ")))
            .collect()
    }

    #[test]
    fn svg_accepts_absolute_m_l_c_q_z() {
        let s = parse(
            r#"<title>nét</title><desc/><metadata><rdf x="1"><a/></rdf></metadata>
            <g id="arm" data-note="x">
              <path id="a" data-layer="sleeve" stroke-width="3" fill="none" stroke="black"
                    d="M 10 10 L 20,10 C 25 10 30 15 30 20 Z"/>
            </g>
            <path id="b" data-layer="hand" data-role="inner" data-class="fold" data-anchors="elbow.R wrist.R"
                  data-open-ends="fold.end" data-corners="1" data-widths="1 2 3" d="M0 0L1e1 .5 2-1"/>"#,
        )
        .unwrap();
        assert_eq!(s.len(), 2);
        let a = &s[0];
        assert!(a.closed);
        assert_eq!(a.points.len(), 3);
        assert_eq!(a.points[1].handle_out, Some([25.0, 10.0]));
        assert_eq!(a.points[2].handle_in, Some([30.0, 15.0]));
        assert_eq!(a.points[2].position, [30.0, 20.0]);
        assert!(a.points.iter().all(|p| p.width == 3.0));
        let b = &s[1];
        assert_eq!(b.role, StrokeRole::Inner);
        assert_eq!(b.class.as_deref(), Some("fold"));
        assert_eq!(b.anchors, vec!["elbow.R", "wrist.R"]);
        assert_eq!(b.open_ends, vec!["fold.end"]);
        assert_eq!(b.corners, vec![1]);
        // `L` ngầm sau cặp số thứ hai; số dính dấu trừ và `.5`.
        assert_eq!(
            b.points.iter().map(|p| p.position).collect::<Vec<_>>(),
            vec![[0.0, 0.0], [10.0, 0.5], [2.0, -1.0]]
        );
        assert_eq!(b.points.iter().map(|p| p.width).collect::<Vec<_>>(), vec![1.0, 2.0, 3.0]);
        assert!(!b.closed);
    }

    #[test]
    fn svg_quadratic_elevates_exactly() {
        let s = parse(r#"<path id="q" data-layer="sleeve" stroke-width="2" d="M 0 0 Q 30 60 60 0"/>"#)
            .unwrap();
        let p = &s[0].points;
        assert_eq!(p[0].handle_out, Some([20.0, 40.0]));
        assert_eq!(p[1].handle_in, Some([40.0, 40.0]));
        // Bézier bậc ba nâng bậc trùng Bézier bậc hai tại mọi t.
        let seg = crate::art::curve::segments(&s[0])[0];
        for k in 0..=10 {
            let t = k as f64 / 10.0;
            let u = 1.0 - t;
            let q = [
                2.0 * u * t * 30.0 + t * t * 60.0,
                2.0 * u * t * 60.0,
            ];
            let c = seg.at(t);
            assert!((c[0] - q[0]).abs() < 1e-12 && (c[1] - q[1]).abs() < 1e-12);
        }
    }

    #[test]
    fn svg_rejects_relative_arcs_shorthand_transform_style_doctype() {
        let cases = [
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" d="M 0 0 l 5 5"/>"#, "command=l"),
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" d="M 0 0 A 5 5 0 0 1 9 9"/>"#, "command=A"),
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" d="M 0 0 H 5"/>"#, "command=H"),
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" d="M 0 0 S 1 1 5 5"/>"#, "command=S"),
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" transform="scale(2)" d="M 0 0 L 5 5"/>"#, "attr=transform"),
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" style="x" d="M 0 0 L 5 5"/>"#, "attr=style"),
            (r#"<g transform="translate(1 1)"/>"#, "attr=transform"),
            (r#"<rect x="1"/>"#, "element=rect"),
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" fill="red" d="M 0 0 L 5 5"/>"#, "attr=fill"),
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" d="M 0 0 L 500 5"/>"#, "outside canvas"),
            (r#"<path id="a" data-layer="sleeve" stroke-width="2" d="M 0 0 Z L 5 5"/>"#, "command=L"),
        ];
        for (body, want) in cases {
            let got = codes_of(parse(body));
            assert!(
                got.iter().any(|(c, e)| c == codes::SVG_UNSUPPORTED && e.contains(want)),
                "{body}: {got:?}"
            );
        }
        let doctype = format!("<!DOCTYPE svg [<!ENTITY x \"y\">]>{}", svg(""));
        let got = parse_strokes(&doctype, CANVAS, &layers(), "f.svg").unwrap_err();
        assert_eq!(got[0].code, codes::SVG_UNSUPPORTED);
        let entity = parse(r#"<path id="&#65;" data-layer="sleeve" stroke-width="2" d="M 0 0 L 1 1"/>"#);
        assert_eq!(codes_of(entity)[0].0, codes::SVG_UNSUPPORTED);
        let wrong_size = parse_strokes(
            &format!("<svg xmlns=\"{SVG_NS}\" width=\"99\" height=\"80\"></svg>"),
            CANVAS,
            &layers(),
            "f.svg",
        );
        assert_eq!(codes_of(wrong_size)[0].0, codes::SVG_UNSUPPORTED);
    }

    #[test]
    fn svg_syntax_errors_carry_a_position() {
        for text in [
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"80\"><path id=\"a\"",
            "<svg width=\"100\" height=\"80\"><g></svg>",
            "<svg width=\"100\" height=\"80\" width=\"3\"/>",
            "",
        ] {
            let got = parse_strokes(text, CANVAS, &layers(), "f.svg").unwrap_err();
            assert_eq!(got[0].code, codes::SVG_SYNTAX, "{text}");
        }
        // Chỉ thị xử lý giả dạng khai báo XML (`<?xml-stylesheet`) bị từ chối (review M2, C4).
        let pi = "<?xml-stylesheet href=\"x.css\"?><svg xmlns=\"http://www.w3.org/2000/svg\" \
                  width=\"100\" height=\"80\"></svg>";
        assert!(parse_strokes(pi, CANVAS, &layers(), "f.svg").is_err());
        let ok = "<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" \
                  width=\"100\" height=\"80\"></svg>";
        assert!(parse_strokes(ok, CANVAS, &layers(), "f.svg").is_ok());
        let big = " ".repeat(SVG_MAX_BYTES + 1);
        assert_eq!(
            parse_strokes(&big, CANVAS, &layers(), "f.svg").unwrap_err()[0].code,
            codes::SVG_SYNTAX
        );
    }

    #[test]
    fn svg_widths_must_match_points() {
        let got = codes_of(parse(
            r#"<path id="a" data-layer="sleeve" data-widths="1 2" d="M 0 0 L 1 1 L 2 2"/>"#,
        ));
        assert_eq!(got[0].0, codes::SVG_WIDTHS_MISMATCH);
        assert!(got[0].1.contains("points=3 widths=2"));
        let none = codes_of(parse(r#"<path id="a" data-layer="sleeve" d="M 0 0 L 1 1"/>"#));
        assert_eq!(none[0].0, codes::SVG_UNSUPPORTED);
    }

    #[test]
    fn svg_path_needs_id_and_layer() {
        let got = codes_of(parse(r#"<path data-layer="sleeve" stroke-width="1" d="M 0 0 L 1 1"/>"#));
        assert_eq!(got[0].0, codes::SVG_STROKE_UNBOUND);
        let got = codes_of(parse(r#"<path id="a" stroke-width="1" d="M 0 0 L 1 1"/>"#));
        assert_eq!(got[0].0, codes::SVG_STROKE_UNBOUND);
        let got = codes_of(parse(r#"<path id="a" data-layer="face" stroke-width="1" d="M 0 0 L 1 1"/>"#));
        assert_eq!(got[0].0, codes::SVG_STROKE_UNBOUND);
        assert!(got[0].1.contains("layer=face"));
    }

    #[test]
    fn svg_single_subpath_only() {
        let got = codes_of(parse(
            r#"<path id="a" data-layer="sleeve" stroke-width="1" d="M 0 0 L 1 1 M 5 5 L 6 6"/>"#,
        ));
        assert!(got[0].1.contains("command=M"), "{got:?}");
        let got = codes_of(parse(r#"<path id="a" data-layer="sleeve" stroke-width="1" d="L 1 1"/>"#));
        assert!(got[0].1.contains("command=L"), "{got:?}");
    }

    #[test]
    fn svg_non_finite_rejected() {
        let got = codes_of(parse(
            r#"<path id="a" data-layer="sleeve" stroke-width="1" d="M 0 0 L 1e999 1"/>"#,
        ));
        assert_eq!(got[0].0, codes::SVG_UNSUPPORTED);
        let got = codes_of(parse(r#"<path id="a" data-layer="sleeve" stroke-width="1" d="M 0 0 L 1"/>"#));
        assert_eq!(got[0].0, codes::SVG_SYNTAX);
    }

    #[test]
    fn svg_write_parse_round_trip_is_bit_exact() {
        let p = |x: f64, y: f64, w: f64, hi: Option<[f64; 2]>, ho: Option<[f64; 2]>| StrokePoint {
            position: [x, y],
            width: w,
            handle_in: hi,
            handle_out: ho,
        };
        let strokes = vec![
            Stroke {
                id: "sleeve.front.upper".into(),
                layer: "sleeve".into(),
                role: StrokeRole::Outer,
                points: vec![
                    p(0.1 + 0.2, 1.0 / 3.0, 3.25, None, Some([5.000000000000001, 2.0])),
                    p(40.0, 20.5, 4.0, Some([30.0, 25.0]), None),
                    p(-0.0, 79.99999999999999, 2.5, None, None),
                ],
                closed: false,
                open_ends: vec!["fold.end".into()],
                corners: vec![1],
                anchors: vec!["elbow.R".into()],
                class: None,
            },
            Stroke {
                id: "ring&<\"x\">".into(),
                layer: "hand".into(),
                role: StrokeRole::Occlusion,
                points: vec![p(1.0, 1.0, 2.0, None, None), p(9.0, 1.0, 2.0, None, None), p(5.0, 7.0, 2.0, None, None)],
                closed: true,
                open_ends: vec![],
                corners: vec![],
                anchors: vec![],
                class: Some("cuff".into()),
            },
        ];
        let text = write_strokes(&strokes, CANVAS);
        let back = parse_strokes(&text, CANVAS, &layers(), "x.svg").unwrap();
        assert_eq!(back, strokes);
        for (a, b) in back.iter().zip(&strokes) {
            for (pa, pb) in a.points.iter().zip(&b.points) {
                assert_eq!(pa.position[0].to_bits(), pb.position[0].to_bits());
                assert_eq!(pa.position[1].to_bits(), pb.position[1].to_bits());
            }
        }
        assert!(!text.contains(" Q "));
        assert_eq!(write_strokes(&back, CANVAS), text);
    }
}
