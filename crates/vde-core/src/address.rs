use std::{
    ffi::OsString,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

pub fn address_of(path: &Path) -> String {
    let mut address = "file://".to_owned();

    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~!$&'()*+,;=:@".contains(byte) {
            address.push(char::from(*byte));
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }

    address
}

pub fn path_of(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    let path = rest.get(rest.find('/')?..)?;

    Some(PathBuf::from(OsString::from_vec(without_percents(path))))
}

pub fn without_percents(path: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();

    while let Some((byte, after)) = rest.split_first() {
        let escaped = (*byte == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());

        match escaped {
            Some(escaped) => {
                bytes.push(escaped);
                rest = &after[2..];
            }

            None => {
                bytes.push(*byte);
                rest = after;
            }
        }
    }

    bytes
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{address_of, path_of};

    #[test]
    fn a_path_becomes_an_address_and_comes_back() {
        for (path, address) in [
            ("/a b/ü", "file:///a%20b/%C3%BC"),
            ("/50%", "file:///50%25"),
            ("/", "file:///"),
        ] {
            assert_eq!(address_of(Path::new(path)), address);
            assert_eq!(path_of(address), Some(PathBuf::from(path)));
        }

        assert_eq!(path_of("smb://host/share"), None);
        assert_eq!(path_of("file://host/a"), Some(PathBuf::from("/a")));
    }
}
