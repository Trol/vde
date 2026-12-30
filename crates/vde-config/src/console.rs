use std::{fs, path::Path};

use crate::layouts::paired;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Console {
    pub layout: Option<String>,
    pub variant: String,
    pub options: String,
}

impl Console {
    pub fn here() -> Self {
        fs::read_to_string(Path::new("/etc/vconsole.conf"))
            .map(|text| Self::told_by(&text))
            .unwrap_or_default()
    }

    pub fn layouts(&self) -> Vec<(String, String)> {
        paired(self.layout.as_deref().unwrap_or_default(), &self.variant)
    }

    fn told_by(text: &str) -> Self {
        let said = |key: &str| {
            text.lines()
                .filter_map(|line| line.trim().split_once('='))
                .find(|(name, _)| name.trim() == key)
                .map(|(_, value)| value.trim().trim_matches(['"', '\'']).to_owned())
                .filter(|value| !value.is_empty())
        };

        if let Some(layout) = said("XKBLAYOUT") {
            return Self {
                layout: Some(layout),
                variant: said("XKBVARIANT").unwrap_or_default(),
                options: said("XKBOPTIONS").unwrap_or_default(),
            };
        }

        said("KEYMAP").map_or_else(Self::default, |keymap| {
            let (layout, variant) = as_xkb_calls(&keymap);

            Self {
                layout: Some(layout),
                variant,
                options: String::new(),
            }
        })
    }
}

fn as_xkb_calls(keymap: &str) -> (String, String) {
    const OTHERWISE_CALLED: [(&str, &str, &str); 12] = [
        ("uk", "gb", ""),
        ("la", "latam", ""),
        ("sg", "ch", ""),
        ("fr_CH", "ch", "fr"),
        ("de_CH", "ch", ""),
        ("cf", "ca", ""),
        ("trq", "tr", ""),
        ("trf", "tr", "f"),
        ("jp106", "jp", ""),
        ("croat", "hr", ""),
        ("dvorak", "us", "dvorak"),
        ("colemak", "us", "colemak"),
    ];

    let (name, kind) = keymap.split_once('-').unwrap_or((keymap, ""));

    if let Some((_, layout, variant)) = OTHERWISE_CALLED.iter().find(|(known, ..)| *known == name) {
        return ((*layout).to_owned(), (*variant).to_owned());
    }

    let variant = if kind.ends_with("nodeadkeys") {
        "nodeadkeys"
    } else {
        ""
    };

    (
        name.trim_end_matches(|letter: char| letter.is_ascii_digit())
            .to_owned(),
        variant.to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::Console;

    fn read(text: &str) -> (Option<String>, String) {
        let console = Console::told_by(text);

        (console.layout, console.variant)
    }

    #[test]
    fn the_layout_is_that_of_the_console_unless_it_names_another() {
        let named = |layout: &str, variant: &str| (Some(layout.to_owned()), variant.to_owned());

        assert_eq!(read(""), (None, String::new()));
        assert_eq!(read("FONT=ter-v16n\n"), (None, String::new()));
        assert_eq!(read("KEYMAP=it\n"), named("it", ""));
        assert_eq!(read("KEYMAP=\"it2\""), named("it", ""));
        assert_eq!(
            read("KEYMAP=de-latin1-nodeadkeys"),
            named("de", "nodeadkeys")
        );
        assert_eq!(read("KEYMAP=uk"), named("gb", ""));
        assert_eq!(read("KEYMAP=dvorak-programmer"), named("us", "dvorak"));
        assert_eq!(
            read("KEYMAP=us\nXKBLAYOUT=us,ru\nXKBVARIANT=intl,"),
            named("us,ru", "intl,")
        );
    }
}
