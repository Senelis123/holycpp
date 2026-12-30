//! The HolyC++ lexer.
//!
//! It turns bytes into tokens and never guesses: anything it does not recognise
//! is an error with a line, a column and the offending text, because a lexer that
//! silently skips what it does not know is how a language quietly stops being
//! what its specification says.

use crate::token::{keyword, Kind, Pos, Span, Token};

/// A lexical error, always with the span that caused it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LexError {
    pub message: String,
    pub span: Span,
}

impl LexError {
    fn new(message: impl Into<String>, span: Span) -> Self {
        LexError {
            message: message.into(),
            span,
        }
    }
}

impl std::fmt::Display for LexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.span.start.line, self.span.start.column, self.message
        )
    }
}

pub struct Lexer<'a> {
    src: &'a str,
    rest: &'a str,
    line: u32,
    column: u32,
    offset: u32,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Lexer {
            src,
            rest: src,
            line: 1,
            column: 1,
            offset: 0,
        }
    }

    /// Every token in the source, ending with `Eof`.
    pub fn tokenize(mut self) -> Result<Vec<Token>, LexError> {
        let mut out = Vec::new();
        loop {
            self.skip_trivia()?;
            let start = self.pos();
            let Some(c) = self.peek() else {
                out.push(Token::new(Kind::Eof, "", Span::new(start, start)));
                return Ok(out);
            };
            let token = self.next_token(c, start)?;
            out.push(token);
        }
    }

    fn pos(&self) -> Pos {
        Pos::new(self.line, self.column, self.offset)
    }

    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn peek_second(&self) -> Option<char> {
        let mut it = self.rest.chars();
        it.next();
        it.next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.rest = &self.rest[c.len_utf8()..];
        self.offset += c.len_utf8() as u32;
        if c == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(c)
    }

    fn slice(&self, from: usize) -> &'a str {
        &self.src[from..self.src.len() - self.rest.len()]
    }

    /// Whitespace and both comment forms. A block comment that never closes is an
    /// error rather than a silent run to end of file.
    fn skip_trivia(&mut self) -> Result<(), LexError> {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                // A backslash before a newline continues the line, which is how
                // HolyC writes a long #help_index directive.
                Some('\\') if matches!(self.peek_second(), Some('\n') | Some('\r')) => {
                    self.bump();
                    if self.peek() == Some('\r') {
                        self.bump();
                    }
                    if self.peek() == Some('\n') {
                        self.bump();
                    }
                }
                Some('/') if self.peek_second() == Some('/') => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.bump();
                    }
                }
                Some('/') if self.peek_second() == Some('*') => {
                    let start = self.pos();
                    self.bump();
                    self.bump();
                    loop {
                        match self.peek() {
                            None => {
                                return Err(LexError::new(
                                    "unterminated block comment",
                                    Span::new(start, self.pos()),
                                ))
                            }
                            Some('*') if self.peek_second() == Some('/') => {
                                self.bump();
                                self.bump();
                                break;
                            }
                            _ => {
                                self.bump();
                            }
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn next_token(&mut self, c: char, start: Pos) -> Result<Token, LexError> {
        // HolyC lets any byte above ASCII be part of a name, and TempleOS uses
        // that: `\u{221e}` (infinity) and `\u{3c0}` (pi) are identifiers.
        if c == '_' || c.is_alphabetic() || c >= '\u{80}' {
            return Ok(self.ident(start));
        }
        // `.5` is a float: TempleOS writes `Rand-.5`, which a lexer that only
        // starts numbers at a digit splits into a dot and a five.
        // A dot that closes `...` is not the start of a number: `case 0x40...0x4F`
        // used to read the third dot and the zero as the float `.0`.
        let after_dots = self.offset > 0 && self.src[..self.offset as usize].ends_with('.');
        if c.is_ascii_digit()
            || (c == '.' && !after_dots && self.peek_second().is_some_and(|d| d.is_ascii_digit()))
        {
            return self.number(start);
        }
        match c {
            '"' => self.string(start),
            '\'' => {
                if self.peek_second() == Some('\'') {
                    Ok(self.empty_char(start))
                } else {
                    self.char_literal(start)
                }
            }
            '$' => self.dolldoc(start),
            _ => self.punctuation(start),
        }
    }

    fn ident(&mut self, start: Pos) -> Token {
        let from = self.offset as usize;
        while let Some(c) = self.peek() {
            if c == '_' || c.is_alphanumeric() || c >= '\u{80}' {
                self.bump();
            } else {
                break;
            }
        }
        let text = self.slice(from).to_string();
        let kind = keyword(&text).unwrap_or(Kind::Ident);
        Token::new(kind, text, Span::new(start, self.pos()))
    }

    fn number(&mut self, start: Pos) -> Result<Token, LexError> {
        let from = self.offset as usize;
        if self.peek() == Some('.') {
            // A leading dot: the digits and the rest are read by the float loop.
            self.bump();
            let mut text = String::from("0.");
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    text.push(c);
                    self.bump();
                } else {
                    break;
                }
            }
            while let Some(c) = self.peek() {
                if (c == 'e' || c == 'E')
                    && self
                        .peek_second()
                        .is_some_and(|d| d.is_ascii_digit() || d == '+' || d == '-')
                {
                    text.push(c);
                    self.bump();
                    if let Some(sign @ ('+' | '-')) = self.peek() {
                        text.push(sign);
                        self.bump();
                    }
                } else {
                    break;
                }
            }
            return Ok(Token::new(Kind::Float, text, Span::new(start, self.pos())));
        }
        let radix = if self.peek() == Some('0') {
            match self.peek_second() {
                Some('x') | Some('X') => 16,
                Some('b') | Some('B') => 2,
                Some('o') | Some('O') => 8,
                _ => 10,
            }
        } else {
            10
        };
        if radix != 10 {
            self.bump();
            self.bump();
            let digits_from = self.offset as usize;
            while let Some(c) = self.peek() {
                if c == '_' || c.is_digit(radix) {
                    self.bump();
                } else {
                    break;
                }
            }
            if self.offset as usize == digits_from {
                return Err(LexError::new(
                    format!("expected base-{} digits", radix),
                    Span::new(start, self.pos()),
                ));
            }
            let text = self.slice(from).to_string();
            return Ok(Token::new(Kind::Int, text, Span::new(start, self.pos())));
        }

        let mut is_float = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '_' {
                self.bump();
            } else if c == '.' && self.peek_second().is_some_and(|d| d.is_ascii_digit()) {
                is_float = true;
                self.bump();
            } else if (c == 'e' || c == 'E')
                && self
                    .peek_second()
                    .is_some_and(|d| d.is_ascii_digit() || d == '+' || d == '-')
            {
                is_float = true;
                self.bump();
                if matches!(self.peek(), Some('+') | Some('-')) {
                    self.bump();
                }
            } else {
                break;
            }
        }
        let text = self.slice(from).to_string();
        let kind = if is_float { Kind::Float } else { Kind::Int };
        Ok(Token::new(kind, text, Span::new(start, self.pos())))
    }

    fn string(&mut self, start: Pos) -> Result<Token, LexError> {
        let from = self.offset as usize;
        self.bump();
        loop {
            match self.peek() {
                None => {
                    return Err(LexError::new(
                        "unterminated string literal",
                        Span::new(start, self.pos()),
                    ))
                }
                Some('"') => {
                    self.bump();
                    break;
                }
                Some('\\') => {
                    self.bump();
                    self.escape()?;
                }
                // A `$...$` DolDoc command inside a string. It may contain quotes
                // and commas, which is why a string scanner that stops at the next
                // quote mangles lines like `"Requires $TX,"512Meg"$ of RAM"`.
                // `$$` is a literal dollar sign and is left alone.
                Some('$') => {
                    self.bump();
                    if self.peek() == Some('$') {
                        self.bump();
                        continue;
                    }
                    while let Some(c) = self.peek() {
                        self.bump();
                        if c == '$' {
                            break;
                        }
                    }
                }
                Some(_) => {
                    self.bump();
                }
            }
        }
        let text = self.slice(from).to_string();
        Ok(Token::new(Kind::Str, text, Span::new(start, self.pos())))
    }

    fn char_literal(&mut self, start: Pos) -> Result<Token, LexError> {
        let from = self.offset as usize;
        self.bump();
        let mut count = 0;
        loop {
            match self.peek() {
                None | Some('\n') => {
                    return Err(LexError::new(
                        "unterminated character literal",
                        Span::new(start, self.pos()),
                    ))
                }
                Some('\'') => {
                    self.bump();
                    break;
                }
                Some('\\') => {
                    self.bump();
                    self.escape()?;
                    count += 1;
                }
                Some(_) => {
                    self.bump();
                    count += 1;
                }
            }
        }
        if count == 0 {
            return Err(LexError::new(
                "empty character literal",
                Span::new(start, self.pos()),
            ));
        }
        // HolyC allows up to eight bytes in a character constant, which is how it
        // writes four-character codes. More than that is almost certainly a
        // missing quote, so it is reported rather than accepted.
        if count > 8 {
            return Err(LexError::new(
                "character constant longer than eight bytes",
                Span::new(start, self.pos()),
            ));
        }
        let text = self.slice(from).to_string();
        Ok(Token::new(Kind::Char, text, Span::new(start, self.pos())))
    }

    /// `''` on its own. TempleOS writes it before an expression it evaluates and
    /// throws away (`'' cc->token;`), so it is a token the parser must see, not a
    /// lexical error.
    fn empty_char(&mut self, start: Pos) -> Token {
        let from = self.offset as usize;
        self.bump();
        self.bump();
        Token::new(
            Kind::Char,
            self.slice(from).to_string(),
            Span::new(start, self.pos()),
        )
    }

    /// Consume the character after a backslash. Unknown escapes are errors: a
    /// typo in `\n` should not quietly become `n`.
    fn escape(&mut self) -> Result<(), LexError> {
        let start = self.pos();
        let Some(c) = self.bump() else {
            return Err(LexError::new(
                "escape at end of file",
                Span::new(start, start),
            ));
        };
        match c {
            'n' | 't' | 'r' | '0' | '\\' | '\'' | '"' | '$' | 'a' | 'b' | 'f' | 'v' => Ok(()),
            // `\`` is the escaped backtick, the way TempleOS writes the power
            // operator inside a literal.
            '`' => Ok(()),
            'x' => {
                for _ in 0..2 {
                    if !self.peek().is_some_and(|d| d.is_ascii_hexdigit()) {
                        return Err(LexError::new(
                            "\\x needs two hex digits",
                            Span::new(start, self.pos()),
                        ));
                    }
                    self.bump();
                }
                Ok(())
            }
            other => Err(LexError::new(
                format!("unknown escape \\{}", other),
                Span::new(start, self.pos()),
            )),
        }
    }

    /// A `$...$` DolDoc command outside a string. Inside a string it is just text,
    /// which is why `$$` writes a literal dollar sign.
    fn dolldoc(&mut self, start: Pos) -> Result<Token, LexError> {
        let from = self.offset as usize;
        self.bump();
        loop {
            match self.peek() {
                None | Some('\n') => {
                    return Err(LexError::new(
                        "unterminated DolDoc command",
                        Span::new(start, self.pos()),
                    ))
                }
                Some('$') => {
                    self.bump();
                    break;
                }
                Some(_) => {
                    self.bump();
                }
            }
        }
        let text = self.slice(from).to_string();
        Ok(Token::new(Kind::DolDoc, text, Span::new(start, self.pos())))
    }

    fn punctuation(&mut self, start: Pos) -> Result<Token, LexError> {
        let from = self.offset as usize;
        let c = self.bump().expect("caller saw a character");
        // Longest match first: every three-character operator before any two, and
        // every two before any one.
        let three = match (c, self.peek(), self.peek_second()) {
            ('<', Some('<'), Some('=')) => Some((Kind::ShlEq, 3)),
            ('>', Some('>'), Some('=')) => Some((Kind::ShrEq, 3)),
            ('.', Some('.'), Some('=')) => Some((Kind::DotDotEq, 3)),
            _ => None,
        };
        if let Some((kind, n)) = three {
            for _ in 1..n {
                self.bump();
            }
            return Ok(Token::new(
                kind,
                self.slice(from),
                Span::new(start, self.pos()),
            ));
        }
        let two = match (c, self.peek()) {
            ('+', Some('=')) => Some(Kind::PlusEq),
            ('+', Some('+')) => Some(Kind::PlusPlus),
            ('-', Some('-')) => Some(Kind::MinusMinus),
            ('-', Some('=')) => Some(Kind::MinusEq),
            ('-', Some('>')) => Some(Kind::Arrow),
            ('*', Some('=')) => Some(Kind::StarEq),
            ('/', Some('=')) => Some(Kind::SlashEq),
            ('%', Some('=')) => Some(Kind::PercentEq),
            ('&', Some('=')) => Some(Kind::AmpEq),
            ('&', Some('&')) => Some(Kind::AmpAmp),
            ('|', Some('=')) => Some(Kind::PipeEq),
            ('|', Some('|')) => Some(Kind::PipePipe),
            ('^', Some('=')) => Some(Kind::CaretEq),
            // HolyC spells bitwise xor `^^`; one token, same meaning.
            ('^', Some('^')) => Some(Kind::Caret),
            ('=', Some('=')) => Some(Kind::EqEq),
            ('=', Some('>')) => Some(Kind::FatArrow),
            ('!', Some('=')) => Some(Kind::BangEq),
            ('<', Some('<')) => Some(Kind::Shl),
            ('<', Some('=')) => Some(Kind::Le),
            ('>', Some('>')) => Some(Kind::Shr),
            ('>', Some('=')) => Some(Kind::Ge),
            (':', Some(':')) => Some(Kind::ColonColon),
            ('.', Some('.')) => Some(Kind::DotDot),
            ('?', Some('?')) => Some(Kind::QuestionQuestion),
            _ => None,
        };
        if let Some(kind) = two {
            self.bump();
            return Ok(Token::new(
                kind,
                self.slice(from),
                Span::new(start, self.pos()),
            ));
        }
        let kind = match c {
            '(' => Kind::LParen,
            ')' => Kind::RParen,
            '{' => Kind::LBrace,
            '}' => Kind::RBrace,
            '[' => Kind::LBracket,
            ']' => Kind::RBracket,
            ',' => Kind::Comma,
            ';' => Kind::Semicolon,
            ':' => Kind::Colon,
            '.' => Kind::Dot,
            '?' => Kind::Question,
            '@' => Kind::At,
            '#' => Kind::Hash,
            '=' => Kind::Assign,
            '+' => Kind::Plus,
            '-' => Kind::Minus,
            '*' => Kind::Star,
            '/' => Kind::Slash,
            '%' => Kind::Percent,
            '&' => Kind::Amp,
            '|' => Kind::Pipe,
            '^' => Kind::Caret,
            '~' => Kind::Tilde,
            '!' => Kind::Bang,
            '<' => Kind::Lt,
            '>' => Kind::Gt,
            '`' => Kind::Power,
            other => {
                return Err(LexError::new(
                    format!("unexpected character {:?}", other),
                    Span::new(start, self.pos()),
                ))
            }
        };
        Ok(Token::new(
            kind,
            self.slice(from),
            Span::new(start, self.pos()),
        ))
    }
}

/// Lex a whole source file. The convenience the rest of the compiler uses.
pub fn lex(src: &str) -> Result<Vec<Token>, LexError> {
    Ok(join_documented_names(Lexer::new(src).tokenize()?))
}

/// HolyC lets a name carry documentation inside it: `Θ$SY,3$n$SY,0$` is one
/// variable called `Θn`, with a DolDoc command telling the editor how to draw it.
/// The lexer hands back the pieces, and the parser needs the name, so the pieces
/// are joined here. Only a `$...$` that touches a name on both sides is joined;
/// a DolDoc line of its own stays a token.
fn join_documented_names(tokens: Vec<Token>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index].clone();
        if token.kind == Kind::Ident {
            let mut name = token.text.clone();
            let mut end = token.span.end;
            let mut next = index + 1;
            let mut joined = false;
            loop {
                // A command that touches the name belongs to it and is dropped: the
                // name is what the code uses, the markup is for the editor.
                if next < tokens.len()
                    && tokens[next].kind == Kind::DolDoc
                    && tokens[next].span.start == end
                {
                    end = tokens[next].span.end;
                    next += 1;
                    joined = true;
                    continue;
                }
                // A word that continues the name after the markup is part of it.
                if next < tokens.len()
                    && tokens[next].kind == Kind::Ident
                    && tokens[next].span.start == end
                    && joined
                {
                    name.push_str(&tokens[next].text);
                    end = tokens[next].span.end;
                    next += 1;
                    continue;
                }
                break;
            }
            if joined {
                out.push(Token::new(
                    Kind::Ident,
                    name,
                    Span {
                        start: token.span.start,
                        end,
                    },
                ));
                index = next;
                continue;
            }
        }
        out.push(token);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Kind> {
        lex(src).unwrap().into_iter().map(|t| t.kind).collect()
    }

    fn texts(src: &str) -> Vec<String> {
        lex(src).unwrap().into_iter().map(|t| t.text).collect()
    }

    #[test]
    fn holyc_hello_world_is_a_string_statement() {
        assert_eq!(
            kinds(r#""Hello, world!\n";"#),
            vec![Kind::Str, Kind::Semicolon, Kind::Eof]
        );
    }

    #[test]
    fn types_are_keywords_not_identifiers() {
        assert_eq!(
            kinds("I64 x; U8 c; F64 d; Bool b;"),
            vec![
                Kind::KwI64,
                Kind::Ident,
                Kind::Semicolon,
                Kind::KwU8,
                Kind::Ident,
                Kind::Semicolon,
                Kind::KwF64,
                Kind::Ident,
                Kind::Semicolon,
                Kind::KwBool,
                Kind::Ident,
                Kind::Semicolon,
                Kind::Eof
            ]
        );
    }

    #[test]
    fn utf8_identifiers_lex_as_one_name() {
        assert_eq!(
            kinds("kiekis žaidėjų = 3;"),
            vec![
                Kind::Ident,
                Kind::Ident,
                Kind::Assign,
                Kind::Int,
                Kind::Semicolon,
                Kind::Eof
            ]
        );
        assert_eq!(texts("žaidėjų"), vec!["žaidėjų".to_string(), String::new()]);
    }

    #[test]
    fn numbers_carry_their_radix_and_float_form() {
        assert_eq!(
            texts("0x1F 0b1010 0o17 42 1_000 2.5 1e9 6.02e23"),
            vec!["0x1F", "0b1010", "0o17", "42", "1_000", "2.5", "1e9", "6.02e23", ""]
        );
        let k = kinds("2.5");
        assert_eq!(k[0], Kind::Float);
        assert_eq!(kinds("42")[0], Kind::Int);
    }

    #[test]
    fn range_is_not_a_float() {
        assert_eq!(
            kinds("0..16"),
            vec![Kind::Int, Kind::DotDot, Kind::Int, Kind::Eof]
        );
        assert_eq!(
            kinds("0..=16"),
            vec![Kind::Int, Kind::DotDotEq, Kind::Int, Kind::Eof]
        );
    }

    #[test]
    fn the_power_operator_is_a_backtick() {
        assert_eq!(
            kinds("2`3"),
            vec![Kind::Int, Kind::Power, Kind::Int, Kind::Eof]
        );
    }

    #[test]
    fn chained_comparison_lexes_as_three_tokens() {
        assert_eq!(
            kinds("5<x<10"),
            vec![
                Kind::Int,
                Kind::Lt,
                Kind::Ident,
                Kind::Lt,
                Kind::Int,
                Kind::Eof
            ]
        );
    }

    #[test]
    fn borrowing_syntax_is_amp_then_mut() {
        assert_eq!(
            kinds("&mut x"),
            vec![Kind::Amp, Kind::KwMut, Kind::Ident, Kind::Eof]
        );
        assert_eq!(kinds("&&x"), vec![Kind::AmpAmp, Kind::Ident, Kind::Eof]);
    }

    #[test]
    fn contextual_keywords_lex_as_names() {
        // The decision that old TempleOS code compiles unchanged: `match`, `throw`
        // and `const` are ordinary names here, and only the parser decides when one
        // of them starts a construct.
        assert_eq!(
            kinds("match x { 1 => 2, _ => 3 }"),
            vec![
                Kind::Ident,
                Kind::Ident,
                Kind::LBrace,
                Kind::Int,
                Kind::FatArrow,
                Kind::Int,
                Kind::Comma,
                Kind::Ident,
                Kind::FatArrow,
                Kind::Int,
                Kind::RBrace,
                Kind::Eof
            ]
        );
        assert_eq!(
            kinds("I64 match=1;"),
            vec![
                Kind::KwI64,
                Kind::Ident,
                Kind::Assign,
                Kind::Int,
                Kind::Semicolon,
                Kind::Eof
            ]
        );
        assert_eq!(
            kinds("s.const=10000;"),
            vec![
                Kind::Ident,
                Kind::Dot,
                Kind::Ident,
                Kind::Assign,
                Kind::Int,
                Kind::Semicolon,
                Kind::Eof
            ]
        );
    }

    #[test]
    fn multi_byte_char_constants_are_allowed_up_to_eight() {
        assert_eq!(kinds("'a'"), vec![Kind::Char, Kind::Eof]);
        assert_eq!(kinds("'abcd'"), vec![Kind::Char, Kind::Eof]);
        assert!(lex("'abcdefghi'").is_err());
        // `''` on its own is the discard marker TempleOS writes before an expression
        // it evaluates and throws away, so it is a token and not an error.
        assert_eq!(kinds("''"), vec![Kind::Char, Kind::Eof]);
    }

    #[test]
    fn escapes_are_checked() {
        assert!(lex(r#""a\tb""#).is_ok());
        assert!(lex(r#""a\x41b""#).is_ok());
        assert!(lex(r#""a\qb""#).is_err());
        assert!(lex(r#""a\x4""#).is_err());
    }

    #[test]
    fn dollar_is_a_dolldoc_command_and_doubled_inside_strings() {
        assert_eq!(kinds("$TX,\"red\"$"), vec![Kind::DolDoc, Kind::Eof]);
        assert_eq!(
            texts(r#""Total: $$%d\n""#),
            vec![r#""Total: $$%d\n""#.to_string(), String::new()]
        );
    }

    #[test]
    fn comments_are_trivia_and_unterminated_ones_fail() {
        assert_eq!(kinds("1 // two\n2"), vec![Kind::Int, Kind::Int, Kind::Eof]);
        assert_eq!(
            kinds("1 /* two */ 2"),
            vec![Kind::Int, Kind::Int, Kind::Eof]
        );
        assert!(lex("1 /* two").is_err());
    }

    #[test]
    fn positions_are_one_based_and_count_columns() {
        let tokens = lex("ab\n  cd").unwrap();
        assert_eq!(tokens[0].span.start, Pos::new(1, 1, 0));
        assert_eq!(tokens[1].span.start, Pos::new(2, 3, 5));
        assert_eq!(tokens[1].span.end, Pos::new(2, 5, 7));
    }

    #[test]
    fn an_unknown_character_is_an_error_with_a_span() {
        // A backslash that does not continue a line is the one byte left with no
        // meaning. Bytes above ASCII are names now, so they are not errors.
        let err = lex("let x = 1 \\ 2;").unwrap_err();
        assert_eq!(err.span.start.line, 1);
        assert!(err.message.contains("unexpected character"));
        assert_eq!(err.to_string().split(':').next().unwrap(), "1");
    }

    #[test]
    fn a_byte_above_ascii_is_part_of_a_name() {
        // TempleOS writes the infinity constant and pi as identifiers.
        let tokens = lex("F64 d=∞; F64 h=π/2;").unwrap();
        assert!(tokens.iter().any(|t| t.text == "∞"));
        assert!(tokens.iter().any(|t| t.text == "π"));
    }

    #[test]
    fn a_doubled_caret_is_one_xor_token() {
        let tokens = lex("a^^b").unwrap();
        assert_eq!(tokens[1].kind, Kind::Caret);
        assert_eq!(tokens.len(), 4);
    }

    #[test]
    fn a_backslash_continues_the_line() {
        // The shape TempleOS actually uses: a #help_index directive continued on
        // the next line with a trailing backslash.
        let src = "#help_index \"a;\"\\\n\t\"b\"";
        assert_eq!(
            kinds(src),
            vec![Kind::Hash, Kind::Ident, Kind::Str, Kind::Str, Kind::Eof]
        );
        let tokens = lex(src).unwrap();
        assert_eq!(tokens[3].span.start.line, 2);
    }

    #[test]
    fn longest_operator_wins() {
        assert_eq!(
            kinds("a<<=b"),
            vec![Kind::Ident, Kind::ShlEq, Kind::Ident, Kind::Eof]
        );
        assert_eq!(
            kinds("a>>=b"),
            vec![Kind::Ident, Kind::ShrEq, Kind::Ident, Kind::Eof]
        );
        assert_eq!(
            kinds("a<=b"),
            vec![Kind::Ident, Kind::Le, Kind::Ident, Kind::Eof]
        );
        assert_eq!(
            kinds("p->x"),
            vec![Kind::Ident, Kind::Arrow, Kind::Ident, Kind::Eof]
        );
    }
}
