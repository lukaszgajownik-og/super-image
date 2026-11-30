//! The text of a checked file, as `check` quotes it under `-->` (US-104
//! brief, section 6).
//!
//! Columns count Unicode scalar values from 1, like the spans of the DSL;
//! a byte order mark at the start is not counted and a CR before LF does
//! not belong to the line. A byte that is not UTF-8 is one column and is
//! shown as `\xB9`. On screen a tab is 4 columns wide, a wide character
//! (CJK, emoji) 2, a combining character 0, and a control character as wide
//! as its escape (`\u{1b}`).

/// One column of a line: a character, or a byte that is not UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// A Unicode scalar value.
    Char(char),
    /// A byte of an invalid UTF-8 sequence.
    Byte(u8),
}

impl Unit {
    /// The text shown for this column and its width on screen.
    pub fn display(self) -> (String, usize) {
        match self {
            Unit::Char('\t') => ("    ".to_owned(), 4),
            Unit::Char(c) if c.is_control() => {
                let text = c.escape_default().to_string();
                let width = text.chars().count();
                (text, width)
            }
            Unit::Char(c) => (c.to_string(), char_width(c)),
            Unit::Byte(b) => (format!("\\x{b:02X}"), 4),
        }
    }
}

/// The lines of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Source {
    lines: Vec<Vec<Unit>>,
}

impl Source {
    /// Reads the bytes of a file.
    pub fn from_bytes(bytes: &[u8]) -> Source {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let lines = bytes
            .split(|b| *b == b'\n')
            .map(|line| decode(line.strip_suffix(b"\r").unwrap_or(line)))
            .collect();
        Source { lines }
    }

    /// The line with this number (from 1).
    pub fn line(&self, number: u32) -> Option<&[Unit]> {
        let index = usize::try_from(number).ok()?.checked_sub(1)?;
        self.lines.get(index).map(Vec::as_slice)
    }

    /// `true` when the file holds nothing but white space.
    pub fn is_blank(&self) -> bool {
        self.lines.iter().all(|l| {
            l.iter()
                .all(|u| matches!(u, Unit::Char(c) if c.is_whitespace()))
        })
    }
}

fn decode(mut bytes: &[u8]) -> Vec<Unit> {
    let mut out = Vec::new();
    loop {
        match std::str::from_utf8(bytes) {
            Ok(text) => {
                out.extend(text.chars().map(Unit::Char));
                return out;
            }
            Err(e) => {
                let (valid, rest) = bytes.split_at(e.valid_up_to());
                if let Ok(text) = std::str::from_utf8(valid) {
                    out.extend(text.chars().map(Unit::Char));
                }
                let bad = e.error_len().unwrap_or(rest.len()).max(1).min(rest.len());
                out.extend(rest[..bad].iter().map(|b| Unit::Byte(*b)));
                bytes = &rest[bad..];
            }
        }
    }
}

/// Width of a character on screen: 0 for combining marks and zero-width
/// characters, 2 for wide East Asian characters and emoji, 1 otherwise
/// (Polish letters included).
pub fn char_width(c: char) -> usize {
    let u = u32::from(c);
    let zero = matches!(
        u,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200B..=0x200F
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0100..=0xE01EF
    );
    if zero {
        return 0;
    }
    let wide = matches!(
        u,
        0x1100..=0x115F
            | 0x231A..=0x231B
            | 0x2329..=0x232A
            | 0x23E9..=0x23EC
            | 0x23F0
            | 0x23F3
            | 0x25FD..=0x25FE
            | 0x2614..=0x2615
            | 0x2648..=0x2653
            | 0x267F
            | 0x2693
            | 0x26A1
            | 0x26AA..=0x26AB
            | 0x26BD..=0x26BE
            | 0x26C4..=0x26C5
            | 0x26CE
            | 0x26D4
            | 0x26EA
            | 0x26F2..=0x26F3
            | 0x26F5
            | 0x26FA
            | 0x26FD
            | 0x2705
            | 0x270A..=0x270B
            | 0x2728
            | 0x274C
            | 0x274E
            | 0x2753..=0x2755
            | 0x2757
            | 0x2795..=0x2797
            | 0x27B0
            | 0x27BF
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F004
            | 0x1F0CF
            | 0x1F18E
            | 0x1F191..=0x1F19A
            | 0x1F200..=0x1F2FF
            | 0x1F300..=0x1F64F
            | 0x1F680..=0x1F6FF
            | 0x1F7E0..=0x1F7EB
            | 0x1F90C..=0x1F9FF
            | 0x1FA70..=0x1FAFF
            | 0x20000..=0x3FFFD
    );
    if wide { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-104: columns are characters, BOM and CR do not count, bad bytes are
    // one column each.
    #[test]
    fn us104_source_columns() {
        let s = Source::from_bytes(b"\xef\xbb\xbfdsl 0\r\n// ma\xb9 x\n");
        assert_eq!(s.line(1).map(<[Unit]>::len), Some(5));
        let line = s.line(2).unwrap_or_default();
        assert_eq!(line.get(5), Some(&Unit::Byte(0xB9)));
        assert_eq!(line.len(), 8);
        assert_eq!(Unit::Byte(0xB9).display(), ("\\xB9".to_owned(), 4));
        assert_eq!(Unit::Char('\t').display().1, 4);
        assert_eq!(Unit::Char('\u{1b}').display(), ("\\u{1b}".to_owned(), 6));
        assert!(Source::from_bytes(b"").is_blank());
        assert!(Source::from_bytes(b"\xef\xbb\xbf\n  \n").is_blank());
    }

    // US-104: display widths.
    #[test]
    fn us104_char_widths() {
        assert_eq!(char_width('a'), 1);
        assert_eq!(char_width('ą'), 1);
        assert_eq!(char_width('Ź'), 1);
        assert_eq!(char_width('中'), 2);
        assert_eq!(char_width('😀'), 2);
        assert_eq!(char_width('\u{301}'), 0);
    }
}
