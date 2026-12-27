use std::{fmt, str::FromStr};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::difference::{difference, lab};

/// A colour in sRGB. Its text is "#rrggbb".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
#[derive(JsonSchema)]
#[schemars(with = "String")]
pub struct Colour(pub [u8; 3]);

/// What a text is that names no colour.
#[derive(Clone, Debug, PartialEq)]
pub struct UnknownColour(pub String);

macro_rules! names {
    ($( $name:ident $words:literal $rgb:literal; )+) => {
        /// The usual colours of filament. Every other colour is called after the nearest of them.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum ColourName {
            $( #[doc = $words] $name, )+
        }

        impl ColourName {
            /// All of them, in the order in which people see them.
            pub const ALL: [Self; 16] = [ $( Self::$name, )+ ];

            /// How people write it, for example "light grey".
            pub const fn words(self) -> &'static str {
                match self { $( Self::$name => $words, )+ }
            }

            /// The colour itself.
            pub const fn colour(self) -> Colour {
                let rgb: u32 = match self { $( Self::$name => $rgb, )+ };
                let [_, red, green, blue] = rgb.to_be_bytes();
                Colour([red, green, blue])
            }
        }
    };
}

names! {
    White "white" 0xF0EEE8;
    Ivory "ivory" 0xE9DCBC;
    Beige "beige" 0xCFAE82;
    LightGrey "light grey" 0xB9BDC0;
    Grey "grey" 0x83878B;
    Black "black" 0x262626;
    Brown "brown" 0x8B5A34;
    DarkBrown "dark brown" 0x4E3323;
    Orange "orange" 0xE67A30;
    Red "red" 0xC0392B;
    Yellow "yellow" 0xF1C232;
    Green "green" 0x3F8A4A;
    LightBlue "light blue" 0x7FB6DE;
    Blue "blue" 0x2F5FAE;
    Purple "purple" 0x6B4AA0;
    Pink "pink" 0xE08CAB;
}

impl ColourName {
    /// The name that fits a colour best.
    pub fn nearest(colour: Colour) -> Self {
        let own = lab(colour);
        let distance = |name: &Self| difference(own, lab(name.colour()));
        Self::ALL.into_iter().min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap_or(Self::White)
    }
}

/// What a colour is called in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Called {
    /// The nearest of the usual colours.
    pub name: ColourName,
    /// 1, or more for a colour that comes after others with the same name.
    pub number: u32,
}

impl fmt::Display for Called {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.number {
            1 => f.write_str(self.name.words()),
            number => write!(f, "{} {number}", self.name.words()),
        }
    }
}

/// What the colours in a list are called if each is in it once.
pub fn called(colours: &[Colour]) -> Vec<Called> {
    let names: Vec<_> = colours.iter().map(|&colour| ColourName::nearest(colour)).collect();
    let number = |index: usize| names[..=index].iter().filter(|name| **name == names[index]).count() as u32;
    (0..colours.len()).map(|index| Called { name: names[index], number: number(index) }).collect()
}

impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02X}{green:02X}{blue:02X}")
    }
}

impl From<Colour> for String {
    fn from(colour: Colour) -> Self {
        colour.to_string()
    }
}

impl TryFrom<String> for Colour {
    type Error = UnknownColour;

    fn try_from(text: String) -> Result<Self, UnknownColour> {
        text.parse()
    }
}

/// Reads a usual name in any common spelling, or "#rrggbb".
impl FromStr for Colour {
    type Err = UnknownColour;

    fn from_str(text: &str) -> Result<Self, UnknownColour> {
        let unknown = || UnknownColour(text.into());
        let plain = text.trim().to_lowercase();
        if let Some(digits) = plain.strip_prefix('#') {
            let is_whole = digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
            let value = u32::from_str_radix(digits, 16).ok().filter(|_| is_whole).ok_or_else(unknown)?;
            let [_, red, green, blue] = value.to_be_bytes();
            return Ok(Self([red, green, blue]));
        }
        let words = plain.replace(['-', '_'], " ").replace("gray", "grey");
        let name = ColourName::ALL.into_iter().find(|name| name.words() == words);
        name.map(ColourName::colour).ok_or_else(unknown)
    }
}

impl fmt::Display for UnknownColour {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let names = ColourName::ALL.map(ColourName::words).join(", ");
        write!(f, "The app doesn't know the colour \"{}\". Take one of {names}, or #rrggbb", self.0)
    }
}

impl std::error::Error for UnknownColour {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_has_one_text_and_many_spellings() {
        for text in ["light grey", "Light-Gray", " light_grey ", "#b9bdc0", "#B9BDC0"] {
            assert_eq!(text.parse(), Ok(ColourName::LightGrey.colour()), "{text}");
        }
        for text in ["mauve", "", "#fff", "#12345g", "#+12345", "8B5A34"] {
            let error = text.parse::<Colour>().unwrap_err().to_string();
            assert!(error.contains(text) && error.contains("dark brown") && error.contains("#rrggbb"));
        }
        let brown = ColourName::Brown.colour();
        assert_eq!(serde_json::to_string(&brown).unwrap(), "\"#8B5A34\"");
        assert_eq!(serde_json::from_str::<Colour>("\"#8b5a34\"").unwrap(), brown);
    }

    #[test]
    fn other_colours_are_called_after_the_nearest() {
        for name in ColourName::ALL {
            assert_eq!(ColourName::nearest(name.colour()), name);
        }
        let cases = [
            ([255, 255, 255], ColourName::White),
            ([0, 0, 0], ColourName::Black),
            ([20, 70, 160], ColourName::Blue),
            ([200, 0, 0], ColourName::Red),
            ([0, 130, 40], ColourName::Green),
            ([90, 55, 35], ColourName::DarkBrown),
        ];
        for (colour, name) in cases {
            assert_eq!(ColourName::nearest(Colour(colour)), name, "{colour:?}");
        }
    }

    #[test]
    fn the_second_of_a_name_gets_a_number() {
        let [brown, other, black] = ["#8B5A34", "#855630", "#262626"].map(|text| text.parse().unwrap());
        let told = called(&[brown, black, other]).iter().map(Called::to_string).collect::<Vec<_>>();
        assert_eq!(told, ["brown", "black", "brown 2"]);
    }
}
