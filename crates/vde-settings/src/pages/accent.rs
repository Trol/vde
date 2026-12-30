use vde_config::{Painted, Settings};
use vde_core::Rgb;
use vde_theme::Accent;
use vde_toolkit::{Drops, Element, Setting};

use crate::{
    SettingsApp,
    sheet::{Change, Row, Sheet},
};

pub const OWN: &str = "own colour";

pub fn rows(sheet: &mut Sheet, app: &SettingsApp) -> Vec<Row> {
    const NAME: &str = "Accent colour";
    const TAKEN: &str = "From the wallpaper";
    const FOLLOWS: &str = "A colour that goes with it, another when it changes";
    const ONES_OWN: &str = "A colour of your own";

    let accent = sheet.now(|settings| &mut settings.accent);
    let appearance = app.settings.appearance;
    let options = Accent::READY
        .iter()
        .map(|(_, ready)| (ready.seen_in(appearance, None), to(*ready).into()))
        .collect();
    let chosen = Accent::READY.iter().position(|(_, ready)| *ready == accent);
    let about = match (accent, chosen) {
        (_, Some(chosen)) => Accent::READY[chosen].0,
        (Accent::Wallpaper, None) => "As the wallpaper",
        (_, None) => "Your own",
    };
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
        _ => "Choose".to_owned(),
    };

    vec![
        Row::of(
            NAME,
            "accent",
            Element::setting(NAME, about, Setting::Colours { options, chosen }, undo),
        ),
        Row::of(
            TAKEN,
            "accent colour",
            Element::setting(
                TAKEN,
                FOLLOWS,
                Setting::Switch {
                    is_on: is_taken,
                    turned: taken.into(),
                },
                None,
            ),
        ),
        Row::of(
            ONES_OWN,
            "accent",
            Element::setting(
                ONES_OWN,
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
