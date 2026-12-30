use vde_config::{Bindings, Does};
use vde_toolkit::widgets::{Control, Field, Said};

pub const GROUPS: [&str; 3] = ["Windows", "Desktops", "Programs"];
pub const SECTION: usize = 7;

pub fn fields(keys: &Bindings) -> impl Iterator<Item = Field> {
    Does::ALL.into_iter().map(|does| {
        let (group, name) = told(does);

        Field {
            section: SECTION,
            group,
            ..Field::new(
                &key_of(does),
                name,
                "",
                Control::Chords(keys.of(does)),
                &Control::Chords(does.usual()),
            )
        }
    })
}

pub fn is_changed(keys: &mut Bindings, key: &str, said: &Said) -> bool {
    let Some(does) = Does::ALL.into_iter().find(|does| key_of(*does) == key) else {
        return false;
    };
    let chords = match said {
        Said::Text(chord) => chord.parse().into_iter().collect(),
        Said::Several(chords) => chords
            .iter()
            .filter_map(|chord| chord.parse().ok())
            .collect(),
        _ => does.usual(),
    };

    keys.change(does, chords);
    true
}

fn key_of(does: Does) -> String {
    format!("keys.{does:?}")
}

const fn told(does: Does) -> (&'static str, &'static str) {
    let [windows, desktops, programs] = GROUPS;

    match does {
        Does::Close => (windows, "Close"),
        Does::Minimize => (windows, "Minimize"),
        Does::Maximize => (windows, "Maximize, or as it was"),
        Does::FillTheScreen => (windows, "Fill the whole screen, or as it was"),
        Does::StayOnTop => (windows, "Stay on top, or no longer"),
        Does::StepLeft => (windows, "To the left half"),
        Does::StepRight => (windows, "To the right half"),
        Does::StepUp => (windows, "Larger, or to the upper quarter"),
        Does::StepDown => (windows, "Smaller, or to the lower quarter"),
        Does::SendLeft => (windows, "To the screen on the left"),
        Does::SendRight => (windows, "To the screen on the right"),
        Does::SendUp => (windows, "To the screen above"),
        Does::SendDown => (windows, "To the screen below"),
        Does::DesktopBefore => (desktops, "The one before"),
        Does::DesktopAfter => (desktops, "The next one"),
        Does::TakeToTheDesktopBefore => (desktops, "The one before, with the window"),
        Does::TakeToTheDesktopAfter => (desktops, "The next one, with the window"),
        Does::ShowAllWindows => (desktops, "Show all windows at once, or not"),
        Does::ShowTheDesktop => (desktops, "Put all windows away, or back"),
        Does::Search => (programs, "Search"),
        Does::Clipboard => (programs, "What was copied"),
        Does::Lock => (programs, "Lock"),
        Does::Files => (programs, "Files"),
        Does::Settings => (programs, "Settings"),
        Does::Terminal => (programs, "Terminal"),
    }
}

#[cfg(test)]
mod tests {
    use vde_config::{Bindings, Does};
    use vde_toolkit::widgets::Said;

    use super::{fields, is_changed, key_of};

    #[test]
    fn a_new_key_is_taken_and_none_leaves_it_without() {
        let mut keys = Bindings::default();
        let close = key_of(Does::Close);

        assert!(is_changed(
            &mut keys,
            &close,
            &Said::Text("super+q".to_owned())
        ));
        assert_eq!(keys.of(Does::Close)[0].to_string(), "super+q");
        assert!(fields(&keys).next().unwrap().is_a_change);

        is_changed(&mut keys, &close, &Said::Several(Vec::new()));
        assert!(keys.of(Does::Close).is_empty());

        is_changed(&mut keys, &close, &Said::AsMade);
        assert_eq!(keys, Bindings::default());
        assert!(!is_changed(&mut keys, "panel.edge", &Said::AsMade));
    }
}
