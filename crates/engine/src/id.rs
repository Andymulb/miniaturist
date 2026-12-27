//! Ids of projects, which are also the names of their folders.

/// "Müller's Kater" becomes "muellers-kater".
pub(crate) fn from_name(name: &str) -> String {
    let mut id = String::new();
    for letter in name.chars().flat_map(char::to_lowercase) {
        match letter {
            'a'..='z' | '0'..='9' => id.push(letter),
            'ä' | 'æ' => id.push_str("ae"),
            'ö' | 'ø' | 'œ' => id.push_str("oe"),
            'ü' => id.push_str("ue"),
            'ß' => id.push_str("ss"),
            'à' | 'á' | 'â' | 'ã' | 'å' | 'ă' | 'ą' => id.push('a'),
            'ç' | 'č' | 'ć' => id.push('c'),
            'ď' | 'đ' => id.push('d'),
            'è' | 'é' | 'ê' | 'ë' | 'ě' | 'ę' => id.push('e'),
            'ğ' => id.push('g'),
            'ì' | 'í' | 'î' | 'ï' | 'ı' => id.push('i'),
            'ł' => id.push('l'),
            'ñ' | 'ń' | 'ň' => id.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ő' => id.push('o'),
            'ř' => id.push('r'),
            'š' | 'ś' | 'ş' | 'ș' => id.push('s'),
            'ť' | 'ț' => id.push('t'),
            'ù' | 'ú' | 'û' | 'ů' | 'ű' => id.push('u'),
            'ý' | 'ÿ' => id.push('y'),
            'ž' | 'ź' | 'ż' => id.push('z'),
            // Marks above and below letters can be characters of their own. macOS writes "Müller" like that.
            '\'' | '’' | '\u{300}'..='\u{36f}' => {}
            _ if id.ends_with('-') || id.is_empty() => {}
            _ => id.push('-'),
        }
    }
    id.truncate(40);
    let id = id.trim_end_matches('-');
    if id.is_empty() { "figure".into() } else { id.into() }
}

/// True for text that [`from_name`] could have made. Anything else could lead out of the folder with the projects.
pub(crate) fn is_valid(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_readable_ids() {
        for (name, id) in [
            ("Müller's Kater", "muellers-kater"),
            ("  Luna & Søren (2)  ", "luna-soeren-2"),
            ("../../etc", "etc"),
            ("Mu\u{308}ller I\u{307}nci", "muller-inci"),
            ("İnci", "inci"),
            ("Łukasz Dvořák", "lukasz-dvorak"),
            ("猫", "figure"),
        ] {
            assert_eq!(from_name(name), id);
            assert!(is_valid(id));
        }
        assert_eq!(from_name(&"abc ".repeat(30)).len(), 39);
        assert!(!is_valid("../luna") && !is_valid("Luna") && !is_valid(""));
    }
}
