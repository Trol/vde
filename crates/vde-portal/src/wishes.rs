use std::collections::BTreeMap;

use vde_config::Settings;
use vde_theme::Appearance;
use zbus::Variant;

use crate::looks;

pub const APPEARANCE: &str = "org.freedesktop.appearance";
pub const INTERFACE: &str = "org.gnome.desktop.interface";
pub const OF_WINDOWS: &str = "org.gnome.desktop.wm.preferences";

#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Number(u32),
    Truth(bool),
    Length(i32),
    Share(f64),
    Text(String),
    Colour((f64, f64, f64)),
}

pub type Wishes = BTreeMap<&'static str, BTreeMap<&'static str, Wish>>;

impl Wish {
    pub fn variant(&self) -> Variant<'static> {
        match self {
            Self::Number(number) => Variant::from(*number),
            Self::Truth(truth) => Variant::from(*truth),
            Self::Length(length) => Variant::from(*length),
            Self::Share(share) => Variant::from(*share),
            Self::Text(text) => Variant::from(text.clone()),
            Self::Colour(colour) => Variant::from(*colour),
        }
    }
}

pub fn of(settings: &Settings) -> Wishes {
    const PREFERS_DARK: u32 = 1;
    const PREFERS_LIGHT: u32 = 2;
    const USUAL_FONT: &str = "Sans";
    const USUAL_FIXED_FONT: &str = "Monospace";
    const POINTS: u32 = 11;
    const USUAL_POINTER: i32 = 24;

    let is_dark = settings.appearance == Appearance::Dark;
    let accent = settings.theme().accent;
    let part = |part: u8| f64::from(part) / f64::from(u8::MAX);
    let text = |text: &str| Wish::Text(text.to_owned());
    let font = |font: Option<&String>, usual: &str| {
        Wish::Text(format!("{} {POINTS}", font.map_or(usual, String::as_str)))
    };

    let mut interface = BTreeMap::from([
        (
            "color-scheme",
            text(if is_dark {
                "prefer-dark"
            } else {
                "prefer-light"
            }),
        ),
        ("gtk-theme", Wish::Text(looks::theme_for_gtk(settings))),
        ("font-name", font(settings.text.font.as_ref(), USUAL_FONT)),
        (
            "monospace-font-name",
            font(settings.text.fixed_font.as_ref(), USUAL_FIXED_FONT),
        ),
        ("enable-animations", Wish::Truth(settings.motion.is_on)),
        ("text-scaling-factor", Wish::Share(settings.text.share())),
        (
            "cursor-size",
            Wish::Length(
                settings
                    .pointer
                    .size
                    .and_then(|size| i32::try_from(size).ok())
                    .unwrap_or(USUAL_POINTER),
            ),
        ),
    ]);
    let themes = [
        ("icon-theme", settings.icons.theme.clone()),
        ("cursor-theme", Some(settings.pointer.worn())),
    ];

    interface.extend(
        themes
            .into_iter()
            .filter_map(|(key, theme)| Some((key, Wish::Text(theme?)))),
    );

    BTreeMap::from([
        (
            APPEARANCE,
            BTreeMap::from([
                (
                    "color-scheme",
                    Wish::Number(if is_dark { PREFERS_DARK } else { PREFERS_LIGHT }),
                ),
                (
                    "accent-color",
                    Wish::Colour((part(accent.red), part(accent.green), part(accent.blue))),
                ),
                ("contrast", Wish::Number(0)),
                (
                    "reduced-motion",
                    Wish::Number(u32::from(!settings.motion.is_on)),
                ),
            ]),
        ),
        (INTERFACE, interface),
        (
            OF_WINDOWS,
            BTreeMap::from([(
                "button-layout",
                text(if settings.windows.shows_icons {
                    "icon:minimize,maximize,close"
                } else {
                    ":minimize,maximize,close"
                }),
            )]),
        ),
    ])
}

pub fn is_asked_for(namespace: &str, asked: &[String]) -> bool {
    asked.is_empty()
        || asked.iter().any(|asked| {
            asked.is_empty()
                || asked == namespace
                || asked
                    .strip_suffix(".*")
                    .is_some_and(|family| namespace.starts_with(family))
        })
}

pub fn changed(before: &Wishes, after: &Wishes) -> Vec<(&'static str, &'static str, Wish)> {
    after
        .iter()
        .flat_map(|(namespace, wishes)| {
            wishes
                .iter()
                .map(move |(key, wish)| (*namespace, *key, wish.clone()))
        })
        .filter(|(namespace, key, wish)| {
            before.get(namespace).and_then(|wishes| wishes.get(key)) != Some(wish)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;
    use vde_theme::Appearance;

    use super::{APPEARANCE, Wish, changed, is_asked_for, of};

    #[test]
    fn a_change_of_the_look_tells_only_what_changed_with_it() {
        let dark = of(&Settings::default());
        let light = of(&Settings {
            appearance: Appearance::Light,
            ..Settings::default()
        });

        let told = changed(&dark, &light);

        assert_eq!(told.len(), 4);
        assert!(told.contains(&(APPEARANCE, "color-scheme", Wish::Number(2))));
        assert!(changed(&dark, &dark).is_empty());
    }

    #[test]
    fn a_family_of_names_is_asked_for_by_its_beginning() {
        let asked = |asked: &[&str]| {
            let asked: Vec<String> = asked.iter().map(|asked| (*asked).to_owned()).collect();

            is_asked_for(APPEARANCE, &asked)
        };

        assert!(asked(&[]));
        assert!(asked(&[""]));
        assert!(asked(&["org.freedesktop.*"]));
        assert!(asked(&["org.kde", APPEARANCE]));
        assert!(!asked(&["org.gnome.*"]));
        assert!(!asked(&["org.freedesktop"]));
    }
}
