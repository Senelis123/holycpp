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

    #[test]
    fn the_cp437_table_is_the_standard_one() {
        // Every entry, checked against the code page itself rather than against a
        // second reading of the same table. One wrong glyph is silent: it changes
        // what a string literal in a game says.
        const EXPECTED: [u32; 256] = [
        0x0, 0x1, 0x2, 0x3, 0x4, 0x5, 0x6, 0x7,
        0x8, 0x9, 0xa, 0xb, 0xc, 0xd, 0xe, 0xf,
        0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17,
        0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
        0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27,
        0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f,
        0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37,
        0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f,
        0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47,
        0x48, 0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x4f,
        0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57,
        0x58, 0x59, 0x5a, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f,
        0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67,
        0x68, 0x69, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f,
        0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77,
        0x78, 0x79, 0x7a, 0x7b, 0x7c, 0x7d, 0x7e, 0x7f,
        0xc7, 0xfc, 0xe9, 0xe2, 0xe4, 0xe0, 0xe5, 0xe7,
        0xea, 0xeb, 0xe8, 0xef, 0xee, 0xec, 0xc4, 0xc5,
        0xc9, 0xe6, 0xc6, 0xf4, 0xf6, 0xf2, 0xfb, 0xf9,
        0xff, 0xd6, 0xdc, 0xa2, 0xa3, 0xa5, 0x20a7, 0x192,
        0xe1, 0xed, 0xf3, 0xfa, 0xf1, 0xd1, 0xaa, 0xba,
        0xbf, 0x2310, 0xac, 0xbd, 0xbc, 0xa1, 0xab, 0xbb,
        0x2591, 0x2592, 0x2593, 0x2502, 0x2524, 0x2561, 0x2562, 0x2556,
        0x2555, 0x2563, 0x2551, 0x2557, 0x255d, 0x255c, 0x255b, 0x2510,
        0x2514, 0x2534, 0x252c, 0x251c, 0x2500, 0x253c, 0x255e, 0x255f,
        0x255a, 0x2554, 0x2569, 0x2566, 0x2560, 0x2550, 0x256c, 0x2567,
        0x2568, 0x2564, 0x2565, 0x2559, 0x2558, 0x2552, 0x2553, 0x256b,
        0x256a, 0x2518, 0x250c, 0x2588, 0x2584, 0x258c, 0x2590, 0x2580,
        0x3b1, 0xdf, 0x393, 0x3c0, 0x3a3, 0x3c3, 0xb5, 0x3c4,
        0x3a6, 0x398, 0x3a9, 0x3b4, 0x221e, 0x3c6, 0x3b5, 0x2229,
        0x2261, 0xb1, 0x2265, 0x2264, 0x2320, 0x2321, 0xf7, 0x2248,
        0xb0, 0x2219, 0xb7, 0x221a, 0x207f, 0xb2, 0x25a0, 0xa0,
        ];
        for (i, want) in EXPECTED.iter().enumerate() {
            assert_eq!(
                CP437[i] as u32, *want,
                "byte {} is U+{:04X}, not U+{:04X}",
                i, *want, CP437[i] as u32
            );
        }
    }
}
