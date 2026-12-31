use std::{fmt, fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt, path::Path, str::FromStr};

use rustix::fs::OFlags;
use sha2::{Digest, Sha256};

use crate::{
    copying::Going,
    error::{Error, Result},
};

const LONG: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checksum([u8; LONG]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAChecksum;

impl Checksum {
    pub fn of(path: &Path, going: &Going) -> Result<Self> {
        const AT_ONCE: usize = 1 << 20;

        let failed = |source| Error::read(path, source);
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(OFlags::NONBLOCK.bits().cast_signed())
            .open(path)
            .map_err(failed)?;
        let about = file.metadata().map_err(failed)?;

        if !about.is_file() {
            return Err(Error::NotAFile {
                path: path.to_path_buf(),
            });
        }

        going.expect(about.len());

        let mut sum = Sha256::new();
        let mut held = vec![0; AT_ONCE];

        loop {
            going.goes_on()?;

            let read = file.read(&mut held).map_err(failed)?;

            if read == 0 {
                return Ok(Self(sum.finalize().into()));
            }

            sum.update(&held[..read]);
            going.advance(read as u64);
        }
    }
}

impl fmt::Display for Checksum {
    fn fmt(&self, into: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(into, "{byte:02x}"))
    }
}

impl FromStr for Checksum {
    type Err = NotAChecksum;

    fn from_str(said: &str) -> std::result::Result<Self, NotAChecksum> {
        let digits = said
            .split(|letter: char| !letter.is_ascii_alphanumeric())
            .find(|word| {
                word.len() == 2 * LONG && word.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            .ok_or(NotAChecksum)?;
        let mut sum = [0; LONG];

        for (place, byte) in sum.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&digits[2 * place..2 * place + 2], 16)
                .map_err(|_| NotAChecksum)?;
        }

        Ok(Self(sum))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rustix::fs::{CWD, FileType, Mode, mknodat};

    use super::{Checksum, NotAChecksum};
    use crate::{copying::Going, error::Error, scratch::Scratch};

    const OF_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn what_a_file_holds_makes_its_checksum() {
        let scratch = Scratch::new("checksum");

        fs::write(scratch.at("abc"), "abc").unwrap();

        let sum = Checksum::of(&scratch.at("abc"), &Going::new(|_| {})).unwrap();

        assert_eq!(sum.to_string(), OF_ABC);
    }

    #[test]
    fn a_pipe_is_not_waited_for_and_a_stop_is_heard() {
        let scratch = Scratch::new("checksum-pipe");
        let (pipe, file) = (scratch.at("pipe"), scratch.at("file"));

        mknodat(CWD, &pipe, FileType::Fifo, Mode::RUSR | Mode::WUSR, 0).unwrap();
        fs::write(&file, "abc").unwrap();

        let going = Going::new(|_| {});

        assert!(matches!(
            Checksum::of(&pipe, &going),
            Err(Error::NotAFile { .. })
        ));

        going.stop();

        assert!(matches!(Checksum::of(&file, &going), Err(Error::Stopped)));
    }

    #[test]
    fn a_checksum_is_read_however_it_is_given() {
        let sum: Checksum = OF_ABC.parse().unwrap();

        for given in [
            format!("  {}\n", OF_ABC.to_uppercase()),
            format!("{OF_ABC}  picture.iso"),
            format!("sha256:{OF_ABC}"),
            format!("SHA256 (picture.iso) = {OF_ABC}"),
        ] {
            assert_eq!(given.parse(), Ok(sum));
        }

        assert_eq!(OF_ABC[1..].parse::<Checksum>(), Err(NotAChecksum));
        assert_eq!("".parse::<Checksum>(), Err(NotAChecksum));
    }
}
