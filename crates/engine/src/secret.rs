//! Keys that nobody can guess.

use std::{
    fmt::Write,
    fs::File,
    io::{self, Read},
};

/// Random bytes from the system as text, two characters each.
pub(crate) fn random(bytes: usize) -> io::Result<String> {
    Ok(random_bytes(bytes)?.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    }))
}

/// A key that a person can read and type: 10 characters, none of which looks like another. The engine answers so fast that
/// 8 of them could be guessed in days.
pub(crate) fn password() -> io::Result<String> {
    const CHARACTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    Ok(random_bytes(10)?.iter().map(|byte| char::from(CHARACTERS[usize::from(byte % 32)])).collect())
}

fn random_bytes(count: usize) -> io::Result<Vec<u8>> {
    let mut random = vec![0; count];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok(random)
}

/// Compares two keys. Takes equally long wherever they differ, so that nobody can guess a key piece by piece.
pub(crate) fn same(one: &str, other: &str) -> bool {
    let differences = one.bytes().zip(other.bytes()).fold(0, |sum, (a, b)| sum | (a ^ b));
    one.len() == other.len() && std::hint::black_box(differences) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_differ() {
        let (one, other) = (random(32).unwrap(), random(32).unwrap());
        assert_eq!(one.len(), 64);
        assert!(same(&one, &one) && !same(&one, &other));
        assert!(!same(&one, &one[1..]) && !same(&one, "") && !same("", &one));
    }
}
