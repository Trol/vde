use vde_config::{Corner, Notifiers};
use vde_toolkit::{Element, Setting};

use crate::{
    SettingsApp,
    sheet::{Change, Reach, Row, Sheet},
};

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    const CORNERS: [(&str, Corner); 6] = [
        ("Top left", Corner::TopLeft),
        ("Top", Corner::Top),
        ("Top right", Corner::TopRight),
        ("Bottom left", Corner::BottomLeft),
        ("Bottom", Corner::Bottom),
        ("Bottom right", Corner::BottomRight),
    ];

    let corners = CORNERS
        .into_iter()
        .map(|(name, corner)| (name.to_owned(), corner))
        .collect();
    let rows = vec![
        sheet.switch(
            "Do not disturb",
            "Only urgent ones are shown, the others wait in the panel",
            |settings| &mut settings.notifications.is_quiet,
        ),
        sheet.drops("Place", "", corners, |settings| {
            &mut settings.notifications.corner
        }),
        sheet.number(
            "At once",
            "How many are shown before the others wait",
            Reach {
                least: 1,
                most: 20,
                step: 1.0,
                unit: "",
            },
            |settings| &mut settings.notifications.at_most,
        ),
        sheet.number(
            "Stay for",
            "Unless the program says how long",
            Reach {
                least: 0,
                most: 60,
                step: 1.0,
                unit: "s",
            },
            |settings| &mut settings.notifications.seconds,
        ),
    ];
    let programs = programs_of(&app.notifiers, &app.settings.notifications.silenced);
    let by_program = if programs.is_empty() {
        vec![Row::of(
            "No program has sent a notification yet",
            "Programs appear here once they do",
            Element::setting(
                "No program has sent a notification yet",
                "Programs appear here once they do",
                Setting::Told(String::new()),
                None,
            ),
        )]
    } else {
        programs
            .into_iter()
            .map(|program| row_of(program, app))
            .collect()
    };

    sheet.group("", rows);
    sheet.group("Programs", by_program);
}

fn programs_of(notifiers: &Notifiers, silenced: &[String]) -> Vec<String> {
    let mut programs = notifiers.clone();

    for program in silenced {
        programs.add(program);
    }

    programs.all().to_vec()
}

fn row_of(program: String, app: &SettingsApp) -> Row {
    let is_silenced = app.settings.notifications.is_silenced(&program);
    let about = if is_silenced {
        "Only urgent ones are shown, the others wait in the panel"
    } else {
        ""
    };
    let turned = {
        let program = program.clone();

        Change::by(move |settings| {
            settings.notifications.silence(&program, !is_silenced);
        })
    };
    let undo = is_silenced.then(|| {
        let program = program.clone();

        Change::by(move |settings| {
            settings.notifications.silence(&program, false);
        })
        .into()
    });

    Row::of(
        &program,
        about,
        app.faces.beside(
            app.shortcuts.program_called(&program),
            Element::setting(
                &program,
                about,
                Setting::Switch {
                    is_on: !is_silenced,
                    turned: turned.into(),
                },
                undo,
            ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use vde_config::{Notifiers, Settings};
    use vde_toolkit::{Element, Setting};

    use super::{fill, programs_of};
    use crate::{Message, SettingsApp, sheet::Body};

    #[test]
    fn known_and_silenced_programs_are_listed_together_and_searchable() {
        let mut notifiers = Notifiers::default();
        let mut settings = Settings::default();

        notifiers.add("Mail");
        notifiers.add("Chat");
        settings.notifications.silence("chat", true);
        settings.notifications.silence("Calendar", true);

        assert_eq!(
            programs_of(&notifiers, &settings.notifications.silenced),
            ["Calendar", "Chat", "Mail"]
        );

        let app = SettingsApp {
            notifiers,
            settings: settings.clone(),
            ..SettingsApp::default()
        };
        let mut sheet = crate::sheet::Sheet::of(&settings);

        fill(&mut sheet, &app);

        let programs = match &sheet.groups[1].body {
            Body::Rows(rows) => rows,
            Body::Free(_) => panic!("program switches must be searchable rows"),
        };

        assert_eq!(sheet.groups[1].name, "Programs");
        assert_eq!(programs.len(), 3);
        assert!(
            programs
                .iter()
                .any(|row| row.is_about(&["mail".to_owned()]))
        );
        assert!(
            programs
                .iter()
                .any(|row| row.is_about(&["calendar".to_owned()]))
        );

        for row in programs {
            let Element::Several(_, parts) = &row.element else {
                panic!("each program row must begin with its icon");
            };
            let Some(Element::Setting {
                name,
                control: Setting::Switch { is_on, turned },
                ..
            }) = parts.last()
            else {
                panic!("each program row must hold a switch");
            };
            let Message::Change(change) = turned else {
                panic!("switching a program must change the settings");
            };

            if name == "Mail" {
                assert!(*is_on);

                change.make(&mut settings);

                assert!(settings.notifications.is_silenced("Mail"));
            } else if name == "Chat" {
                assert!(!*is_on);

                change.make(&mut settings);

                assert!(!settings.notifications.is_silenced("Chat"));
            }
        }
    }
}
