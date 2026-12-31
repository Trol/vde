use std::{io, thread, time::Duration};

const FROM_US: u8 = 0x51;
const TO_THE_SCREEN: u8 = 0x6e;
const TO_US: u8 = 0x50;
const BRIGHTNESS: u8 = 0x10;

pub trait Wire {
    fn says(&mut self, bytes: &[u8]) -> io::Result<()>;

    fn hears(&mut self, into: &mut [u8]) -> io::Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub now: u16,
    pub most: u16,
}

pub fn brightness_of(wire: &mut impl Wire) -> Option<Level> {
    const TRIES: usize = 4;
    const UNTIL_IT_ANSWERS: Duration = Duration::from_millis(40);
    const LONGEST: usize = 11;

    (0..TRIES).find_map(|_| {
        let mut told = [0; LONGEST];

        wire.says(&message(&[0x01, BRIGHTNESS])).ok()?;
        thread::sleep(UNTIL_IT_ANSWERS);
        wire.hears(&mut told).ok()?;
        answered(&told)
    })
}

pub fn put_brightness(wire: &mut impl Wire, level: u16) -> io::Result<()> {
    const UNTIL_IT_HEARS_AGAIN: Duration = Duration::from_millis(50);

    let [high, low] = level.to_be_bytes();

    let said = wire.says(&message(&[0x03, BRIGHTNESS, high, low]));

    thread::sleep(UNTIL_IT_HEARS_AGAIN);
    said
}

fn message(words: &[u8]) -> Vec<u8> {
    const LENGTH_FOLLOWS: u8 = 0x80;

    let mut bytes = vec![FROM_US, LENGTH_FOLLOWS | words.len() as u8];

    bytes.extend_from_slice(words);
    bytes.push(summed(TO_THE_SCREEN, &bytes));
    bytes
}

fn answered(told: &[u8; 11]) -> Option<Level> {
    let [
        from,
        length,
        kind,
        result,
        what,
        _,
        most_high,
        most_low,
        high,
        low,
        sum,
    ] = *told;

    let is_of_the_brightness =
        (from, length, kind, result, what) == (TO_THE_SCREEN, 0x88, 0x02, 0, BRIGHTNESS);
    let is_whole = summed(TO_US, &told[..10]) == sum;

    let level = Level {
        now: u16::from_be_bytes([high, low]),
        most: u16::from_be_bytes([most_high, most_low]),
    };

    (is_of_the_brightness && is_whole && level.most > 0).then_some(Level {
        now: level.now.min(level.most),
        ..level
    })
}

fn summed(start: u8, bytes: &[u8]) -> u8 {
    bytes.iter().fold(start, |sum, byte| sum ^ byte)
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, io};

    use super::{Level, Wire, brightness_of, message, put_brightness, summed};

    #[derive(Default)]
    struct Screen {
        answers: VecDeque<[u8; 11]>,
        heard: Vec<Vec<u8>>,
    }

    impl Wire for Screen {
        fn says(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.heard.push(bytes.to_vec());
            Ok(())
        }

        fn hears(&mut self, into: &mut [u8]) -> io::Result<()> {
            let answer = self.answers.pop_front().ok_or(io::ErrorKind::TimedOut)?;

            into.copy_from_slice(&answer);
            Ok(())
        }
    }

    fn told(result: u8, most: u16, now: u16) -> [u8; 11] {
        let ([most_high, most_low], [high, low]) = (most.to_be_bytes(), now.to_be_bytes());

        let mut bytes = [
            0x6e, 0x88, 0x02, result, 0x10, 0, most_high, most_low, high, low, 0,
        ];

        bytes[10] = summed(0x50, &bytes[..10]);
        bytes
    }

    fn asked(answers: impl IntoIterator<Item = [u8; 11]>) -> Option<Level> {
        brightness_of(&mut Screen {
            answers: answers.into_iter().collect(),
            ..Screen::default()
        })
    }

    #[test]
    fn the_messages_are_those_of_the_standard() {
        assert_eq!(message(&[0x01, 0x10]), [0x51, 0x82, 0x01, 0x10, 0xac]);

        let mut screen = Screen::default();

        put_brightness(&mut screen, 50).unwrap();

        assert_eq!(
            screen.heard,
            [vec![0x51, 0x84, 0x03, 0x10, 0x00, 0x32, 0x9a]]
        );
    }

    #[test]
    fn a_screen_that_was_not_ready_or_garbled_it_is_asked_again() {
        let mut garbled = told(0, 100, 30);
        let mut not_ready = [0; 11];

        garbled[9] ^= 0x40;
        not_ready[..3].copy_from_slice(&[0x6e, 0x80, 0xbe]);

        assert_eq!(
            asked([not_ready, garbled, told(0, 100, 30)]),
            Some(Level { now: 30, most: 100 })
        );
    }

    #[test]
    fn a_screen_without_such_a_level_or_an_answer_has_none() {
        assert_eq!(asked([told(1, 100, 30); 4]), None);
        assert_eq!(asked([told(0, 0, 0); 4]), None);
        assert_eq!(asked([]), None);
        assert_eq!(asked([told(0, 80, 90)]), Some(Level { now: 80, most: 80 }));
    }
}
