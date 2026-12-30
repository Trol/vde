use std::fs;

use crate::settings::Keyboard;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub name: String,
    pub layout: String,
    pub variant: String,
}

impl Layout {
    pub fn all() -> Vec<Self> {
        const KNOWN: &str = "/usr/share/X11/xkb/rules/evdev.lst";

        Self::listed_in(&fs::read_to_string(KNOWN).unwrap_or_default())
    }

    pub fn listed_in(text: &str) -> Vec<Self> {
        let mut within = "";
        let mut layouts = Vec::new();

        for line in text.lines() {
            if let Some(name) = line.strip_prefix('!') {
                within = name.trim();
                continue;
            }

            let Some((code, name)) = line.trim().split_once(char::is_whitespace) else {
                continue;
            };
            let name = name.trim();

            match within {
                "layout" => layouts.push(Self {
                    name: name.to_owned(),
                    layout: code.to_owned(),
                    variant: String::new(),
                }),

                "variant" => {
                    if let Some((layout, name)) = name.split_once(": ") {
                        layouts.push(Self {
                            name: name.to_owned(),
                            layout: layout.to_owned(),
                            variant: code.to_owned(),
                        });
                    }
                }

                _ => {}
            }
        }

        layouts.sort_by_cached_key(|layout| layout.name.to_lowercase());
        layouts
    }
}

impl Keyboard {
    pub fn layouts(&self) -> Vec<(String, String)> {
        paired(self.layout.as_deref().unwrap_or_default(), &self.variant)
    }
}

pub fn paired(layouts: &str, variants: &str) -> Vec<(String, String)> {
    let mut variants = variants.split(',');

    layouts
        .split(',')
        .map(|layout| {
            let variant = variants.next().unwrap_or_default();

            (layout.trim().to_owned(), variant.trim().to_owned())
        })
        .filter(|(layout, _)| !layout.is_empty())
        .collect()
}
