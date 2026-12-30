//! Decoding source bytes.
//!
//! HolyC source is byte-oriented: TempleOS writes CP437, and its own lexer treats
//! bytes 128 to 255 as one character class rather than as UTF-8. Our rule follows
//! the extension decision: `.HCP` and `.HCPP` are UTF-8 and a file that is not
//! UTF-8 is an error, while `.HC` and `.HH` are legacy and fall back to CP437.
//! Guessing UTF-8 for a CP437 file would turn a byte into a replacement character
//! and quietly change what the program says.

/// CP437, the code page TempleOS source is written in. Bytes below 128 are ASCII.
pub const CP437: [char; 256] = [
    '\u{0}', '\u{1}', '\u{2}', '\u{3}', '\u{4}', '\u{5}', '\u{6}', '\u{7}', '\u{8}', '\u{9}',
    '\u{a}', '\u{b}', '\u{c}', '\u{d}', '\u{e}', '\u{f}', '\u{10}', '\u{11}', '\u{12}', '\u{13}',
    '\u{14}', '\u{15}', '\u{16}', '\u{17}', '\u{18}', '\u{19}', '\u{1a}', '\u{1b}', '\u{1c}',
    '\u{1d}', '\u{1e}', '\u{1f}', ' ', '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',',
    '-', '.', '/', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<', '=', '>', '?',
    '@', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R',
    'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '[', '\\', ']', '^', '_', '`', 'a', 'b', 'c', 'd', 'e',
    'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x',
    'y', 'z', '{', '|', '}', '~', '\u{7f}', '\u{c7}', '\u{fc}', '\u{e9}', '\u{e2}', '\u{e4}',
    '\u{e0}', '\u{e5}', '\u{e7}', '\u{ea}', '\u{eb}', '\u{e8}', '\u{ef}', '\u{ee}', '\u{ec}',
    '\u{c4}', '\u{c5}', '\u{c9}', '\u{e6}', '\u{c6}', '\u{f4}', '\u{f6}', '\u{f2}', '\u{fb}',
    '\u{f9}', '\u{ff}', '\u{d6}', '\u{dc}', '\u{a2}', '\u{a3}', '\u{a5}', '\u{20a7}', '\u{192}',
    '\u{e1}', '\u{ed}', '\u{f3}', '\u{fa}', '\u{f1}', '\u{d1}', '\u{aa}', '\u{ba}', '\u{bf}',
    '\u{2310}', '\u{ac}', '\u{bd}', '\u{bc}', '\u{a1}', '\u{ab}', '\u{bb}', '\u{2591}', '\u{2592}',
    '\u{2593}', '\u{2502}', '\u{2524}', '\u{2561}', '\u{2562}', '\u{2556}', '\u{2555}', '\u{2563}',
    '\u{2551}', '\u{2557}', '\u{255d}', '\u{255c}', '\u{255b}', '\u{2510}', '\u{2514}', '\u{2534}',
    '\u{252c}', '\u{251c}', '\u{2500}', '\u{253c}', '\u{255e}', '\u{255f}', '\u{255a}', '\u{2554}',
    '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256c}', '\u{2567}', '\u{2568}', '\u{2564}',
    '\u{2565}', '\u{2559}', '\u{2558}', '\u{2552}', '\u{2553}', '\u{256b}', '\u{256a}', '\u{2518}',
    '\u{250c}', '\u{2588}', '\u{2584}', '\u{258c}', '\u{2590}', '\u{2580}', '\u{3b1}', '\u{df}',
    '\u{393}', '\u{3c0}', '\u{3a3}', '\u{3c3}', '\u{b5}', '\u{3c4}', '\u{3a6}', '\u{398}',
    '\u{3a9}', '\u{3b4}', '\u{221e}', '\u{3c6}', '\u{3b5}', '\u{2229}', '\u{2261}', '\u{b1}',
    '\u{2265}', '\u{2264}', '\u{2320}', '\u{2321}', '\u{f7}', '\u{2248}', '\u{b0}', '\u{2219}',
    '\u{b7}', '\u{221a}', '\u{207f}', '\u{b2}', '\u{25a0}', '\u{a0}',
];

/// What a source file was decoded as, so a caller can report it and tests can
/// assert on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Cp437,
}

/// Decode source bytes according to the file's extension.
///
/// Legacy extensions fall back to CP437; the new extensions must be UTF-8.
pub fn decode(path: &str, bytes: &[u8]) -> Result<(String, Encoding), String> {
    let legacy = matches!(
        path.rsplit('.')
            .next()
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("hc") | Some("hh")
    );
    match std::str::from_utf8(bytes) {
        Ok(s) => Ok((truncate_legacy(s, legacy), Encoding::Utf8)),
        Err(e) => {
            if legacy {
                let text: String = bytes.iter().map(|b| CP437[*b as usize]).collect();
                Ok((truncate_legacy(&text, true), Encoding::Cp437))
            } else {
                Err(format!(
                    "source is not valid UTF-8 (byte {}): {}",
                    e.valid_up_to(),
                    e
                ))
            }
        }
    }
}

/// A legacy file ends at its first NUL byte.
///
/// TempleOS appends binary sprite data after the code in some `.HC` files, and its
/// own loader stops at the NUL that starts it. A lexer that keeps reading reports
/// control bytes as syntax errors on files the game compiles happily.
fn truncate_legacy(text: &str, legacy: bool) -> String {
    if !legacy {
        return text.to_string();
    }
    match text.find('\0') {
        Some(i) => text[..i].to_string(),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_utf8() {
        let (s, enc) = decode(
            "a.HCP",
            b"U0 Main(){}
",
        )
        .unwrap();
        assert_eq!(enc, Encoding::Utf8);
        assert_eq!(s, "U0 Main(){}\n");
    }

    #[test]
    fn legacy_files_fall_back_to_cp437() {
        // 0xE3 is pi in CP437 and not a valid UTF-8 lead byte on its own.
        let (s, enc) = decode("PoleZeros.HC", b"return \xe3+a;").unwrap();
        assert_eq!(enc, Encoding::Cp437);
        assert!(s.contains('\u{3c0}'));
    }

    #[test]
    fn legacy_files_end_at_the_first_nul() {
        let (s, _) = decode("BomberGolf.HC", b"U0 Main(){}\n\x00\x02\x00\xff").unwrap();
        assert_eq!(s, "U0 Main(){}\n");
    }

    #[test]
    fn new_files_must_be_utf8() {
        assert!(decode("main.HCP", b"return \xe3+a;").is_err());
        assert!(decode("main.hpp", b"\xff").is_err());
    }
}
