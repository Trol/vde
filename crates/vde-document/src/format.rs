use std::io::{self, Write};

use crate::{
    one_byte::{Bytes, OneByte},
    rope::Rope,
};

const MARK: [u8; 3] = [0xef, 0xbb, 0xbf];
const LITTLE_MARK: [u8; 2] = [0xff, 0xfe];
const BIG_MARK: [u8; 2] = [0xfe, 0xff];

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("it is not text: there is an empty byte at {at}")]
    NotText { at: usize },
    #[error("it is neither UTF-8 nor UTF-16: what is at byte {at} is no letter")]
    NotUtf8 { at: usize },
    #[error("it says it is UTF-16, and what is at byte {at} is no letter of it")]
    NotUtf16 { at: usize },
    #[error("{} has no {letter:?}", encoding.name())]
    NoSuchLetter { letter: char, encoding: OneByte },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8 { has_a_mark: bool },
    Utf16 { is_big: bool },
    OneByte(OneByte),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ending {
    #[default]
    Lf,
    CrLf,
    Cr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub encoding: Encoding,
    pub ending: Ending,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            encoding: Encoding::Utf8 { has_a_mark: false },
            ending: Ending::Lf,
        }
    }
}

impl Ending {
    pub const fn text(self) -> &'static str {
        match self {
            Self::CrLf => "\r\n",
            Self::Lf | Self::Cr => "\n",
        }
    }

    #[must_use]
    pub fn applied_to(self, text: &Rope) -> Rope {
        let mut changed = String::with_capacity(text.len() + text.lines());
        let mut follows_a_return = false;

        for chunk in text.chunks(0..text.len()) {
            for piece in chunk.split_inclusive('\n') {
                let Some(line) = piece.strip_suffix('\n') else {
                    changed.push_str(piece);
                    follows_a_return = piece.ends_with('\r');
                    continue;
                };

                changed.push_str(line);

                let has_a_return = line.ends_with('\r') || line.is_empty() && follows_a_return;

                match (self, has_a_return) {
                    (Self::CrLf, false) => changed.push('\r'),

                    (Self::Lf | Self::Cr, true) => {
                        changed.pop();
                    }

                    _ => {}
                }

                changed.push('\n');
                follows_a_return = false;
            }
        }

        Rope::from(&*changed).with_tab_stop(text.tab_stop())
    }

    fn of(text: &str) -> Self {
        match text.find('\n') {
            Some(at) if text[..at].ends_with('\r') => Self::CrLf,
            Some(_) => Self::Lf,
            None if text.contains('\r') => Self::Cr,
            None => Self::Lf,
        }
    }
}

pub fn decoded(mut bytes: Vec<u8>) -> Result<(Rope, Format)> {
    let big = bytes.starts_with(&BIG_MARK);

    let (text, encoding) = if big || bytes.starts_with(&LITTLE_MARK) {
        (of_utf16(&bytes, big)?, Encoding::Utf16 { is_big: big })
    } else {
        let has_a_mark = bytes.starts_with(&MARK);
        let skipped = if has_a_mark { MARK.len() } else { 0 };

        bytes.drain(..skipped);

        let text = String::from_utf8(bytes).map_err(|error| Error::NotUtf8 {
            at: skipped + error.utf8_error().valid_up_to(),
        })?;

        (text, Encoding::Utf8 { has_a_mark })
    };

    held(text, encoding)
}

pub fn decoded_as(bytes: &[u8], encoding: OneByte) -> Result<(Rope, Format)> {
    held(encoding.read(bytes), Encoding::OneByte(encoding))
}

pub fn is_of_another_encoding(bytes: &[u8]) -> bool {
    let has_a_mark = [&MARK[..], &LITTLE_MARK, &BIG_MARK]
        .iter()
        .any(|mark| bytes.starts_with(mark));

    if has_a_mark || bytes.contains(&0) || str::from_utf8(bytes).is_ok() {
        return false;
    }

    let controls = bytes
        .iter()
        .filter(|byte| byte.is_ascii_control() && !b"\t\n\r\x0c\x1b".contains(byte))
        .count();

    controls <= bytes.len() / 100
}

pub fn first_unwritable(text: &Rope, encoding: Encoding) -> Option<(usize, char)> {
    let Encoding::OneByte(one_byte) = encoding else {
        return None;
    };
    let bytes = one_byte.bytes();
    let mut before = 0;

    text.chunks(0..text.len()).find_map(|chunk| {
        let found = chunk
            .char_indices()
            .find(|(_, letter)| bytes.of(*letter).is_none())
            .map(|(at, letter)| (before + at, letter));

        before += chunk.len();
        found
    })
}

fn held(mut text: String, encoding: Encoding) -> Result<(Rope, Format)> {
    if let Some(at) = text.find('\0') {
        return Err(Error::NotText { at });
    }

    let ending = Ending::of(&text);

    if ending == Ending::Cr {
        text = text.replace('\r', "\n");
    }

    Ok((Rope::from(&*text), Format { encoding, ending }))
}

pub fn encoded(text: &Rope, format: Format, into: &mut impl Write) -> io::Result<()> {
    match format.encoding {
        Encoding::Utf8 { has_a_mark: true } => into.write_all(&MARK)?,
        Encoding::Utf16 { is_big: true } => into.write_all(&BIG_MARK)?,
        Encoding::Utf16 { is_big: false } => into.write_all(&LITTLE_MARK)?,
        Encoding::Utf8 { has_a_mark: false } | Encoding::OneByte(_) => {}
    }

    let mut bytes = Vec::new();
    let table: Option<(OneByte, Bytes)> = match format.encoding {
        Encoding::OneByte(one_byte) => Some((one_byte, one_byte.bytes())),
        _ => None,
    };

    for chunk in text.chunks(0..text.len()) {
        bytes.clear();

        match format.encoding {
            Encoding::Utf8 { .. } => bytes.extend_from_slice(chunk.as_bytes()),

            Encoding::OneByte(_) => {
                if let Some((encoding, table)) = &table {
                    for letter in chunk.chars() {
                        let byte = table.of(letter).ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidData,
                                Error::NoSuchLetter {
                                    letter,
                                    encoding: *encoding,
                                },
                            )
                        })?;

                        bytes.push(byte);
                    }
                }
            }

            Encoding::Utf16 { is_big } => {
                for unit in chunk.encode_utf16() {
                    bytes.extend_from_slice(&if is_big {
                        unit.to_be_bytes()
                    } else {
                        unit.to_le_bytes()
                    });
                }
            }
        }

        if format.ending == Ending::Cr {
            let width = match format.encoding {
                Encoding::Utf8 { .. } | Encoding::OneByte(_) => 1,
                Encoding::Utf16 { .. } => 2,
            };
            let (old, new): (&[u8], &[u8]) = match format.encoding {
                Encoding::Utf8 { .. } | Encoding::OneByte(_) => (b"\n", b"\r"),
                Encoding::Utf16 { is_big: true } => (&[0, b'\n'], &[0, b'\r']),
                Encoding::Utf16 { is_big: false } => (&[b'\n', 0], &[b'\r', 0]),
            };

            for unit in bytes.chunks_exact_mut(width) {
                if unit == old {
                    unit.copy_from_slice(new);
                }
            }
        }

        into.write_all(&bytes)?;
    }

    Ok(())
}

fn of_utf16(bytes: &[u8], is_big: bool) -> Result<String> {
    let body = &bytes[2..];
    let (units, rest) = body.as_chunks::<2>();

    if !rest.is_empty() {
        return Err(Error::NotUtf16 {
            at: bytes.len() - 1,
        });
    }

    let units = units.iter().map(|unit| {
        if is_big {
            u16::from_be_bytes(*unit)
        } else {
            u16::from_le_bytes(*unit)
        }
    });
    let mut text = String::with_capacity(body.len() / 2);
    let mut at = 2;

    for letter in char::decode_utf16(units) {
        let letter = letter.map_err(|_| Error::NotUtf16 { at })?;

        at += 2 * letter.len_utf16();
        text.push(letter);
    }

    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::{
        Encoding, Ending, Error, Format, decoded, decoded_as, encoded, first_unwritable,
        is_of_another_encoding,
    };
    use crate::{one_byte::OneByte, rope::Rope};

    fn utf16(text: &str, is_big: bool) -> Vec<u8> {
        std::iter::once(0xfeff)
            .chain(text.encode_utf16())
            .flat_map(|unit| {
                if is_big {
                    unit.to_be_bytes()
                } else {
                    unit.to_le_bytes()
                }
            })
            .collect()
    }

    #[test]
    fn a_file_is_written_back_as_it_was_read() {
        let kinds: [(Vec<u8>, Ending); 7] = [
            (b"plain\ntext".to_vec(), Ending::Lf),
            (
                b"\xef\xbb\xbfmarked\r\nand mixed\nendings\r\n".to_vec(),
                Ending::CrLf,
            ),
            (b"old\rmac\r".to_vec(), Ending::Cr),
            (utf16("wide \u{1f389}\r\nx", false), Ending::CrLf),
            (utf16("wide\n漢", true), Ending::Lf),
            (utf16("old\rwide", true), Ending::Cr),
            (Vec::new(), Ending::Lf),
        ];

        for (bytes, ending) in kinds {
            let (text, format) = decoded(bytes.clone()).unwrap();
            let mut written = Vec::new();

            encoded(&text, format, &mut written).unwrap();

            assert_eq!(format.ending, ending, "{bytes:?}");
            assert_eq!(written, bytes, "{bytes:?}");
        }
    }

    #[test]
    fn line_endings_are_made_all_one_kind_however_they_were_mixed() {
        let long = "a line of the text\r\n".repeat(500);
        let mixed = Rope::from(&*format!("one\ntwo\r\n{long}three\r\n\nfour\r"));
        let held = |text: &Rope| text.slice(0..text.len());
        let with_returns = Ending::CrLf.applied_to(&mixed);
        let without = Ending::Lf.applied_to(&mixed);

        assert_eq!(
            held(&with_returns),
            held(&mixed).replace("\r\n", "\n").replace('\n', "\r\n")
        );
        assert_eq!(held(&without), held(&mixed).replace("\r\n", "\n"));
    }

    #[test]
    fn a_file_of_one_byte_a_letter_is_written_back_as_it_was_read() {
        let kinds: [(&[u8], OneByte, Ending); 3] = [
            (b"caf\xe9\r\n\x80 5\r\n", OneByte::Windows1252, Ending::CrLf),
            (b"za\xbf\xf3\xb3\xe6\ngo", OneByte::Windows1250, Ending::Lf),
            (b"\xc7\xc8\rold\r", OneByte::Windows1256, Ending::Cr),
        ];

        for (bytes, one_byte, ending) in kinds {
            assert!(is_of_another_encoding(bytes), "{bytes:?}");

            let (text, format) = decoded_as(bytes, one_byte).unwrap();
            let mut written = Vec::new();

            encoded(&text, format, &mut written).unwrap();

            assert_eq!(format.ending, ending, "{bytes:?}");
            assert_eq!(format.encoding, Encoding::OneByte(one_byte));
            assert_eq!(written, bytes, "{bytes:?}");
        }
    }

    #[test]
    fn a_letter_that_the_encoding_lacks_is_found_and_never_written_as_another() {
        let text = Rope::from(&*format!("{}é and then ł and ą", "line\n".repeat(900)));
        let format = Format {
            encoding: Encoding::OneByte(OneByte::Latin1),
            ending: Ending::Lf,
        };
        let at = text.slice(0..text.len()).find('ł').unwrap();

        assert_eq!(first_unwritable(&text, format.encoding), Some((at, 'ł')));
        assert_eq!(
            first_unwritable(&text, Encoding::OneByte(OneByte::Windows1250)),
            None
        );
        assert_eq!(first_unwritable(&text, Format::default().encoding), None);
        assert!(encoded(&text, format, &mut Vec::new()).is_err());
    }

    #[test]
    fn only_a_text_is_taken_to_be_of_another_encoding() {
        assert!(!is_of_another_encoding("zażółć".as_bytes()));
        assert!(!is_of_another_encoding(b"\xff\xfea\0"));
        assert!(!is_of_another_encoding(b"\xef\xbb\xbfcaf\xe9"));
        assert!(!is_of_another_encoding(b"\x7fELF\0\xe9"));
        assert!(!is_of_another_encoding(b"\x01\x02\x03\xe9 binary"));
    }

    #[test]
    fn a_mark_is_no_part_of_the_text() {
        let (text, format) = decoded(b"\xef\xbb\xbfa".to_vec()).unwrap();

        assert_eq!(text.slice(0..text.len()), "a");
        assert_eq!(
            format,
            Format {
                encoding: Encoding::Utf8 { has_a_mark: true },
                ending: Ending::Lf,
            }
        );
    }

    #[test]
    fn what_is_not_text_is_refused_with_where_it_shows() {
        let refused = |bytes: &[u8]| decoded(bytes.to_vec()).map(|_| ());

        assert_eq!(refused(b"ELF\0\0"), Err(Error::NotText { at: 3 }));
        assert_eq!(refused(b"caf\xe9"), Err(Error::NotUtf8 { at: 3 }));
        assert_eq!(refused(b"\xff\xfea\0b"), Err(Error::NotUtf16 { at: 4 }));
        assert_eq!(
            refused(b"\xff\xfea\0\0\xd8b\0"),
            Err(Error::NotUtf16 { at: 4 })
        );
    }
}
