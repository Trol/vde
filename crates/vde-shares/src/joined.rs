use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read, Seek},
    os::unix::ffi::OsStringExt,
    path::PathBuf,
    thread,
};

use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    pub host: String,
    pub share: String,
    pub at: PathBuf,
}

impl Joined {
    pub fn watched(told: impl Fn(Vec<Self>) -> bool + Send + 'static) {
        thread::spawn(move || {
            let _ = follow(&told);
        });
    }
}

fn follow(told: &impl Fn(Vec<Joined>) -> bool) -> io::Result<()> {
    let mut table = File::open("/proc/self/mountinfo")?;
    let mut known = None;

    loop {
        let mut text = String::new();

        table.rewind()?;
        table.read_to_string(&mut text)?;

        let joined = Some(in_the_table(&text));

        if known != joined && !told(joined.clone().unwrap_or_default()) {
            return Ok(());
        }

        known = joined;

        let mut polled = [PollFd::new(&table, PollFlags::PRI | PollFlags::ERR)];

        while let Err(error) = poll(&mut polled, None) {
            if error != Errno::INTR {
                return Err(error.into());
            }
        }
    }
}

fn in_the_table(text: &str) -> Vec<Joined> {
    text.lines()
        .filter_map(|line| {
            let (place, kind) = line.split_once(" - ")?;
            let mut kind = kind.split(' ');

            let is_a_share = matches!(kind.next()?, "cifs" | "smb3" | "nfs" | "nfs4");
            let source = plain(kind.next()?).to_string_lossy().into_owned();
            let at = PathBuf::from(plain(place.split(' ').nth(4)?));
            let (host, share) = match source.strip_prefix("//") {
                Some(rest) => rest.split_once('/')?,
                None => source.split_once(":/")?,
            };

            is_a_share.then(|| Joined {
                host: host.to_owned(),
                share: share.to_owned(),
                at,
            })
        })
        .collect()
}

fn plain(escaped: &str) -> OsString {
    let mut bytes = Vec::with_capacity(escaped.len());
    let mut left = escaped.as_bytes();

    while let Some((first, after)) = left.split_first() {
        let number = (*first == b'\\')
            .then(|| std::str::from_utf8(after.get(..3)?).ok())
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());

        bytes.push(number.unwrap_or(*first));
        left = if number.is_some() { &after[3..] } else { after };
    }

    OsString::from_vec(bytes)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Joined, in_the_table};

    #[test]
    fn shares_are_found_among_what_is_mounted() {
        let text = "36 35 98:0 / / rw,noatime shared:1 - ext4 /dev/root rw\n\
                    90 36 0:50 / /run/My\\040Music rw,nosuid - cifs //box/My\\040Music rw\n\
                    91 36 0:51 / /srv rw - nfs4 other:/srv/all rw\n";
        let share = |host: &str, share: &str, at: &str| Joined {
            host: host.to_owned(),
            share: share.to_owned(),
            at: PathBuf::from(at),
        };

        assert_eq!(
            in_the_table(text),
            [
                share("box", "My Music", "/run/My Music"),
                share("other", "srv/all", "/srv"),
            ]
        );
    }
}
