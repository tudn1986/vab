use std::io::Read;

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= hay.len() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

fn streams(pdf: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(s) = find(pdf, b"stream", pos) {
        if s >= 3 && &pdf[s - 3..s] == b"end" {
            pos = s + 6;
            continue;
        }
        let mut start = s + 6;
        if pdf.get(start) == Some(&b'\r') {
            start += 1;
        }
        if pdf.get(start) == Some(&b'\n') {
            start += 1;
        }
        let Some(e) = find(pdf, b"endstream", start) else {
            break;
        };
        let dict_from = s.saturating_sub(400);
        let dict = &pdf[dict_from..s];
        let raw = &pdf[start..e];
        if dict.windows(11).any(|w| w == b"FlateDecode") {
            let mut d = flate2::read::ZlibDecoder::new(raw);
            let mut buf = Vec::new();
            if d.by_ref()
                .take(8 * 1024 * 1024)
                .read_to_end(&mut buf)
                .is_ok()
            {
                out.push(buf);
            }
        } else if !dict.windows(6).any(|w| w == b"Filter") {
            out.push(raw.to_vec());
        }
        pos = e + 9;
        if out.len() > 2000 {
            break;
        }
    }
    out
}

fn decode_string(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xFE && b[1] == 0xFF {
        let u: Vec<u16> = b[2..]
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u);
    }
    b.iter().map(|&c| c as char).collect()
}

fn literal(s: &[u8], mut i: usize) -> (Vec<u8>, usize) {
    let mut depth = 0;
    let mut out = Vec::new();
    while i < s.len() {
        let c = s[i];
        match c {
            b'(' => {
                if depth > 0 {
                    out.push(c);
                }
                depth += 1;
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return (out, i + 1);
                }
                out.push(c);
            }
            b'\\' if i + 1 < s.len() => {
                i += 1;
                match s[i] {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'0'..=b'7' => {
                        let mut v = 0u32;
                        let mut k = 0;
                        while k < 3 && i < s.len() && (b'0'..=b'7').contains(&s[i]) {
                            v = v * 8 + u32::from(s[i] - b'0');
                            i += 1;
                            k += 1;
                        }
                        out.push(v as u8);
                        continue;
                    }
                    x => out.push(x),
                }
            }
            _ => out.push(c),
        }
        i += 1;
    }
    (out, i)
}

fn text_of_stream(s: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0;
    let mut pending = String::new();
    while i < s.len() {
        match s[i] {
            b'(' => {
                let (b, j) = literal(s, i);
                pending.push_str(&decode_string(&b));
                i = j;
                continue;
            }
            b'T' if i + 1 < s.len() && (s[i + 1] == b'j' || s[i + 1] == b'J') => {
                out.push_str(&pending);
                pending.clear();
                i += 2;
                continue;
            }
            b'\'' | b'"' => {
                out.push('\n');
                out.push_str(&pending);
                pending.clear();
            }
            b'T' if i + 1 < s.len()
                && (s[i + 1] == b'd' || s[i + 1] == b'D' || s[i + 1] == b'*') =>
            {
                pending.clear();
                out.push('\n');
            }
            b'E' if i + 1 < s.len() && s[i + 1] == b'T' => out.push('\n'),
            _ => {}
        }
        i += 1;
    }
    out
}

pub fn text_of(pdf: &[u8]) -> String {
    if !pdf.starts_with(b"%PDF") {
        return String::new();
    }
    let mut out = String::new();
    for st in streams(pdf) {
        if !st.windows(2).any(|w| w == b"Tj" || w == b"TJ") {
            continue;
        }
        for line in text_of_stream(&st).lines() {
            let l = line.trim();
            if l.is_empty() {
                continue;
            }
            let good = l
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace() || ".,:;/-()%".contains(*c))
                .count();
            if good * 10 >= l.chars().count() * 8 {
                out.push_str(l);
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn plain_text_stream() {
        let pdf = b"%PDF-1.4\n1 0 obj<</Length 44>>stream\nBT /F1 12 Tf (Hoa don so 123) Tj ET\nBT (Tong cong 1000) Tj ET\nendstream\nendobj\n%%EOF";
        let t = super::text_of(pdf);
        assert!(t.contains("Hoa don so 123"), "{t}");
        assert!(t.contains("Tong cong 1000"));
        assert_eq!(super::text_of(b"not a pdf"), "");
    }
}
