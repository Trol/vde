use vde_config::{Painted, Settings};
use vde_core::Rgb;
use vde_theme::Accent;
use vde_toolkit::{Drops, Element, Setting};

use crate::{
    SettingsApp,
    sheet::{Change, Row, Sheet},
    words,
};

pub const OWN: &str = "own colour";

pub fn rows(sheet: &mut Sheet, app: &SettingsApp) -> Vec<Row> {
    let name = words::accent_colour();
    let taken_name = words::accent_from_wallpaper();
    let follows = words::accent_from_wallpaper_about();
    let ones_own = words::accent_ones_own();

    let accent = sheet.now(|settings| &mut settings.accent);
    let appearance = app.settings.appearance;
    let options = Accent::READY
        .iter()
        .map(|(_, ready)| (ready.seen_in(appearance, None), to(*ready).into()))
        .collect();
    let chosen = Accent::READY.iter().position(|(_, ready)| *ready == accent);

    let about = accent.name();
    let undo = (accent != Accent::default()).then(|| to(Accent::default()).into());
    let is_taken = accent == Accent::Wallpaper;
    let of_the_wallpaper = app.walls.accent(&app.settings.wallpaper);

    let taken = if is_taken {
        to(Accent::default())
    } else {
        Change::by(move |settings| {
            settings.accent = Accent::Wallpaper;
            settings.wallpaper.accent = of_the_wallpaper;
        })
    };
    let own = match accent {
        Accent::Own(colour) => colour.to_string(),
        _ => words::choose().to_owned(),
    };

    vec![
        Row::of(
            name,
            words::accent_search(),
            Element::setting(name, about, Setting::Colours { options, chosen }, undo),
        ),
        Row::of(
            taken_name,
            words::accent_colour_search(),
            Element::setting(
                taken_name,
                follows,
                Setting::Switch {
                    is_on: is_taken,
                    turned: taken.into(),
                },
                None,
            ),
        ),
        Row::of(
            ones_own,
            words::accent_search(),
            Element::setting(
                ones_own,
                "",
                Setting::Drops {
                    text: own,
                    drops: Drops::Leaf(OWN),
                },
                None,
            ),
        ),
    ]
}

fn to(accent: Accent) -> Change {
    Change::to(|settings: &mut Settings| &mut settings.accent, accent)
}

pub fn hung(painted: Painted, accent: Option<Rgb>) -> Change {
    Change::by(move |settings| {
        settings.wallpaper.picture = None;
        settings.wallpaper.painted = painted;
        settings.wallpaper.accent = accent;
    })
}
