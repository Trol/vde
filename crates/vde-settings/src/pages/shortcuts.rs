use vde_config::Does;

use crate::sheet::{Change, Row, Sheet};

const GROUPS: [&str; 3] = ["Windows", "Desktops", "Programs"];

pub fn fill(sheet: &mut Sheet) {
    let keys = sheet.now(|settings| &mut settings.keys);

    for group in GROUPS {
        let rows: Vec<Row> = Does::ALL
            .into_iter()
            .filter(|does| told(*does).0 == group)
            .map(|does| {
                let changed = move |chords| {
                    Change::by(move |settings| {
                        settings.keys.change(does, Vec::clone(&chords));
                    })
                };
                let undo = keys
                    .unless_usual(does)
                    .map(|_| changed(does.usual()).into());

                sheet.chords(told(does).1, keys.of(does), undo, move |chord| {
                    changed(chord.into_iter().collect()).into()
                })
            })
            .collect();

        sheet.group(group, rows);
    }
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
