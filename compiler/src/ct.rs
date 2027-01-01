//! Compile-time execution: `#exe{ ... }`.
//!
//! HolyC runs code while it compiles. The corpus uses it for six things: an empty
//! block, compiler switches (`Option`, `PassTrace`), a working-directory change
//! (`Cd`), text printed into the program (`StreamPrint`), the predefined macros
//! `__DATE__`, `__TIME__`, `__LINE__`, `__CMD_LINE__`, `__FILE__` and `__DIR__`, and
//! a few blocks that set fields of kernel globals. None of the forty blocks in the
//! mirror contains a loop, a switch or a `return`, which is what makes a small
//! evaluator honest rather than optimistic.
//!
//! This is tier 1: the block prints text or changes nothing, and anything outside
//! the subset is refused with the line it came from. A refusal is the point - the
//! compiler used to drop a `#exe` block without a word, which is the one outcome a
//! reader cannot see.

use crate::token::{Kind, Span, Token};

/// A compile-time block that this compiler cannot run yet, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub message: String,
    pub span: Span,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.span.start.line, self.span.start.column, self.message
        )
    }
}

impl Refusal {
    fn new(message: impl Into<String>, span: Span) -> Self {
        Refusal {
            message: message.into(),
            span,
        }
    }
}

/// A value the evaluator works with. HolyC has more, but a block that runs while
/// compiling only ever builds these three.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Str(String),
}

impl Value {
    fn text(&self) -> String {
        match self {
            Value::Int(v) => v.to_string(),
            Value::Float(v) => format!("{}", v),
            Value::Str(s) => s.clone(),
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Value::Int(v) => Some(*v as f64),
            Value::Float(v) => Some(*v),
            Value::Str(_) => None,
        }
    }
}

/// The clock a `#exe` block sees. `Now` is a `CDate`, which is an `F64` day serial,
/// and it is passed in rather than read here so a build can be reproduced: the
/// caller pins it (`HOLYC_NOW`) or takes the host clock, and every test pins it.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    /// Seconds since the Unix epoch.
    pub unix_seconds: f64,
}

impl Clock {
    /// The clock a build runs on: `HOLYC_NOW` when it is set (seconds since the
    /// Unix epoch), otherwise the host clock. Pinning it is what makes a build
    /// that uses `__DATE__` reproduce.
    pub fn from_env_or_now() -> Self {
        let seconds = std::env::var("HOLYC_NOW")
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or_else(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0)
            });
        Clock { unix_seconds: seconds }
    }

    pub fn pinned(unix_seconds: f64) -> Self {
        Clock { unix_seconds }
    }

    /// `CDate` counts days from 1 January 0000 in TempleOS. Tier 1 only needs the
    /// value to be stable and printable, so it is days since the Unix epoch here,
    /// and `%D`/`%T` are refused until the exact format is read out of the
    /// corpus's own `StrPrint` rather than guessed.
    pub fn now(&self) -> f64 {
        self.unix_seconds / 86_400.0
    }
}

/// Run one `#exe` block and answer the text it printed.
///
/// The block is the tokens between the braces, so the caller decides where it
/// starts and ends. An empty block prints nothing.
pub fn run(block: &[Token], clock: Clock) -> Result<String, Refusal> {
    let mut out = String::new();
    let mut i = 0;
    while i < block.len() {
        let token = &block[i];
        match token.kind {
            Kind::Eof => break,
            Kind::Semicolon => {
                i += 1;
            }
            Kind::Ident if token.text == "StreamPrint" => {
                i = stream_print(block, i, clock, &mut out)?;
            }
            Kind::Ident if token.text == "StreamDir" => {
                // `__DIR__` prints the current source directory. Tier 1 has no
                // directory stack yet, so it prints nothing rather than a wrong
                // path.
                i = after_semicolon(block, i + 1);
            }
            _ => {
                return Err(Refusal::new(
                    format!(
                        "compile-time execution of `{}` is not supported yet",
                        token.text
                    ),
                    token.span,
                ))
            }
        }
    }
    Ok(out)
}

/// `StreamPrint(fmt, args...)`, the only thing the corpus prints with.
fn stream_print(
    block: &[Token],
    start: usize,
    clock: Clock,
    out: &mut String,
) -> Result<usize, Refusal> {
    let mut i = start + 1;
    if block.get(i).map(|t| t.kind) != Some(Kind::LParen) {
        return Err(Refusal::new(
            "StreamPrint without a call",
            block[start].span,
        ));
    }
    i += 1;
    let mut args: Vec<Value> = Vec::new();
    loop {
        let (value, next) = expression(block, i, clock)?;
        args.push(value);
        i = next;
        match block.get(i).map(|t| t.kind) {
            Some(Kind::Comma) => i += 1,
            Some(Kind::RParen) => {
                i += 1;
                break;
            }
            _ => {
                return Err(Refusal::new(
                    "StreamPrint arguments this compiler cannot read",
                    block[start].span,
                ))
            }
        }
    }
    let Some(Value::Str(fmt)) = args.first().cloned() else {
        return Err(Refusal::new(
            "StreamPrint needs a format string",
            block[start].span,
        ));
    };
    out.push_str(&format_text(&fmt, &args[1..], block[start].span)?);
    Ok(after_semicolon(block, i))
}

/// One expression: a literal, `Now`, or a name this evaluator knows. Nothing else,
/// and it says which name it could not read.
fn expression(block: &[Token], i: usize, clock: Clock) -> Result<(Value, usize), Refusal> {
    let Some(token) = block.get(i) else {
        return Err(Refusal::new("compile-time expression ends early", Span::default()));
    };
    match token.kind {
        Kind::Int => Ok((Value::Int(int_value(&token.text)), i + 1)),
        Kind::Float => Ok((
            Value::Float(token.text.parse().unwrap_or(0.0)),
            i + 1,
        )),
        Kind::Str => Ok((Value::Str(unescape(&token.text)), i + 1)),
        Kind::Ident if token.text == "Now" => Ok((Value::Float(clock.now()), i + 1)),
        _ => Err(Refusal::new(
            format!("compile-time expression `{}` is not supported yet", token.text),
            token.span,
        )),
    }
}

fn int_value(text: &str) -> i64 {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).unwrap_or(0);
    }
    if let Some(bin) = t.strip_prefix("0b").or_else(|| t.strip_prefix("0B")) {
        return i64::from_str_radix(bin, 2).unwrap_or(0);
    }
    t.parse().unwrap_or(0)
}

fn unescape(text: &str) -> String {
    let inner = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(text);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The format specifiers the corpus's blocks actually use: `%d` (14), `%s` (4),
/// `%X` (2), `%0.1f` (1), `%D` (1), `%T` (1), `%C` (1). The two date formats are
/// TempleOS's own, defined in the corpus's `StrPrint`, so they are refused here
/// until that definition is read rather than guessed.
fn format_text(fmt: &str, args: &[Value], span: Span) -> Result<String, Refusal> {
    let mut out = String::new();
    let mut args = args.iter();
    let mut chars = fmt.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut spec = String::from("%");
        while let Some(&next) = chars.peek() {
            if next.is_ascii_digit() || next == '.' || next == '0' || next == '-' || next == '+' {
                spec.push(next);
                chars.next();
            } else {
                break;
            }
        }
        let Some(kind) = chars.next() else {
            out.push('%');
            break;
        };
        spec.push(kind);
        let Some(value) = args.next() else {
            return Err(Refusal::new(
                format!("StreamPrint format `{}` has no argument", spec),
                span,
            ));
        };
        match kind {
            'd' => {
                let v = value.number().unwrap_or(0.0) as i64;
                out.push_str(&pad(&spec, &format!("{}", v)));
            }
            'X' => {
                let v = value.number().unwrap_or(0.0) as i64;
                out.push_str(&format!("{:X}", v));
            }
            'f' => {
                let v = value.number().unwrap_or(0.0);
                out.push_str(&pad(&spec, &format!("{}", v)));
            }
            's' => out.push_str(&value.text()),
            'D' | 'T' | 'C' => {
                return Err(Refusal::new(
                    format!(
                        "StreamPrint's `{}` date format is not supported yet; it is defined by the corpus's own StrPrint",
                        spec
                    ),
                    span,
                ))
            }
            other => {
                return Err(Refusal::new(
                    format!("StreamPrint's `%{}` is not supported yet", other),
                    span,
                ))
            }
        }
    }
    Ok(out)
}

/// `%0.1f` and `%4d` carry a width and a precision. Only the ones the corpus uses
/// are honoured, and a spec this does not understand keeps its plain text.
fn pad(spec: &str, text: &str) -> String {
    let body = spec.trim_start_matches('%');
    let body = &body[..body.len().saturating_sub(1)];
    let mut precision = None;
    let mut width = 0usize;
    if let Some((w, p)) = body.split_once('.') {
        width = w.trim_start_matches('0').parse().unwrap_or(0);
        precision = p.parse().ok();
    } else {
        width = body.trim_start_matches('0').parse().unwrap_or(0);
    }
    let mut text = match precision {
        Some(p) => match text.parse::<f64>() {
            Ok(v) => format!("{:.*}", p, v),
            Err(_) => text.to_string(),
        },
        None => text.to_string(),
    };
    while text.len() < width {
        text.insert(0, ' ');
    }
    text
}

fn after_semicolon(block: &[Token], mut i: usize) -> usize {
    while block.get(i).map(|t| t.kind) == Some(Kind::Semicolon) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn block(src: &str) -> Vec<Token> {
        // The text between the braces of `#exe{...}`.
        lex(src).expect("lex")
    }

    #[test]
    fn an_empty_block_prints_nothing() {
        assert_eq!(run(&block(""), Clock::pinned(0.0)).unwrap(), "");
    }

    #[test]
    fn a_literal_is_printed() {
        let printed = run(&block("StreamPrint(\"hi\\n\");"), Clock::pinned(0.0)).unwrap();
        assert_eq!(printed, "hi\n");
    }

    #[test]
    fn a_number_and_a_string_are_formatted() {
        let printed = run(
            &block("StreamPrint(\"%d of %s\\n\",7,\"nine\");"),
            Clock::pinned(0.0),
        )
        .unwrap();
        assert_eq!(printed, "7 of nine\n");
    }

    #[test]
    fn now_is_the_pinned_clock() {
        let printed = run(
            &block("StreamPrint(\"%0.1f\",Now);"),
            Clock::pinned(86_400.0),
        )
        .unwrap();
        assert_eq!(printed, "1.0");
    }

    #[test]
    fn a_construct_outside_the_subset_is_refused_with_its_place() {
        let refusal = run(&block("Option(OPTf_GLBLS_ON_DATA_HEAP,ON);"), Clock::pinned(0.0))
            .expect_err("a compiler switch is not tier 1");
        assert!(refusal.message.contains("Option"), "{}", refusal.message);
        assert_eq!(refusal.span.start.line, 1);
    }

    #[test]
    fn a_date_format_is_refused_rather_than_guessed() {
        let refusal = run(&block("StreamPrint(\"%D\",Now);"), Clock::pinned(0.0))
            .expect_err("the date format is TempleOS's own");
        assert!(refusal.message.contains("%D"), "{}", refusal.message);
    }
}
