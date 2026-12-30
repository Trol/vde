use std::{collections::BTreeMap, error::Error as _};

use vde_config::{
    ADMINISTRATORS_FILE, Administrator, Kind, Offered, PROTOCOLS, Protocol, Settings,
    without_effect,
};
use vde_toolkit::{Element, Setting, Tone};

use crate::{
    Message,
    sheet::{Change, Row, Sheet},
};

const NO_WALL: &str = "A program without a sandbox runs as you. These choices keep honest \
                       programs within bounds; they are no wall against the others.";
const FROM_NOW_ON: &str = "A change to these counts for programs that ask from now on. Those that \
                           have one already keep it.";
const SET_BY_THE_ADMINISTRATOR: &str = "Set by the administrator";
const LIMITED_BY_THE_ADMINISTRATOR: &str = "Limited by the administrator";

#[derive(Debug, PartialEq, Eq)]
struct Choosable {
    chosen: Offered,
    options: Vec<Offered>,
    is_bounded: bool,
}

const fn named(offered: Offered) -> &'static str {
    match offered {
        Offered::Everybody => "Everybody",
        Offered::OutsideSandboxes => "Outside sandboxes",
        Offered::Nobody => "Nobody",
    }
}

fn choosable(
    protocol: &Protocol,
    person: &BTreeMap<String, Offered>,
    administrator: &Administrator,
) -> Choosable {
    let usual = protocol.usually_offered();
    let bound = usual.max(administrator.offered(protocol));
    let said = person.get(protocol.interface).copied().unwrap_or_default();

    Choosable {
        chosen: said.max(bound),
        options: protocol
            .choices()
            .iter()
            .copied()
            .filter(|offered| *offered >= bound)
            .collect(),
        is_bounded: bound > usual,
    }
}

fn saying(protocol: &'static Protocol, offered: Offered) -> Change {
    Change::by(move |settings: &mut Settings| {
        if offered == protocol.usually_offered() {
            settings.protocols.remove(protocol.interface);
        } else {
            settings
                .protocols
                .insert(protocol.interface.to_owned(), offered);
        }
    })
}

fn row(
    protocol: &'static Protocol,
    person: &BTreeMap<String, Offered>,
    administrator: &Administrator,
) -> Row {
    let Choosable {
        chosen,
        options,
        is_bounded,
    } = choosable(protocol, person, administrator);

    let bound_by = match (is_bounded, options.len() > 1) {
        (false, _) => None,
        (true, true) => Some(LIMITED_BY_THE_ADMINISTRATOR),
        (true, false) => Some(SET_BY_THE_ADMINISTRATOR),
    };
    let about = bound_by.map_or_else(
        || protocol.interface.to_owned(),
        |by| format!("{by} \u{b7} {}", protocol.interface),
    );
    let is_said = person.contains_key(protocol.interface) && options.len() > 1;
    let undo = is_said.then(|| saying(protocol, protocol.usually_offered()).into());
    let control = if options.len() > 1 {
        Setting::Choice {
            chosen: options.iter().position(|offered| *offered == chosen),
            options: options
                .iter()
                .map(|&offered| (named(offered).to_owned(), saying(protocol, offered).into()))
                .collect(),
        }
    } else {
        Setting::Told(named(chosen).to_owned())
    };

    let sought = format!("{about} {}", protocol.about);
    let element = Element::setting(protocol.name, about, control, undo).told(protocol.about);

    Row::of(protocol.name, &sought, element)
}

fn rows(kind: Kind, person: &BTreeMap<String, Offered>, administrator: &Administrator) -> Vec<Row> {
    PROTOCOLS
        .iter()
        .filter(|protocol| protocol.kind == kind)
        .map(|protocol| row(protocol, person, administrator))
        .collect()
}

fn told(text: impl Into<String>) -> Element<Message> {
    Element::prose(text, Tone::Faint)
}

pub fn fill(sheet: &mut Sheet, administrator: &Administrator) {
    let person = sheet.now(|settings| &mut settings.protocols);
    let without: Vec<&str> = without_effect(&person)
        .map(|(interface, _)| interface)
        .collect();

    sheet.free("", told(NO_WALL));

    if let Administrator::Unusable(unusable) = administrator {
        let cause = unusable
            .source()
            .map_or_else(String::new, |source| format!(": {source}"));

        sheet.free(
            "",
            told(format!(
                "The file of the administrator, {ADMINISTRATORS_FILE}, cannot be believed, so \
                 every power is kept from programs. {unusable}{cause}"
            )),
        );
    }

    if !without.is_empty() {
        sheet.free(
            "",
            told(format!(
                "Named in your settings file without effect: {}",
                without.join(", ")
            )),
        );
    }

    sheet.group("Powers", rows(Kind::Power, &person, administrator));
    sheet.free("Everything else", told(FROM_NOW_ON));
    sheet.group("", rows(Kind::Harmless, &person, administrator));
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        env, fs,
        os::unix::fs::{MetadataExt, PermissionsExt},
        process,
    };

    use vde_config::{Administrator, Kind, Offered, PROTOCOLS, Protocol, Settings};
    use vde_toolkit::{Element, Setting};

    use super::{Choosable, choosable, fill, saying};
    use crate::{
        Message,
        sheet::{Body, Sheet},
    };

    fn protocol(interface: &str) -> &'static Protocol {
        Protocol::named(interface).unwrap()
    }

    fn ruled(interface: &str, offered: Offered) -> Administrator {
        Administrator::Ruled(BTreeMap::from([(interface.to_owned(), offered)]))
    }

    fn broken() -> Administrator {
        let path = env::temp_dir().join(format!("vde-settings-rules-{}", process::id()));

        fs::write(&path, "[protocols\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        let owner = fs::metadata(&path).unwrap().uid();
        let read = Administrator::read_at(&path, owner);

        fs::remove_file(path).unwrap();
        read
    }

    #[test]
    fn what_may_be_chosen_is_what_the_administrator_leaves() {
        const CLIPBOARD: &str = "ext_data_control_manager_v1";
        const SCALES: &str = "wp_viewporter";

        let nothing = BTreeMap::new();
        let person = BTreeMap::from([(SCALES.to_owned(), Offered::Nobody)]);
        let choose = |interface, person, administrator: &Administrator| {
            choosable(protocol(interface), person, administrator)
        };
        let all = [
            Offered::Everybody,
            Offered::OutsideSandboxes,
            Offered::Nobody,
        ];

        assert_eq!(
            choose(CLIPBOARD, &nothing, &Administrator::Silent),
            Choosable {
                chosen: Offered::OutsideSandboxes,
                options: all[1..].to_vec(),
                is_bounded: false,
            }
        );
        assert_eq!(
            choose(SCALES, &person, &Administrator::Silent),
            Choosable {
                chosen: Offered::Nobody,
                options: all.to_vec(),
                is_bounded: false,
            }
        );
        assert_eq!(
            choose(SCALES, &nothing, &ruled(SCALES, Offered::OutsideSandboxes)),
            Choosable {
                chosen: Offered::OutsideSandboxes,
                options: all[1..].to_vec(),
                is_bounded: true,
            }
        );

        for decided in [ruled(CLIPBOARD, Offered::Nobody), broken()] {
            assert_eq!(
                choose(CLIPBOARD, &nothing, &decided),
                Choosable {
                    chosen: Offered::Nobody,
                    options: vec![Offered::Nobody],
                    is_bounded: true,
                }
            );
        }

        assert_eq!(choose(SCALES, &nothing, &broken()).options, all.to_vec());
    }

    #[test]
    fn what_is_chosen_is_written_and_the_usual_is_left_unwritten() {
        let layers = protocol("zwlr_layer_shell_v1");
        let mut settings = Settings::default();

        saying(layers, Offered::Nobody).make(&mut settings);

        assert_eq!(
            settings.protocols,
            BTreeMap::from([(layers.interface.to_owned(), Offered::Nobody)])
        );

        saying(layers, Offered::OutsideSandboxes).make(&mut settings);

        assert!(settings.protocols.is_empty());
    }

    fn said(sheet: &Sheet) -> String {
        sheet
            .groups
            .iter()
            .filter_map(|group| match &group.body {
                Body::Free(element) => match element.as_ref() {
                    Element::Prose(text) => Some(text.text.as_str()),
                    _ => None,
                },
                Body::Rows(_) => None,
            })
            .collect()
    }

    fn control_of<'a>(sheet: &'a Sheet, interface: &str) -> &'a Setting<Message> {
        let sought = [interface.to_owned()];

        sheet
            .groups
            .iter()
            .find_map(|group| match &group.body {
                Body::Rows(rows) => rows.iter().find(|row| row.is_about(&sought)),
                Body::Free(_) => None,
            })
            .and_then(|row| match &row.element {
                Element::Told(_, inner) => match inner.as_ref() {
                    Element::Setting { control, .. } => Some(control),
                    _ => None,
                },
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn the_page_says_what_it_cannot_do_and_shows_what_the_administrator_decided() {
        const NO_WALL: &str = "A program without a sandbox runs as you.";
        const FROM_NOW_ON: &str = "programs that ask from now on";
        const NOT_BELIEVED: &str = "cannot be believed, so every power is kept from programs";
        const LAYERS: &str = "zwlr_layer_shell_v1";

        let mut settings = Settings::default();

        settings
            .protocols
            .insert("zwp_of_no_kind_v1".to_owned(), Offered::Nobody);

        let mut decided = Sheet::of(&settings);
        let mut mistrusted = Sheet::of(&Settings::default());

        fill(&mut decided, &ruled(LAYERS, Offered::Nobody));
        fill(&mut mistrusted, &broken());

        assert!(said(&decided).contains(NO_WALL));
        assert!(said(&decided).contains(FROM_NOW_ON));
        assert!(said(&decided).contains("without effect: zwp_of_no_kind_v1"));
        assert!(!said(&decided).contains(NOT_BELIEVED));
        assert!(said(&mistrusted).contains(NOT_BELIEVED));

        assert!(matches!(
            control_of(&decided, LAYERS),
            Setting::Told(chosen) if chosen == "Nobody"
        ));
        assert!(matches!(
            control_of(&decided, "ext_data_control_manager_v1"),
            Setting::Choice { options, chosen: Some(0) } if options.len() == 2
        ));
    }

    #[test]
    fn powers_come_first_and_what_cannot_be_done_without_is_not_listed() {
        let mut sheet = Sheet::of(&Settings::default());

        fill(&mut sheet, &Administrator::Silent);

        let listed: Vec<_> = sheet
            .groups
            .iter()
            .filter_map(|group| match &group.body {
                Body::Rows(rows) => Some(rows),
                Body::Free(_) => None,
            })
            .collect();
        let [powers, others] = listed.as_slice() else {
            panic!("{} groups of rows", listed.len());
        };

        for wanted in &PROTOCOLS {
            let interface = [wanted.interface.to_owned()];
            let is_in = |rows: &[super::Row]| rows.iter().any(|row| row.is_about(&interface));

            assert_eq!(is_in(powers), wanted.kind == Kind::Power, "{}", wanted.name);
            assert_eq!(
                is_in(others),
                wanted.kind == Kind::Harmless,
                "{}",
                wanted.name
            );
        }
    }
}
