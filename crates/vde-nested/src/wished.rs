use std::env;

use vde_core::Size;

use crate::error::{Error, Result};

const SIZE: &str = "VDE_WINDOW_SIZE";
const COUNT: &str = "VDE_WINDOWS";
const STRETCHES: &str = "VDE_WINDOW_STRETCHES";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wished {
    pub size: Size,
    pub count: usize,
    pub stretches: bool,
}

impl Wished {
    pub fn said() -> Result<Self> {
        Self::told_by(|variable| env::var(variable).ok())
    }

    fn told_by(ask: impl Fn(&'static str) -> Option<String>) -> Result<Self> {
        const USUAL: Size = Size {
            width: 1280,
            height: 800,
        };
        const MOST: usize = 8;

        let size = match ask(SIZE) {
            Some(said) => size_in(&said).ok_or(Error::NoSize { said })?,
            None => USUAL,
        };
        let count = match ask(COUNT) {
            Some(said) => said
                .parse()
                .ok()
                .filter(|count| (1..=MOST).contains(count))
                .ok_or(Error::NoCount { said })?,
            None => 1,
        };

        Ok(Self {
            size,
            count,
            stretches: ask(STRETCHES).is_some(),
        })
    }
}

fn size_in(said: &str) -> Option<Size> {
    const SIDES: std::ops::RangeInclusive<i32> = 64..=16_384;

    let (width, height) = said.split_once('x')?;
    let side = |said: &str| said.parse().ok().filter(|side| SIDES.contains(side));

    Some(Size {
        width: side(width)?,
        height: side(height)?,
    })
}

#[cfg(test)]
mod tests {
    use vde_core::Size;

    use super::{COUNT, Error, SIZE, STRETCHES, Wished};

    fn told(said: &[(&'static str, &str)]) -> crate::error::Result<Wished> {
        Wished::told_by(|asked| {
            said.iter()
                .find(|(variable, _)| *variable == asked)
                .map(|(_, said)| (*said).to_owned())
        })
    }

    #[test]
    fn one_window_that_keeps_its_size_is_opened_unless_told_otherwise() {
        let usual = told(&[]).unwrap();
        let wished = told(&[(SIZE, "1920x1080"), (COUNT, "2"), (STRETCHES, "1")]).unwrap();

        assert_eq!((usual.count, usual.stretches), (1, false));
        assert_eq!(
            wished,
            Wished {
                size: Size {
                    width: 1920,
                    height: 1080
                },
                count: 2,
                stretches: true,
            }
        );
    }

    #[test]
    fn what_is_no_size_and_no_number_is_refused() {
        for said in ["1280", "0x800", "x", "1280x", "99999x800", "-5x800"] {
            assert!(matches!(told(&[(SIZE, said)]), Err(Error::NoSize { .. })));
        }

        for said in ["0", "9", "two"] {
            assert!(matches!(told(&[(COUNT, said)]), Err(Error::NoCount { .. })));
        }
    }
}
