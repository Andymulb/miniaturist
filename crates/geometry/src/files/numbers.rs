//! Numbers in a file, as text or binary.

use super::text;

pub const ENDS_EARLY: &str = "it ends early";
pub const NO_NUMBER: &str = "one of its numbers makes no sense";

/// How numbers are written.
#[derive(Clone, Copy)]
pub enum Encoding {
    Text,
    LittleEndian,
    BigEndian,
}

/// Type of a number.
#[derive(Clone, Copy)]
pub enum Kind {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Kind {
    /// The number that stands for 1 where this type stores shares, such as the brightness of a colour.
    pub fn one(self) -> f64 {
        match self {
            Self::I8 => i8::MAX.into(),
            Self::U8 => u8::MAX.into(),
            Self::I16 => i16::MAX.into(),
            Self::U16 => u16::MAX.into(),
            Self::I32 => i32::MAX.into(),
            Self::U32 => u32::MAX.into(),
            Self::F32 | Self::F64 => 1.0,
        }
    }
}

/// Reads one number after the other.
pub struct Numbers<'a> {
    /// What hasn't been read yet.
    pub rest: &'a [u8],
    pub encoding: Encoding,
}

impl Numbers<'_> {
    pub fn next(&mut self, kind: Kind) -> Result<f64, &'static str> {
        if let Encoding::Text = self.encoding {
            let word = text::next_word(&mut self.rest).ok_or(ENDS_EARLY)?;
            let number =
                if let Kind::F32 = kind { text::number(word).map(f32::into) } else { text::number(word) };
            return number.ok_or(NO_NUMBER);
        }
        Ok(match kind {
            Kind::I8 => i8::from_le_bytes(self.bytes()?).into(),
            Kind::U8 => u8::from_le_bytes(self.bytes()?).into(),
            Kind::I16 => i16::from_le_bytes(self.bytes()?).into(),
            Kind::U16 => u16::from_le_bytes(self.bytes()?).into(),
            Kind::I32 => i32::from_le_bytes(self.bytes()?).into(),
            Kind::U32 => u32::from_le_bytes(self.bytes()?).into(),
            Kind::F32 => f32::from_le_bytes(self.bytes()?).into(),
            Kind::F64 => f64::from_le_bytes(self.bytes()?),
        })
    }

    /// The bytes of the next number, least significant first.
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], &'static str> {
        let (&(mut bytes), rest) = self.rest.split_first_chunk().ok_or(ENDS_EARLY)?;
        self.rest = rest;
        if let Encoding::BigEndian = self.encoding {
            bytes.reverse();
        }
        Ok(bytes)
    }
}

/// A number that counts things or refers to one of them.
pub fn whole(number: f64) -> Result<u32, &'static str> {
    let whole = number as u32;
    if f64::from(whole) == number { Ok(whole) } else { Err(NO_NUMBER) }
}

/// The little-endian number at a place in a binary file.
pub fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}
