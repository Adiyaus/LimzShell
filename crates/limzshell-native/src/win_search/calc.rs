const MAX_CALC_INPUT_LEN: usize = 128;
const MAX_CALC_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickCalcResult {
    pub display: String,
    pub plain: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CalcTok {
    Num(f64),
    Plus,
    Minus,
    Mul,
    Div,
    Mod,
    LParen,
    RParen,
}

fn tokenize_quick_calc(input: &str) -> Option<Vec<CalcTok>> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_CALC_INPUT_LEN {
        return None;
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let mut tokens = Vec::with_capacity(16);
    let mut i = 0usize;
    let mut binary_ops = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            let mut has_dot = false;
            let mut has_digit = false;
            let mut buf = String::new();
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    has_digit = true;
                    buf.push(c);
                    i += 1;
                } else if c == '.' && !has_dot {
                    has_dot = true;
                    buf.push(c);
                    i += 1;
                } else if c == ',' && has_digit && !has_dot {
                    // Grouping comma only valid when followed by a digit.
                    if chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()) {
                        i += 1;
                    } else {
                        return None;
                    }
                } else {
                    break;
                }
            }
            if !has_digit || i == start {
                return None;
            }
            // Reject identifiers glued directly to numbers (e.g. "1Password") except shorthand 'x'/'X'.
            if let Some(&next) = chars.get(i) {
                if next.is_alphabetic() && next != 'x' && next != 'X' {
                    return None;
                }
            }
            let val: f64 = buf.parse().ok()?;
            if !val.is_finite() {
                return None;
            }
            tokens.push(CalcTok::Num(val));
            continue;
        }
        match ch {
            '+' => {
                if matches!(tokens.last(), Some(CalcTok::Num(_) | CalcTok::RParen)) {
                    binary_ops += 1;
                }
                tokens.push(CalcTok::Plus);
                i += 1;
            }
            '-' | '\u{2212}' => {
                if matches!(tokens.last(), Some(CalcTok::Num(_) | CalcTok::RParen)) {
                    binary_ops += 1;
                }
                tokens.push(CalcTok::Minus);
                i += 1;
            }
            '*' | '\u{00D7}' => {
                binary_ops += 1;
                tokens.push(CalcTok::Mul);
                i += 1;
            }
            'x' | 'X' => {
                // Treat 'x'/'X' as multiplication only between numeric/paren operands.
                let prev_ok = matches!(tokens.last(), Some(CalcTok::Num(_) | CalcTok::RParen));
                let mut look = i + 1;
                while look < chars.len() && chars[look].is_whitespace() {
                    look += 1;
                }
                let next_ok = chars
                    .get(look)
                    .is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | '(' | '+' | '-'));
                if !prev_ok || !next_ok {
                    return None;
                }
                binary_ops += 1;
                tokens.push(CalcTok::Mul);
                i += 1;
            }
            '/' | '\u{00F7}' => {
                binary_ops += 1;
                tokens.push(CalcTok::Div);
                i += 1;
            }
            '%' => {
                binary_ops += 1;
                tokens.push(CalcTok::Mod);
                i += 1;
            }
            '(' => {
                tokens.push(CalcTok::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(CalcTok::RParen);
                i += 1;
            }
            _ => return None,
        }
    }

    if binary_ops == 0 {
        return None;
    }
    Some(tokens)
}

struct CalcParser<'a> {
    tokens: &'a [CalcTok],
    pos: usize,
    depth: usize,
}

impl<'a> CalcParser<'a> {
    fn peek(&self) -> Option<CalcTok> {
        self.tokens.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                CalcTok::Plus => {
                    self.pos += 1;
                    lhs += self.parse_term()?;
                }
                CalcTok::Minus => {
                    self.pos += 1;
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
            if !lhs.is_finite() {
                return None;
            }
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                CalcTok::Mul => {
                    self.pos += 1;
                    lhs *= self.parse_unary()?;
                }
                CalcTok::Div => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs /= rhs;
                }
                CalcTok::Mod => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
            if !lhs.is_finite() {
                return None;
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        if self.depth >= MAX_CALC_DEPTH {
            return None;
        }
        match self.peek()? {
            CalcTok::Plus => {
                self.pos += 1;
                self.depth += 1;
                let v = self.parse_unary();
                self.depth -= 1;
                v
            }
            CalcTok::Minus => {
                self.pos += 1;
                self.depth += 1;
                let v = self.parse_unary().map(|n| -n);
                self.depth -= 1;
                v
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()? {
            CalcTok::Num(v) => {
                self.pos += 1;
                Some(v)
            }
            CalcTok::LParen => {
                if self.depth >= MAX_CALC_DEPTH {
                    return None;
                }
                self.pos += 1;
                self.depth += 1;
                let val = self.parse_expr()?;
                self.depth -= 1;
                if self.peek() != Some(CalcTok::RParen) {
                    return None;
                }
                self.pos += 1;
                Some(val)
            }
            _ => None,
        }
    }
}

fn format_grouped_int(int_part: &str) -> String {
    let bytes = int_part.as_bytes();
    let mut out = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (bytes.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn format_calc_value(value: f64) -> Option<QuickCalcResult> {
    if !value.is_finite() {
        return None;
    }
    // Snap near-zero and near-integer floating artifacts (e.g. 1500 * 107.3 -> 160950.00000000003).
    let clean = if value.abs() < 1e-12 {
        0.0
    } else {
        (value * 1e9).round() / 1e9
    };
    if !clean.is_finite() || clean.abs() > 1e15 {
        return None;
    }
    let neg = clean.is_sign_negative() && clean != 0.0;
    let abs_v = clean.abs();
    let raw = if (abs_v - abs_v.round()).abs() < 1e-9 {
        format!("{}", abs_v.round() as i64)
    } else {
        let s = format!("{abs_v:.9}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        trimmed.to_string()
    };
    let sign = if neg { "-" } else { "" };
    let plain = format!("{sign}{raw}");
    let grouped = if let Some((int_p, frac_p)) = raw.split_once('.') {
        format!("{sign}{}.{frac_p}", format_grouped_int(int_p))
    } else {
        format!("{sign}{}", format_grouped_int(&raw))
    };
    Some(QuickCalcResult {
        display: format!("= {grouped}"),
        plain,
    })
}

pub fn evaluate_quick_calc(query: &str) -> Option<QuickCalcResult> {
    let tokens = tokenize_quick_calc(query)?;
    let mut parser = CalcParser {
        tokens: &tokens,
        pos: 0,
        depth: 0,
    };
    let val = parser.parse_expr()?;
    if parser.pos != tokens.len() {
        return None;
    }
    format_calc_value(val)
}
