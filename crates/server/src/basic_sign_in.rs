use axum::http::{HeaderMap, header::AUTHORIZATION};

use crate::app_passwords::Typed;

pub fn typed_in(headers: &HeaderMap) -> Option<Typed> {
    let header = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, encoded) = header.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let pair = String::from_utf8(from_base64(encoded.trim())?).ok()?;
    let (username, password) = pair.split_once(':')?;
    Some(Typed {
        username: username.to_owned(),
        password: password.to_owned(),
    })
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let digits = text.trim_end_matches('=');
    if digits.len() % 4 == 1 {
        return None;
    }
    let mut bytes = Vec::with_capacity(digits.len() / 4 * 3 + 2);
    for four in digits.as_bytes().chunks(4) {
        let mut bits: u32 = 0;
        for at in 0..4 {
            let value = four.get(at).map_or(Some(0), |digit| value_of(*digit))?;
            bits = bits << 6 | u32::from(value);
        }
        let [_, decoded @ ..] = bits.to_be_bytes();
        bytes.extend(decoded.into_iter().take(four.len() - 1));
    }
    Some(bytes)
}

fn value_of(digit: u8) -> Option<u8> {
    match digit {
        b'A'..=b'Z' => Some(digit - b'A'),
        b'a'..=b'z' => Some(digit - b'a' + 26),
        b'0'..=b'9' => Some(digit - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_examples_of_rfc_4648() {
        for (text, bytes) in [
            ("", ""),
            ("Zg==", "f"),
            ("Zm8=", "fo"),
            ("Zm9v", "foo"),
            ("Zm9vYg==", "foob"),
            ("Zm9vYmE=", "fooba"),
            ("Zm9vYmFy", "foobar"),
        ] {
            assert_eq!(from_base64(text).as_deref(), Some(bytes.as_bytes()));
        }
        assert_eq!(
            from_base64("+/8=").as_deref(),
            Some([0xfb, 0xff].as_slice())
        );
        for unreadable in ["Z", "Zm9vZ", "Zm 9v", "Zm9-", "=Zg="] {
            assert_eq!(from_base64(unreadable), None, "{unreadable}");
        }
    }
}
