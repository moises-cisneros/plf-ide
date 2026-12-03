//! Bounded console output buffer.

/// Appends `text` to `buffer`, dropping the oldest bytes if the total exceeds
/// `limit` without splitting a UTF-8 character.
pub fn append_bounded(buffer: &mut String, text: &str, limit: usize) {
    buffer.push_str(text);
    if buffer.len() > limit {
        let mut cut = buffer.len() - limit;
        while !buffer.is_char_boundary(cut) {
            cut += 1;
        }
        buffer.drain(..cut);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_text_within_limit() {
        let mut buffer = String::from("hello");
        append_bounded(&mut buffer, " world", 20);
        assert_eq!(buffer, "hello world");
    }

    #[test]
    fn drops_oldest_bytes_when_exceeding_limit() {
        let mut buffer = String::from("abcdef");
        append_bounded(&mut buffer, "ghij", 6);
        assert_eq!(buffer, "efghij");
    }

    #[test]
    fn never_splits_multibyte_utf8_characters() {
        // "á" is 2 bytes, "é" is 2 bytes, "!" is 1 byte (5 bytes total).
        let mut buffer = String::from("á");
        append_bounded(&mut buffer, "é!", 4);
        // Total length is 5, limit is 4 -> cut starts at 1 (inside "á"), advances to 2.
        assert_eq!(buffer, "é!");

        // "🦀" is 4 bytes.
        let mut emoji = String::from("a🦀");
        append_bounded(&mut emoji, "bc", 5);
        // "a🦀bc" is 1 + 4 + 2 = 7 bytes; cut starts at 2 (inside "🦀"), advances to 5.
        assert_eq!(emoji, "bc");
    }

    #[test]
    fn empties_buffer_when_limit_is_zero() {
        let mut buffer = String::from("abc");
        append_bounded(&mut buffer, "def", 0);
        assert!(buffer.is_empty());
    }
}
