use std::path::{Path, PathBuf};

use vde_config::{Afterwards, Does, Marking, Pictures};
use vde_toolkit::{Element, Setting, widgets::Icon};

use super::shortcuts;
use crate::{
    Message, SettingsApp,
    sheet::{Change, Row, Sheet, field},
};

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    const DELAYS: [(&str, u32); 5] = [
        ("None", 0),
        ("2 s", 2),
        ("3 s", 3),
        ("5 s", 5),
        ("10 s", 10),
    ];

    let keys = sheet.now(|settings| &mut settings.keys);
    let by_key = [
        Does::Picture,
        Does::PictureOfTheScreen,
        Does::PictureOfTheWindow,
    ]
    .into_iter()
    .map(|does| shortcuts::row_of(sheet, &keys, does))
    .collect();
    let taking = vec![
        sheet.switch(
            "Adjust and mark it first",
            "What you drag over stays on the screen, with handles, tools and what to do with it",
            |settings| &mut settings.pictures.is_adjusted,
        ),
        sheet.choice("Wait before", "", &DELAYS, |settings| {
            &mut settings.pictures.delay
        }),
        sheet.switch("With the pointer", "", |settings| {
            &mut settings.pictures.shows_the_pointer
        }),
    ];
    let afterwards = [
        ("Save and copy", Afterwards::SaveAndCopy),
        ("Copy", Afterwards::Copy),
        ("Save", Afterwards::Save),
        ("Open in the editor", Afterwards::Edit),
    ]
    .map(|(name, then)| (name.to_owned(), then))
    .to_vec();
    let then = vec![
        sheet.drops(
            "What happens with it",
            "By Enter, a double click or the large button",
            afterwards,
            |settings| &mut settings.pictures.afterwards,
        ),
        folder(&app.settings.pictures),
        names(sheet),
        own_name(&app.settings.pictures),
        sheet.switch(
            "Tell me about it",
            "A notification that opens it, edits it or shows its folder",
            |settings| &mut settings.pictures.is_told,
        ),
    ];
    let tools = tools_of(&app.settings.pictures.tools());

    sheet.group("Take a picture", by_key);
    sheet.group("While taking", taking);
    sheet.group("Afterwards", then);
    sheet.group("Tools to mark with", tools);
}

fn names(sheet: &mut Sheet) -> Row {
    let names = [
        ("Screen 2026-12-30 14.45.10", Pictures::NAME),
        ("Screenshot_20261230_144510", "Screenshot_%Y%m%d_%H%M%S"),
        ("2026-12-30_14-45-10", "%Y-%m-%d_%H-%M-%S"),
    ]
    .map(|(name, pattern)| (name.to_owned(), pattern.to_owned()))
    .to_vec();

    sheet.drops("Its name", "", names, |settings| {
        &mut settings.pictures.name
    })
}

fn own_name(pictures: &Pictures) -> Row {
    const NAME: &str = "Or a name of your own";
    const ABOUT: &str = "%Y is the year, %m the month, %d the day, %H, %M and %S the time";

    let typed = field(
        "name of a picture",
        &pictures.name,
        Pictures::NAME,
        |name| Change::to(|settings| &mut settings.pictures.name, name).into(),
    );

    Row::of(
        NAME,
        ABOUT,
        Element::setting(NAME, ABOUT, Setting::Typed(typed), None),
    )
}

fn folder(pictures: &Pictures) -> Row {
    const NAME: &str = "Folder";

    let about = pictures.folder.as_deref().map_or_else(
        || "Screenshots, among your pictures".to_owned(),
        |folder| folder.display().to_string(),
    );
    let undo = pictures
        .folder
        .is_some()
        .then(|| Change::to(|settings| &mut settings.pictures.folder, None).into());

    Row::of(
        NAME,
        &about,
        Element::setting(
            NAME,
            &about,
            Setting::Press {
                text: "Choose…".to_owned(),
                means: Some(Message::ChooseAFolderForPictures),
            },
            undo,
        ),
    )
}

pub fn put_into(folder: &Path) -> Change {
    let folder: PathBuf = folder.to_path_buf();

    Change::by(move |settings| settings.pictures.folder = Some(folder.clone()))
}

fn tools_of(shown: &[Marking]) -> Vec<Row> {
    let left_out = Marking::ALL
        .into_iter()
        .filter(|tool| !shown.contains(tool));

    shown
        .iter()
        .copied()
        .chain(left_out)
        .map(|tool| tool_row(tool, shown))
        .collect()
}

fn tool_row(tool: Marking, shown: &[Marking]) -> Row {
    let name = told(tool);
    let at = shown.iter().position(|known| *known == tool);
    let step = |icon, by: isize| {
        let to = at
            .and_then(|at| at.checked_add_signed(by))
            .filter(|to| *to < shown.len());

        Element::icon(
            icon,
            to.zip(at).map(|(to, at)| {
                Change::by(move |settings| {
                    let mut tools = settings.pictures.tools();

                    if at.max(to) < tools.len() {
                        tools.swap(at, to);
                        settings.pictures.tools = tools;
                    }
                })
                .into()
            }),
        )
    };

    let switch = Element::setting(
        name,
        "",
        Setting::Switch {
            is_on: at.is_some(),
            turned: Change::by(move |settings| settings.pictures.turn(tool)).into(),
        },
        None,
    );

    Row::of(
        name,
        "tool to mark with",
        Element::row(vec![
            step(Icon::Up, -1).told("Before the one above"),
            step(Icon::Down, 1).told("After the one below"),
            switch,
        ]),
    )
}

const fn told(tool: Marking) -> &'static str {
    match tool {
        Marking::Pen => "Pen",
        Marking::Highlighter => "Highlighter",
        Marking::Line => "Line",
        Marking::Arrow => "Arrow",
        Marking::Box => "Box",
        Marking::Ellipse => "Ellipse",
        Marking::Text => "Text",
        Marking::Number => "Numbered dot",
        Marking::Pixelate => "Pixelate",
        Marking::Blur => "Blur",
    }
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;

    use super::fill;
    use crate::{SettingsApp, sheet::Sheet};

    #[test]
    fn a_tool_that_was_taken_off_is_still_listed() {
        let mut settings = Settings::default();

        settings.pictures.tools.truncate(2);

        let app = SettingsApp {
            settings: settings.clone(),
            ..SettingsApp::default()
        };
        let mut sheet = Sheet::of(&settings);

        fill(&mut sheet, &app);

        let crate::sheet::Body::Rows(rows) = &sheet.groups.last().unwrap().body else {
            panic!("tools are rows");
        };

        assert_eq!(rows.len(), 10);
        assert!(rows[8].is_about(&["pixelate".to_owned()]));
        assert!(rows[9].is_about(&["blur".to_owned()]));
    }
}
