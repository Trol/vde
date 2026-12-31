use std::borrow::Cow;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reads {
    #[default]
    Within,
    Exactly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kinds {
    #[default]
    All,
    Main,
    Dialogs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpensAs {
    Normal,
    Maximized,
    FullScreen,
    Minimized,
    LeftHalf,
    RightHalf,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpensAt {
    TheMiddle,
    ThePointer,
    WhereItWas,
    #[serde(untagged)]
    Place {
        x: i32,
        y: i32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Large {
    pub width: u16,
    pub height: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OnDesktop {
    All,
    #[serde(untagged)]
    One(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Bar {
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Allowed {
    Always,
    Never,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Ruled {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens_as: Option<OpensAs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens_at: Option<OpensAt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<Large>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop: Option<OnDesktop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub takes_the_keyboard: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stays_on_top: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_the_taskbar: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_the_switcher: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_bar: Option<Bar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity_unused: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comes_forward: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gets_all_keys: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keeps_awake: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_from_captures: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_refresh: Option<Allowed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tearing: Option<Allowed>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Rule {
    #[serde(rename = "on", skip_serializing_if = "is_true")]
    pub is_on: bool,
    pub program: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "is_usual")]
    pub title_reads: Reads,
    #[serde(skip_serializing_if = "is_usual")]
    pub windows: Kinds,
    #[serde(flatten)]
    pub ruled: Ruled,
}

#[derive(Clone, Copy, Debug)]
pub struct Meets<'a> {
    pub program: &'a str,
    pub title: &'a str,
    pub is_a_dialog: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            is_on: true,
            program: String::new(),
            title: String::new(),
            title_reads: Reads::default(),
            windows: Kinds::default(),
            ruled: Ruled::default(),
        }
    }
}

impl Ruled {
    pub const LEAST_OPACITY: u8 = 30;

    pub fn of(rules: &[Rule], window: Meets<'_>) -> Self {
        rules
            .iter()
            .filter(|rule| rule.is_for(window))
            .fold(Self::default(), |ruled, rule| {
                ruled.and_then(rule.ruled.clone())
            })
    }

    #[must_use]
    pub fn and_then(self, later: Self) -> Self {
        Self {
            opens_as: later.opens_as.or(self.opens_as),
            opens_at: later.opens_at.or(self.opens_at),
            size: later.size.or(self.size),
            screen: later.screen.or(self.screen),
            desktop: later.desktop.or(self.desktop),
            takes_the_keyboard: later.takes_the_keyboard.or(self.takes_the_keyboard),
            stays_on_top: later.stays_on_top.or(self.stays_on_top),
            in_the_taskbar: later.in_the_taskbar.or(self.in_the_taskbar),
            in_the_switcher: later.in_the_switcher.or(self.in_the_switcher),
            title_bar: later.title_bar.or(self.title_bar),
            opacity: later.opacity.or(self.opacity),
            opacity_unused: later.opacity_unused.or(self.opacity_unused),
            animated: later.animated.or(self.animated),
            comes_forward: later.comes_forward.or(self.comes_forward),
            gets_all_keys: later.gets_all_keys.or(self.gets_all_keys),
            keeps_awake: later.keeps_awake.or(self.keeps_awake),
            hidden_from_captures: later.hidden_from_captures.or(self.hidden_from_captures),
            variable_refresh: later.variable_refresh.or(self.variable_refresh),
            tearing: later.tearing.or(self.tearing),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_seen_through(&self, is_used: bool) -> f32 {
        let opacity = if is_used {
            self.opacity
        } else {
            self.opacity_unused.or(self.opacity)
        };

        opacity.map_or(1.0, |opacity| {
            f32::from(opacity.clamp(Self::LEAST_OPACITY, 100)) / 100.0
        })
    }
}

impl Rule {
    pub fn keeping_from_captures(
        rules: &[Self],
        (program, title): (&str, &str),
        is_kept: bool,
    ) -> Option<Vec<Self>> {
        let meets = [false, true].map(|is_a_dialog| Meets {
            program,
            title,
            is_a_dialog,
        });
        let is_in_force = |rule: &Self| meets.iter().any(|window| rule.is_for(*window));
        let is_of_all = |rule: &Self| rule.title.is_empty() && rule.windows == Kinds::All;
        let decides = rules
            .iter()
            .rfind(|rule| is_in_force(rule) && rule.ruled.hidden_from_captures.is_some());

        if decides.is_some_and(|rule| !is_of_all(rule)) {
            return None;
        }

        let mut changed = rules.to_vec();

        if is_kept {
            let known = changed
                .iter()
                .rposition(|rule| is_in_force(rule) && is_of_all(rule));
            let place = known.unwrap_or_else(|| {
                changed.push(Self {
                    program: program.to_owned(),
                    ..Self::default()
                });
                changed.len() - 1
            });

            changed[place].ruled.hidden_from_captures = Some(true);
        } else {
            changed.retain_mut(|rule| {
                let is_meant = is_in_force(rule)
                    && is_of_all(rule)
                    && rule
                        .ruled
                        .hidden_from_captures
                        .take_if(|is_on| *is_on)
                        .is_some();

                !is_meant || !rule.ruled.is_empty()
            });
        }

        meets
            .iter()
            .all(|window| {
                (Ruled::of(&changed, *window).hidden_from_captures == Some(true)) == is_kept
            })
            .then_some(changed)
    }

    pub fn is_of_program(&self, program: &str) -> bool {
        is_the_same(&self.program, program)
    }

    pub fn is_for(&self, window: Meets<'_>) -> bool {
        let is_of_the_kind = match self.windows {
            Kinds::All => true,
            Kinds::Main => !window.is_a_dialog,
            Kinds::Dialogs => window.is_a_dialog,
        };

        self.is_on
            && is_of_the_kind
            && self.is_of_program(window.program)
            && self.is_for_the_title(window.title)
    }

    fn is_for_the_title(&self, title: &str) -> bool {
        if self.title.is_empty() {
            return true;
        }

        let (wanted, title) = (self.title.to_lowercase(), title.to_lowercase());

        match self.title_reads {
            Reads::Within => title.contains(&wanted),
            Reads::Exactly => title == wanted,
        }
    }
}

fn is_the_same(program: &str, other: &str) -> bool {
    let plain = |name: &str| -> Cow<'_, str> {
        let name = name.strip_suffix(".desktop").unwrap_or(name).to_owned();

        Cow::Owned(name.to_lowercase())
    };

    !program.is_empty() && plain(program) == plain(other)
}

const fn is_true(value: &bool) -> bool {
    *value
}

fn is_usual<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[cfg(test)]
mod tests {
    use toml_edit::ser::to_document;

    use super::{Allowed, Kinds, Meets, OnDesktop, OpensAs, OpensAt, Reads, Rule, Ruled};

    fn window<'a>(program: &'a str, title: &'a str) -> Meets<'a> {
        Meets {
            program,
            title,
            is_a_dialog: false,
        }
    }

    #[test]
    fn a_rule_is_for_its_program_its_title_and_its_kind_of_window() {
        let rule = Rule {
            program: "org.mozilla.Firefox".to_owned(),
            title: "picture".to_owned(),
            ..Rule::default()
        };

        assert!(rule.is_for(window("org.mozilla.firefox", "Picture-in-Picture")));
        assert!(!rule.is_for(window("org.mozilla.firefox", "News")));
        assert!(!rule.is_for(window("org.kde.konsole", "Picture")));

        let exactly = Rule {
            title_reads: Reads::Exactly,
            ..rule.clone()
        };

        assert!(!exactly.is_for(window("org.mozilla.firefox", "Picture-in-Picture")));
        assert!(exactly.is_for(window("org.mozilla.firefox.desktop", "PICTURE")));

        let dialogs = Rule {
            windows: Kinds::Dialogs,
            ..rule.clone()
        };

        assert!(!dialogs.is_for(window("org.mozilla.firefox", "Picture")));
        assert!(dialogs.is_for(Meets {
            is_a_dialog: true,
            ..window("org.mozilla.firefox", "Picture")
        }));

        let off = Rule {
            is_on: false,
            ..rule
        };

        assert!(!off.is_for(window("org.mozilla.firefox", "Picture")));
        assert!(!Rule::default().is_for(window("", "")));
    }

    #[test]
    fn a_later_rule_has_the_last_word_on_what_it_says_and_leaves_the_rest() {
        let rule = |ruled: Ruled| Rule {
            program: "mpv".to_owned(),
            ruled,
            ..Rule::default()
        };
        let rules = [
            rule(Ruled {
                opens_as: Some(OpensAs::Maximized),
                stays_on_top: Some(true),
                ..Ruled::default()
            }),
            rule(Ruled {
                opens_as: Some(OpensAs::LeftHalf),
                ..Ruled::default()
            }),
        ];

        assert_eq!(
            Ruled::of(&rules, window("mpv", "")),
            Ruled {
                opens_as: Some(OpensAs::LeftHalf),
                stays_on_top: Some(true),
                ..Ruled::default()
            }
        );
        assert!(Ruled::of(&rules, window("vlc", "")).is_empty());
    }

    #[test]
    fn rules_are_written_in_plain_words_and_read_again() {
        let written = "program = \"spotify\"\nopens-as = \"maximized\"\nopens-at = \"the-middle\"\n\
                       desktop = 3\ntakes-the-keyboard = false\nvariable-refresh = \"never\"\n";
        let rule: Rule = toml::from_str(written).unwrap();

        assert_eq!(rule.ruled.opens_at, Some(OpensAt::TheMiddle));
        assert_eq!(rule.ruled.desktop, Some(OnDesktop::One(3)));
        assert_eq!(rule.ruled.variable_refresh, Some(Allowed::Never));
        assert_eq!(to_document(&rule).unwrap().to_string(), written);

        let placed = "program = \"a\"\ndesktop = \"all\"\n\n[opens-at]\nx = 20\ny = 40\n";
        let rule: Rule = toml::from_str(placed).unwrap();

        assert_eq!(rule.ruled.opens_at, Some(OpensAt::Place { x: 20, y: 40 }));
        assert_eq!(rule.ruled.desktop, Some(OnDesktop::All));
        assert_eq!(
            toml::from_str::<Rule>(&to_document(&rule).unwrap().to_string()),
            Ok(rule)
        );
    }

    #[test]
    fn no_window_is_made_so_clear_that_it_cannot_be_found() {
        let ruled = Ruled {
            opacity: Some(3),
            opacity_unused: Some(50),
            ..Ruled::default()
        };

        assert_eq!(ruled.is_seen_through(true), 0.3);
        assert_eq!(ruled.is_seen_through(false), 0.5);
        assert_eq!(Ruled::default().is_seen_through(false), 1.0);
    }

    fn kept(program: &str) -> Rule {
        Rule {
            program: program.to_owned(),
            ruled: Ruled {
                hidden_from_captures: Some(true),
                ..Ruled::default()
            },
            ..Rule::default()
        }
    }

    #[test]
    fn a_program_is_kept_from_captures_and_let_go_without_a_trace() {
        let news = ("org.mozilla.firefox", "News");
        let on = Rule::keeping_from_captures(&[], news, true).unwrap();

        assert_eq!(on, [kept("org.mozilla.firefox")]);
        assert_eq!(Rule::keeping_from_captures(&on, news, false), Some(vec![]));
        assert_eq!(Rule::keeping_from_captures(&on, news, true), Some(on));
    }

    #[test]
    fn keeping_a_program_from_captures_leaves_all_else_its_rules_say() {
        let on_top = Rule {
            program: "org.mozilla.Firefox.desktop".to_owned(),
            ruled: Ruled {
                stays_on_top: Some(true),
                ..Ruled::default()
            },
            ..Rule::default()
        };
        let films = Rule {
            title: "picture".to_owned(),
            ..on_top.clone()
        };
        let off = Rule {
            is_on: false,
            ..kept("org.mozilla.firefox")
        };

        let rules = [on_top, films, off, kept("mpv")];
        let news = ("org.mozilla.firefox", "News");

        let on = Rule::keeping_from_captures(&rules, news, true).unwrap();

        assert_eq!(on[0].ruled.stays_on_top, Some(true));
        assert_eq!(on[0].ruled.hidden_from_captures, Some(true));
        assert_eq!(on[1..], rules[1..]);
        assert_eq!(
            Rule::keeping_from_captures(&on, news, false).unwrap(),
            rules
        );
    }

    #[test]
    fn what_a_narrower_rule_says_of_captures_is_not_overruled() {
        let narrow = |title: &str, windows, is_kept| Rule {
            title: title.to_owned(),
            windows,
            ruled: Ruled {
                hidden_from_captures: Some(is_kept),
                ..Ruled::default()
            },
            ..kept("org.mozilla.firefox")
        };
        let bank = ("org.mozilla.firefox", "My bank");

        for (rule, is_kept) in [
            (narrow("bank", Kinds::All, true), false),
            (narrow("bank", Kinds::All, false), true),
            (narrow("", Kinds::Dialogs, true), false),
        ] {
            let rules = [kept("org.mozilla.firefox"), rule];

            assert_eq!(Rule::keeping_from_captures(&rules, bank, is_kept), None);
        }

        let elsewhere = [narrow("bank", Kinds::All, false)];
        let news = ("org.mozilla.firefox", "News");

        let on = Rule::keeping_from_captures(&elsewhere, news, true).unwrap();

        assert_eq!(on[1], kept("org.mozilla.firefox"));
    }
}
