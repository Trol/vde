use std::{
    ffi::{OsStr, OsString},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Component, Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Led {
    To(PathBuf),
    ThroughOthers,
    OutOfReach,
}

pub fn is_a_name(name: &[u8]) -> bool {
    const LONGEST: usize = 255;

    !matches!(name, b"" | b"." | b"..")
        && name.len() <= LONGEST
        && !name.iter().any(|byte| matches!(byte, b'/' | 0))
}

pub fn led_to(target: &[u8], depth: usize, root: &Path) -> Led {
    if target.is_empty() || target.contains(&0) {
        return Led::OutOfReach;
    }

    let is_absolute = target.starts_with(b"/");
    let mut ups = 0;
    let mut names: Vec<&[u8]> = Vec::new();

    for part in target.split(|byte| *byte == b'/') {
        match part {
            b"" | b"." => {}
            b".." if !names.is_empty() => return Led::ThroughOthers,
            b".." if is_absolute => {}
            b".." => ups += 1,
            name if is_a_name(name) => names.push(name),
            _ => return Led::OutOfReach,
        }
    }

    if is_absolute {
        let of_the_root: Vec<&[u8]> = names_of(root).collect();

        match names.strip_prefix(of_the_root.as_slice()) {
            Some(below) => names = below.to_vec(),
            None => return Led::OutOfReach,
        }

        ups = depth;
    } else if ups > depth {
        return Led::OutOfReach;
    }

    let mut led: Vec<&[u8]> = vec![b".."; ups];

    led.extend(names);

    if led.is_empty() {
        led.push(b".");
    }

    Led::To(PathBuf::from(OsString::from_vec(led.join(&b'/'))))
}

fn names_of(path: &Path) -> impl Iterator<Item = &[u8]> {
    path.components().filter_map(|part| match part {
        Component::Normal(name) => Some(OsStr::as_bytes(name)),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Component, Path, PathBuf};

    use super::{Led, is_a_name, led_to};

    fn to(path: &str) -> Led {
        Led::To(PathBuf::from(path))
    }

    #[test]
    fn a_name_that_is_a_way_or_none_at_all_is_refused() {
        for name in ["", ".", "..", "a/b", "/", "a\0b", &"a".repeat(256)] {
            assert!(!is_a_name(name.as_bytes()), "{name:?}");
        }

        for name in ["a", "...", ".a", "a b", "-rf", "a\nb", &"a".repeat(255)] {
            assert!(is_a_name(name.as_bytes()), "{name:?}");
        }
    }

    #[test]
    fn an_absolute_link_is_read_as_lying_on_the_other_computer() {
        let root = Path::new("/");

        assert_eq!(led_to(b"/etc/passwd", 0, root), to("etc/passwd"));
        assert_eq!(led_to(b"/etc/passwd", 2, root), to("../../etc/passwd"));
        assert_eq!(led_to(b"//etc/./passwd/", 1, root), to("../etc/passwd"));
        assert_eq!(led_to(b"/", 0, root), to("."));
        assert_eq!(led_to(b"/..", 1, root), to(".."));
        assert_eq!(led_to(b"/../../home", 1, root), to("../home"));
    }

    #[test]
    fn an_absolute_link_that_leaves_what_is_mounted_is_refused() {
        let root = Path::new("/srv/shared");

        assert_eq!(led_to(b"/srv/shared/a", 1, root), to("../a"));
        assert_eq!(led_to(b"/srv/other", 1, root), Led::OutOfReach);
        assert_eq!(led_to(b"/etc/passwd", 1, root), Led::OutOfReach);
    }

    #[test]
    fn a_link_that_climbs_out_of_what_is_mounted_is_refused() {
        let root = Path::new("/");

        assert_eq!(led_to(b"../b", 1, root), to("../b"));
        assert_eq!(led_to(b"./../../b", 2, root), to("../../b"));
        assert_eq!(led_to(b"..", 0, root), Led::OutOfReach);
        assert_eq!(led_to(b"../../etc/passwd", 1, root), Led::OutOfReach);
        assert_eq!(led_to(&b"../".repeat(100), 3, root), Led::OutOfReach);
    }

    #[test]
    fn a_link_that_goes_back_up_after_a_name_is_never_handed_on_as_it_is() {
        let root = Path::new("/");

        for target in ["a/..", "s/../../..", "/a/s/../../x", "a/b/../c"] {
            assert_eq!(
                led_to(target.as_bytes(), 3, root),
                Led::ThroughOthers,
                "{target}"
            );
        }
    }

    #[test]
    fn what_a_link_is_handed_on_as_only_ever_climbs_before_it_goes_down() {
        let parts = ["", ".", "..", "a", "b"];
        let root = Path::new("/");

        for number in 0..parts.len().pow(5) {
            let chosen: Vec<&str> = (0..5)
                .map(|place| parts[number / parts.len().pow(place) % parts.len()])
                .collect();

            for target in [chosen.join("/"), format!("/{}", chosen.join("/"))] {
                for depth in 0..3 {
                    let Led::To(led) = led_to(target.as_bytes(), depth, root) else {
                        continue;
                    };
                    let ups = led
                        .components()
                        .take_while(|part| *part == Component::ParentDir)
                        .count();

                    assert!(!led.is_absolute(), "{target} became {led:?}");
                    assert!(ups <= depth, "{target} at {depth} became {led:?}");
                    assert!(
                        led.components()
                            .skip(ups)
                            .all(|part| part != Component::ParentDir),
                        "{target} became {led:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_link_to_nowhere_or_with_a_nought_in_it_is_refused() {
        let root = Path::new("/");

        assert_eq!(led_to(b"", 1, root), Led::OutOfReach);
        assert_eq!(led_to(b"a\0b", 1, root), Led::OutOfReach);
    }
}
