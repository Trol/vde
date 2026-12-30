use encoding_rs::{ISO_8859_2, WINDOWS_1250, WINDOWS_1252, WINDOWS_1256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OneByte {
    Windows1252,
    Latin1,
    Windows1250,
    Latin2,
    Windows1256,
}

#[derive(Debug)]
pub(crate) struct Bytes {
    high: Vec<(char, u8)>,
}

impl OneByte {
    pub const ALL: [Self; 5] = [
        Self::Windows1252,
        Self::Latin1,
        Self::Windows1250,
        Self::Latin2,
        Self::Windows1256,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Windows1252 => "Windows-1252",
            Self::Latin1 => "ISO 8859-1",
            Self::Windows1250 => "Windows-1250",
            Self::Latin2 => "ISO 8859-2",
            Self::Windows1256 => "Windows-1256",
        }
    }

    pub fn read(self, bytes: &[u8]) -> String {
        let table = match self {
            Self::Latin1 => return bytes.iter().map(|byte| char::from(*byte)).collect(),
            Self::Windows1252 => WINDOWS_1252,
            Self::Windows1250 => WINDOWS_1250,
            Self::Latin2 => ISO_8859_2,
            Self::Windows1256 => WINDOWS_1256,
        };

        table.decode_without_bom_handling(bytes).0.into_owned()
    }

    pub fn guessed(bytes: &[u8]) -> Self {
        const LOOKED_AT: usize = 1 << 16;

        let first_high = bytes.iter().position(|byte| !byte.is_ascii()).unwrap_or(0);
        let from = first_high.saturating_sub(LOOKED_AT / 8);
        let looked_at = &bytes[from..bytes.len().min(from + LOOKED_AT)];
        let [usual, others @ ..] = Self::ALL;

        others
            .into_iter()
            .fold((usual.score(looked_at), usual), |best, other| {
                let score = other.score(looked_at);

                if score > best.0 { (score, other) } else { best }
            })
            .1
    }

    pub(crate) fn bytes(self) -> Bytes {
        let every_high: Vec<u8> = (0x80..=0xff).collect();
        let mut high: Vec<(char, u8)> = self.read(&every_high).chars().zip(every_high).collect();

        high.sort_unstable();

        Bytes { high }
    }

    fn has_as_a_usual_letter(self, letter: char) -> bool {
        match self {
            Self::Windows1252 | Self::Latin1 => {
                "àáâãäåæçèéêëìíîïñòóôõöøùúûüýÿœßÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÑÒÓÔÕÖØÙÚÛÜÝŒ".contains(letter)
            }

            Self::Windows1250 | Self::Latin2 => {
                "ąćęłńóśźżĄĆĘŁŃÓŚŹŻáčďéěíňřšťúůýžÁČĎÉĚÍŇŘŠŤÚŮÝŽőűŐŰäöüÄÖÜßăîâșşțţĂÎÂȘŞȚŢđĐ"
                    .contains(letter)
            }

            Self::Windows1256 => ('\u{621}'..='\u{652}').contains(&letter),
        }
    }

    fn score(self, bytes: &[u8]) -> i64 {
        const BETWEEN_WORDS: &str = "‘’‚“”„«»–—…\u{a0}،؛؟";
        const MARKS: &str = "•€°§·×½¼¾²³±µ©®™£¥¢‹›¿¡";

        let letters: Vec<char> = self.read(bytes).chars().collect();
        let is_high = |at: usize| bytes.get(at).is_some_and(|byte| !byte.is_ascii());

        (0..letters.len())
            .filter(|at| is_high(*at))
            .map(|at| {
                let letter = letters[at];
                let beside = [at.checked_sub(1), Some(at + 1)].map(|beside| {
                    beside
                        .filter(|beside| {
                            letters
                                .get(*beside)
                                .is_some_and(|letter| letter.is_alphabetic())
                        })
                        .map(is_high)
                });
                let is_beside_ascii = beside.contains(&Some(false));
                let is_beside_another = beside.contains(&Some(true));
                let is_inside_a_word = beside.iter().all(Option::is_some);

                if letter.is_control() {
                    -4
                } else if self.has_as_a_usual_letter(letter) {
                    match self {
                        Self::Windows1256 if is_beside_another => 2,
                        Self::Windows1256 if is_beside_ascii => -2,
                        Self::Windows1256 => 0,
                        _ if is_beside_ascii => 2,
                        _ => 0,
                    }
                } else if BETWEEN_WORDS.contains(letter) {
                    1
                } else if letter.is_alphabetic() {
                    0
                } else if is_inside_a_word {
                    -2
                } else {
                    i64::from(MARKS.contains(letter))
                }
            })
            .sum()
    }
}

impl Bytes {
    pub(crate) fn of(&self, letter: char) -> Option<u8> {
        if letter.is_ascii() {
            return Some(letter as u8);
        }

        self.high
            .binary_search_by_key(&letter, |(known, _)| *known)
            .ok()
            .map(|at| self.high[at].1)
    }
}

#[cfg(test)]
mod tests {
    use super::OneByte;

    fn written(one_byte: OneByte, text: &str) -> Vec<u8> {
        let bytes = one_byte.bytes();

        text.chars()
            .map(|letter| {
                bytes
                    .of(letter)
                    .unwrap_or_else(|| panic!("{one_byte:?} has no {letter:?}"))
            })
            .collect()
    }

    #[test]
    fn every_byte_is_read_as_a_letter_of_its_own_and_written_back_as_it_was() {
        let every: Vec<u8> = (0..=0xff).collect();

        for one_byte in OneByte::ALL {
            let read = one_byte.read(&every);

            assert!(!read.contains('\u{fffd}'), "{one_byte:?}");
            assert_eq!(written(one_byte, &read), every, "{one_byte:?}");
        }
    }

    #[test]
    fn what_a_text_is_written_in_is_guessed_from_how_it_would_read() {
        let samples = [
            (
                OneByte::Windows1252,
                "Voilà, c'est très bien — « déjà » l'été à côté. Grüße aus Köln, señor.",
            ),
            (OneByte::Windows1252, "It’s “quoted” – and costs 5 €."),
            (
                OneByte::Latin1,
                "Fußgängerübergänge und Äpfel, señor Muñoz.",
            ),
            (
                OneByte::Windows1250,
                "Zażółć gęślą jaźń. Mąż łowił łososie w głębokiej wodzie.",
            ),
            (
                OneByte::Latin2,
                "Zażółć gęślą jaźń. Mąż łowił łososie w głębokiej wodzie.",
            ),
            (
                OneByte::Windows1250,
                "Příliš žluťoučký kůň úpěl ďábelské ódy, že šťastně žil.",
            ),
            (
                OneByte::Latin2,
                "Příliš žluťoučký kůň úpěl ďábelské ódy, že šťastně žil.",
            ),
            (
                OneByte::Windows1256,
                "مرحبا بالعالم، هذا نص عربي قصير للتجربة: file.txt",
            ),
        ];

        for (one_byte, text) in samples {
            let guessed = OneByte::guessed(&written(one_byte, text));
            let guessed_reads_it_the_same = guessed.read(&written(one_byte, text)) == text;

            assert!(guessed_reads_it_the_same, "{text:?}: {guessed:?}");
        }
    }
}
