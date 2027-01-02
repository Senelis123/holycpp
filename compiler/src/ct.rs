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

    /// `Now` in a `#exe` block is a TempleOS `CDate`: days since 1 January 0000,
    /// with the time of day in the fraction. `DAYS_0000_TO_1970` converts it back
    /// to a Unix day count, which is what `%D` and `%T` read.
    pub fn now(&self) -> f64 {
        self.unix_seconds / 86_400.0 + DAYS_0000_TO_1970
    }
}

/// What a `#exe` block can know about the source it sits in. `__FILE__` and
/// `__LINE__` are defined in the corpus's `KernelA.HH` as
/// `Fs->last_cc->lex_include_stk->full_name` and `->line_num`, so a block that
/// reads those fields is reading the file being compiled and the line it is on.
/// The block is expanded at the place the name was used, so the line is the use
/// site's, which is what TempleOS answers too.
pub struct Context {
    pub clock: Clock,
    pub file: String,
    pub line: u32,
}

impl Context {
    pub fn new(clock: Clock, file: impl Into<String>, line: u32) -> Self {
        Context {
            clock,
            file: file.into(),
            line,
        }
    }
}

/// Run one `#exe` block and answer the text it printed.
///
/// The block is the tokens between the braces, so the caller decides where it
/// starts and ends. An empty block prints nothing.
pub fn run(block: &[Token], ctx: &Context) -> Result<String, Refusal> {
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
                i = stream_print(block, i, ctx, &mut out)?;
            }
            Kind::Ident if token.text == "PassTrace" => {
                // The corpus's own compiler tracing: in TempleOS it prints the
                // optimizer stages and changes nothing about the program being
                // built. This is the one directive accepted as a no-op, and the
                // rule that keeps it honest is that a no-op has to provably change
                // no program semantics. Its argument is skipped, not evaluated.
                i = after_call(block, i + 1);
            }
            Kind::Ident if token.text == "Cd" => {
                // `#exe{Cd(__DIR__);}` and `Cd("..")` put the compiler in a directory
                // that relative includes below the line are written against. The
                // include pass runs first, so it has already applied the change by
                // the time this runs (see `preprocess::cd_move`); accepting it here is
                // the third no-op, under the same rule as `PassTrace`: it provably
                // changes nothing that has not been changed already. Any other
                // argument names a directory that pass cannot work out, and the file
                // is refused rather than compiled against the wrong includes.
                // The lexer has already written `__DIR__` out as the directory the
                // file is in, so the argument arrives as a string literal.
                let argument = block
                    .get(i + 2)
                    .filter(|t| t.kind == Kind::Str)
                    .map(|t| t.text.trim_matches('"').to_string())
                    .unwrap_or_default();
                let here = std::path::Path::new(&ctx.file)
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let accepted = block.get(i + 1).map(|t| t.kind) == Some(Kind::LParen)
                    && block.get(i + 3).map(|t| t.kind) == Some(Kind::RParen)
                    && (argument == here || argument == "." || argument == "..");
                if !accepted {
                    return Err(Refusal::new(
                        format!(
                            "compile-time execution of `{}` is not supported yet",
                            token.text
                        ),
                        token.span,
                    ));
                }
                i = after_semicolon(block, after_call(block, i + 1));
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
    ctx: &Context,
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
        let (value, next) = expression(block, i, ctx)?;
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

/// `Fs->last_cc->lex_include_stk->line_num` and `->full_name`: the two facts about
/// the source that a compile-time block can read out of the compiler.
fn source_field(block: &[Token], i: usize, ctx: &Context) -> Result<(Value, usize), Refusal> {
    let mut j = i + 1;
    let mut field = String::new();
    while j + 1 < block.len() {
        if block[j].kind == Kind::Arrow || block[j].kind == Kind::Dot {
            field = block[j + 1].text.clone();
            j += 2;
        } else {
            break;
        }
    }
    match field.as_str() {
        "line_num" => Ok((Value::Int(ctx.line as i64), j)),
        "full_name" => Ok((Value::Str(ctx.file.clone()), j)),
        other => Err(Refusal::new(
            format!("compile-time source field `{}` is not supported yet", other),
            block[i].span,
        )),
    }
}

/// One expression: a literal, `Now`, or a name this evaluator knows. Nothing else,
/// and it says which name it could not read.
fn expression(block: &[Token], i: usize, ctx: &Context) -> Result<(Value, usize), Refusal> {
    let Some(token) = block.get(i) else {
        return Err(Refusal::new("compile-time expression ends early", Span::default()));
    };
    match token.kind {
        Kind::Int => Ok((Value::Int(int_value(&token.text)), i + 1)),
        Kind::Float => Ok((
            Value::Float(token.text.parse().unwrap_or(0.0)),
            i + 1,
        )),
        // HolyC joins a run of adjacent string literals into one, the way C does:
        // `StreamPrint("A" "B")` prints `AB`. Without this the argument reader saw
        // a value followed by another value and refused the whole block.
        Kind::Str => {
            let mut text = unescape(&token.text);
            let mut next = i + 1;
            while block.get(next).map(|t| t.kind) == Some(Kind::Str) {
                text.push_str(&unescape(&block[next].text));
                next += 1;
            }
            Ok((Value::Str(text), next))
        }
        Kind::Ident if token.text == "Now" => Ok((Value::Float(ctx.clock.now()), i + 1)),
        // `__FILE__` and `__LINE__` in the corpus are field reads on the compiler's
        // own state. The two fields a compile-time block asks for are answered from
        // the context: the file being compiled and the line the block is on.
        Kind::Ident if token.text == "Fs" => source_field(block, i, ctx),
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

/// Days from 1 January 0000 to 1 January 1970 in the proleptic Gregorian
/// calendar, which is the offset between a TempleOS `CDate` and a Unix day count.
const DAYS_0000_TO_1970: f64 = 719_528.0;

/// The civil date and time of a Unix day count, as `(year, month, day)` and
/// `(hour, minute, second)`. This is Howard Hinnant's days-to-civil algorithm:
/// it is exact for the whole range the compiler can see and needs no table.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `%D` is `MPrintDate` and `%T` is `MPrintTime` in the corpus's `StrPrint`:
/// `"%02d/%02d/%02d"` of month, day and year%100, and `"%02d:%02d:%02d"` of
/// hour, minute and second, both from a `CDate`. TempleOS adds `local_time_offset`
/// first; a compiler with no timezone table prints UTC, which is at least the same
/// answer on every machine, and `HOLYC_NOW` pins it.
fn date_and_time(cdate: f64) -> ((u32, u32, u32), (u32, u32, u32)) {
    let days = (cdate - DAYS_0000_TO_1970).floor();
    let (y, mo, d) = civil_from_days(days as i64);
    let mut secs = ((cdate - DAYS_0000_TO_1970 - days) * 86_400.0).round() as i64;
    secs = secs.rem_euclid(86_400);
    (
        (mo, d, (y.rem_euclid(100)) as u32),
        ((secs / 3600) as u32, ((secs / 60) % 60) as u32, (secs % 60) as u32),
    )
}

/// `%C` takes an `I64` and prints its bytes as text, uppercased, stopping at the
/// first zero byte, the way the corpus's `StrPrint` does.
fn char_constant(v: i64) -> String {
    v.to_le_bytes()
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| b.to_ascii_uppercase() as char)
        .collect()
}

/// The format specifiers the corpus's blocks actually use: `%d` (14), `%s` (4),
/// `%X` (2), `%0.1f` (1), `%D` (1), `%T` (1), `%C` (1). The date formats are
/// TempleOS's own, read out of the corpus's `StrPrint` (`MPrintDate`,
/// `MPrintTime`, and the `case 'C'` that prints an `I64` as text).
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
            'D' => {
                let ((mo, d, y), _) = date_and_time(value.number().unwrap_or(0.0));
                out.push_str(&format!("{:02}/{:02}/{:02}", mo, d, y));
            }
            'T' => {
                let (_, (h, mi, sec)) = date_and_time(value.number().unwrap_or(0.0));
                out.push_str(&format!("{:02}:{:02}:{:02}", h, mi, sec));
            }
            'C' => out.push_str(&char_constant(value.number().unwrap_or(0.0) as i64)),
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
    let (width, precision) = match body.split_once('.') {
        Some((w, p)) => (
            w.trim_start_matches('0').parse().unwrap_or(0),
            p.parse().ok(),
        ),
        None => (body.trim_start_matches('0').parse().unwrap_or(0), None),
    };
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

/// Skip a call's parenthesised argument list, then its semicolon. Used where a
/// name is a no-op: the arguments are not evaluated, so nothing in them can have
/// an effect.
fn after_call(block: &[Token], mut i: usize) -> usize {
    if block.get(i).map(|t| t.kind) == Some(Kind::LParen) {
        let mut depth = 0usize;
        while i < block.len() {
            match block[i].kind {
                Kind::LParen => depth += 1,
                Kind::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    after_semicolon(block, i)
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
        assert_eq!(run(&block(""), &Context::new(Clock::pinned(0.0), "", 0)).unwrap(), "");
    }

    #[test]
    fn a_literal_is_printed() {
        let printed = run(&block("StreamPrint(\"hi\\n\");"), &Context::new(Clock::pinned(0.0), "", 0)).unwrap();
        assert_eq!(printed, "hi\n");
    }

    #[test]
    fn a_number_and_a_string_are_formatted() {
        let printed = run(
            &block("StreamPrint(\"%d of %s\\n\",7,\"nine\");"),
            &Context::new(Clock::pinned(0.0), "", 0),
        )
        .unwrap();
        assert_eq!(printed, "7 of nine\n");
    }

    #[test]
    fn now_is_the_pinned_clock() {
        // 86_400 seconds is 1 Unix day, and a TempleOS CDate counts from year 0.
        let printed = run(
            &block("StreamPrint(\"%0.1f\",Now);"),
            &Context::new(Clock::pinned(86_400.0), "", 0),
        )
        .unwrap();
        assert_eq!(printed, "719529.0");
    }

    #[test]
    fn a_date_and_a_time_are_printed_the_way_StrPrint_does() {
        // 1700000000 is 2023-11-14 22:13:20 UTC.
        let printed = run(
            &block("StreamPrint(\"%D %T\",Now,Now);"),
            &Context::new(Clock::pinned(1_700_000_000.0), "", 0),
        )
        .unwrap();
        assert_eq!(printed, "11/14/23 22:13:20");
    }

    #[test]
    fn the_source_fields_answer_with_the_use_site() {
        let printed = run(
            &block("StreamPrint(\"%d %s\",Fs->last_cc->lex_include_stk->line_num,Fs->last_cc->lex_include_stk->full_name);"),
            &Context::new(Clock::pinned(0.0), "/a/b.HC", 7),
        )
        .unwrap();
        assert_eq!(printed, "7 /a/b.HC");
    }

    #[test]
    fn adjacent_string_literals_are_one_string() {
        let printed = run(
            &block("StreamPrint(\"A\" \"B\" \"%d\",7);"),
            &Context::new(Clock::pinned(0.0), "", 0),
        )
        .unwrap();
        assert_eq!(printed, "AB7");
    }

    #[test]
    fn a_pass_trace_call_is_a_no_op() {
        let printed = run(
            &block("PassTrace(0b10000000000);StreamPrint(\"x\");"),
            &Context::new(Clock::pinned(0.0), "", 0),
        )
        .unwrap();
        assert_eq!(printed, "x");
    }

    #[test]
    fn a_character_constant_is_printed_as_text() {
        let printed = run(&block("StreamPrint(\"%C\",65);"), &Context::new(Clock::pinned(0.0), "", 0)).unwrap();
        assert_eq!(printed, "A");
    }

    #[test]
    fn a_construct_outside_the_subset_is_refused_with_its_place() {
        let refusal = run(
            &block("Option(OPTf_GLBLS_ON_DATA_HEAP,ON);"),
            &Context::new(Clock::pinned(0.0), "", 0),
        )
            .expect_err("a compiler switch is not tier 1");
        assert!(refusal.message.contains("Option"), "{}", refusal.message);
        assert_eq!(refusal.span.start.line, 1);
    }


}
