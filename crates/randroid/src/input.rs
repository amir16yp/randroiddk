//! Types for keyboard input, and the index conversions Java forces on us.

/// Which keyboard to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputKind {
    #[default]
    Text,
    Password,
    Number,
    Email,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextInput {
    pub text: String,
    /// Byte offset of the cursor in `text`.
    pub cursor: usize,
    /// Enter was pressed since the last call.
    pub submitted: bool,
}

/// Java counts in UTF-16 units; Rust in bytes.
pub fn utf16_index(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|&(i, _)| i < byte).map(|(_, c)| c.len_utf16()).sum()
}

pub fn byte_index(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16();
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_between_utf8_and_utf16_offsets() {
        let s = "aש😀b";
        for (byte, units) in [(0, 0), (1, 1), (3, 2), (7, 4), (8, 5)] {
            assert_eq!(utf16_index(s, byte), units);
            assert_eq!(byte_index(s, units), byte);
        }
        assert_eq!(byte_index(s, 99), s.len());
    }
}
