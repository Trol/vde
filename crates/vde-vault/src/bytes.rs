use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use zeroize::Zeroizing;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Bytes(Zeroizing<Vec<u8>>);

impl Bytes {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Zeroizing::new(bytes.to_vec()))
    }

    pub fn owned(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }

    pub fn reveal(&self) -> &[u8] {
        &self.0
    }

    pub fn as_text(&self) -> Option<&str> {
        std::str::from_utf8(&self.0).ok()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn in_hex(&self) -> Zeroizing<String> {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";

        let mut hex = Zeroizing::new(String::with_capacity(self.0.len() * 2));

        for byte in self.0.iter() {
            hex.push(char::from(DIGITS[usize::from(byte >> 4)]));
            hex.push(char::from(DIGITS[usize::from(byte & 15)]));
        }

        hex
    }

    fn from_hex(hex: &str) -> Option<Self> {
        let digit = |letter: u8| {
            char::from(letter)
                .to_digit(16)
                .and_then(|digit| u8::try_from(digit).ok())
        };

        if !hex.len().is_multiple_of(2) {
            return None;
        }

        let mut bytes = Zeroizing::new(Vec::with_capacity(hex.len() / 2));

        for pair in hex.as_bytes().as_chunks::<2>().0 {
            bytes.push(digit(pair[0])? << 4 | digit(pair[1])?);
        }

        Some(Self(bytes))
    }
}

impl fmt::Debug for Bytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Bytes")
    }
}

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.in_hex())
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let hex = Zeroizing::new(String::deserialize(from)?);

        Self::from_hex(&hex).ok_or_else(|| D::Error::custom("these are no bytes in hex"))
    }
}

#[cfg(test)]
mod tests {
    use super::Bytes;

    #[test]
    fn bytes_come_back_from_the_text_they_are_kept_as() {
        let bytes = Bytes::of(&[0, 1, 15, 16, 255, b'x']);
        let text = serde_json::to_string(&bytes).unwrap();

        assert_eq!(text, "\"00010f10ff78\"");
        assert_eq!(serde_json::from_str::<Bytes>(&text).unwrap(), bytes);

        for odd in ["\"0\"", "\"0g\"", "\"ää\"", "3"] {
            assert!(serde_json::from_str::<Bytes>(odd).is_err(), "{odd}");
        }
    }

    #[test]
    fn debug_of_bytes_says_nothing_of_them() {
        assert_eq!(format!("{:?}", Bytes::of(b"hunter2")), "Bytes");
    }
}
