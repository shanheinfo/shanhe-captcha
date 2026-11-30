//! 极简 JSON 读写，只覆盖本协议用到的结构，避免第三方依赖。

#[derive(Debug, Clone, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            J::Num(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        self.as_f64().map(|v| v as i64)
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            J::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[J]> {
        match self {
            J::Arr(v) => Some(v),
            _ => None,
        }
    }
    pub fn str_or(&self, key: &str, default: &str) -> String {
        self.get(key).and_then(|v| v.as_str()).unwrap_or(default).to_string()
    }
    pub fn num_or(&self, key: &str, default: f64) -> f64 {
        self.get(key).and_then(|v| v.as_f64()).unwrap_or(default)
    }

    pub fn dump(&self) -> String {
        let mut s = String::new();
        self.write(&mut s);
        s
    }

    fn write(&self, out: &mut String) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Num(v) => {
                if v.is_finite() && v.fract() == 0.0 && v.abs() < 9e15 {
                    out.push_str(&format!("{}", *v as i64));
                } else if v.is_finite() {
                    out.push_str(&format!("{}", v));
                } else {
                    out.push_str("null");
                }
            }
            J::Str(s) => write_str(out, s),
            J::Arr(items) => {
                out.push('[');
                for (i, v) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write(out);
                }
                out.push(']');
            }
            J::Obj(items) => {
                out.push('{');
                for (i, (k, v)) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_str(out, k);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

pub fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn obj(items: Vec<(&str, J)>) -> J {
    J::Obj(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

pub fn s(v: &str) -> J {
    J::Str(v.to_string())
}

/// 解析整段输入；结尾允许空白，其余多余内容返回 None。
pub fn parse(input: &str) -> Option<J> {
    let b: Vec<char> = input.chars().collect();
    let mut i = 0;
    let v = parse_value(&b, &mut i, 0)?;
    skip_ws(&b, &mut i);
    if i != b.len() {
        return None;
    }
    Some(v)
}

fn skip_ws(b: &[char], i: &mut usize) {
    while *i < b.len() && b[*i].is_whitespace() {
        *i += 1;
    }
}

fn parse_value(b: &[char], i: &mut usize, depth: usize) -> Option<J> {
    if depth > 64 {
        return None;
    }
    skip_ws(b, i);
    match b.get(*i)? {
        '{' => {
            *i += 1;
            let mut items = Vec::new();
            skip_ws(b, i);
            if b.get(*i) == Some(&'}') {
                *i += 1;
                return Some(J::Obj(items));
            }
            loop {
                skip_ws(b, i);
                let k = match parse_value(b, i, depth + 1)? {
                    J::Str(s) => s,
                    _ => return None,
                };
                skip_ws(b, i);
                if b.get(*i) != Some(&':') {
                    return None;
                }
                *i += 1;
                let v = parse_value(b, i, depth + 1)?;
                items.push((k, v));
                skip_ws(b, i);
                match b.get(*i) {
                    Some(',') => *i += 1,
                    Some('}') => {
                        *i += 1;
                        return Some(J::Obj(items));
                    }
                    _ => return None,
                }
            }
        }
        '[' => {
            *i += 1;
            let mut items = Vec::new();
            skip_ws(b, i);
            if b.get(*i) == Some(&']') {
                *i += 1;
                return Some(J::Arr(items));
            }
            loop {
                items.push(parse_value(b, i, depth + 1)?);
                skip_ws(b, i);
                match b.get(*i) {
                    Some(',') => *i += 1,
                    Some(']') => {
                        *i += 1;
                        return Some(J::Arr(items));
                    }
                    _ => return None,
                }
            }
        }
        '"' => {
            *i += 1;
            let mut out = String::new();
            loop {
                let c = *b.get(*i)?;
                *i += 1;
                match c {
                    '"' => return Some(J::Str(out)),
                    '\\' => {
                        let e = *b.get(*i)?;
                        *i += 1;
                        match e {
                            '"' => out.push('"'),
                            '\\' => out.push('\\'),
                            '/' => out.push('/'),
                            'n' => out.push('\n'),
                            'r' => out.push('\r'),
                            't' => out.push('\t'),
                            'b' => out.push('\u{8}'),
                            'f' => out.push('\u{c}'),
                            'u' => {
                                let mut cp = 0u32;
                                for _ in 0..4 {
                                    let d = b.get(*i)?.to_digit(16)?;
                                    *i += 1;
                                    cp = cp * 16 + d;
                                }
                                // 代理对。
                                if (0xd800..0xdc00).contains(&cp) {
                                    if b.get(*i) == Some(&'\\') && b.get(*i + 1) == Some(&'u') {
                                        *i += 2;
                                        let mut lo = 0u32;
                                        for _ in 0..4 {
                                            let d = b.get(*i)?.to_digit(16)?;
                                            *i += 1;
                                            lo = lo * 16 + d;
                                        }
                                        if (0xdc00..0xe000).contains(&lo) {
                                            cp = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00);
                                        }
                                    }
                                }
                                out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                            }
                            _ => return None,
                        }
                    }
                    c if (c as u32) < 0x20 => return None,
                    c => out.push(c),
                }
            }
        }
        't' => {
            if b[*i..].starts_with(&['t', 'r', 'u', 'e']) {
                *i += 4;
                Some(J::Bool(true))
            } else {
                None
            }
        }
        'f' => {
            if b[*i..].starts_with(&['f', 'a', 'l', 's', 'e']) {
                *i += 5;
                Some(J::Bool(false))
            } else {
                None
            }
        }
        'n' => {
            if b[*i..].starts_with(&['n', 'u', 'l', 'l']) {
                *i += 4;
                Some(J::Null)
            } else {
                None
            }
        }
        _ => {
            let start = *i;
            if b.get(*i) == Some(&'-') {
                *i += 1;
            }
            while *i < b.len() && (b[*i].is_ascii_digit() || matches!(b[*i], '.' | 'e' | 'E' | '+' | '-')) {
                *i += 1;
            }
            if *i == start {
                return None;
            }
            let text: String = b[start..*i].iter().collect();
            text.parse::<f64>().ok().map(J::Num)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let src = r#"{"id":"ab","x":12.5,"trail":[{"t":0,"x":0,"y":0}],"ok":true,"n":null}"#;
        let v = parse(src).unwrap();
        assert_eq!(v.get("x").unwrap().as_f64(), Some(12.5));
        assert_eq!(v.get("trail").unwrap().as_arr().unwrap().len(), 1);
        let again = parse(&v.dump()).unwrap();
        assert_eq!(v, again);
    }

    #[test]
    fn rejects_trailing() {
        assert!(parse("{\"a\":1} {\"b\":2}").is_none());
        assert!(parse("{\"a\":1}x").is_none());
        assert!(parse("{\"a\":1}  ").is_some());
    }

    #[test]
    fn escapes() {
        let v = parse(r#""a\"b\\c\u4e2d""#).unwrap();
        assert_eq!(v.as_str(), Some("a\"b\\c中"));
    }
}