//! Lines, words and numbers of text files. Names in them can have any encoding, so all of this works on bytes.

use std::str::FromStr;

use super::Fault;

/// The lines of a text. A backslash at the end of a line joins it with the next one.
pub fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut previous = 0;
    text.split(move |&byte| {
        let ends = byte == b'\n' && previous != b'\\';
        if byte != b'\r' {
            previous = byte;
        }
        ends
    })
}

/// The words of a line.
pub fn words(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    line.split(|&byte| byte.is_ascii_whitespace() || byte == b'\\').filter(|word| !word.is_empty())
}

/// Takes the next word off the front of a text.
pub fn next_word<'a>(text: &mut &'a [u8]) -> Option<&'a [u8]> {
    let start = text.trim_ascii_start();
    let (word, rest) = start.split_at(start.iter().position(u8::is_ascii_whitespace).unwrap_or(start.len()));
    *text = rest;
    (!word.is_empty()).then_some(word)
}

pub fn number<T: FromStr>(word: &[u8]) -> Option<T> {
    str::from_utf8(word).ok()?.parse().ok()
}

/// The next three words as numbers.
pub fn triple<'a>(words: &mut impl Iterator<Item = &'a [u8]>) -> Option<[f32; 3]> {
    Some([number(words.next()?)?, number(words.next()?)?, number(words.next()?)?])
}

/// Complains about a line, quoting its beginning.
pub fn bad_line(line: &[u8]) -> Fault {
    let start: String = String::from_utf8_lossy(line).trim().chars().take(60).collect();
    format!("one of its lines makes no sense: {start}").into()
}
