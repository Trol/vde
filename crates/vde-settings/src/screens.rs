use vde_config::{Screen, Settings, Side, Stands, Varies, WishedMode};
use vde_core::Turn;
use vde_toolkit::{
    wayland::{ModeHere, ScreenHere},
    widgets::{Control, Field, Pick, Said},
};

use crate::{choice, named, number};

pub const SECTION: usize = 4;

const MAIN: &str = "main-screen";
const ON: &str = "on.";
const MODE: &str = "mode.";
const STANDS: &str = "stands.";
const TURNED: &str = "turned.";
const SCALE: &str = "scale.";
const CORRECTED: &str = "corrected.";
const VARIES: &str = "varies.";
const TEARS: &str = "tears.";
const HDR: &str = "hdr.";
const WHITE: &str = "white.";
const FASTEST: &str = "The fastest";
const WHITES: (u32, u32) = (80, 500);
const PACES: [(&str, Varies); 3] = [
    ("In full screen", Varies::WhenFilled),
    ("Always", Varies::Always),
    ("Never", Varies::Never),
];
const TURNS: [(&str, Turn); 4] = [
    ("Upright", Turn::Upright),
    ("To the left", Turn::ThreeQuarters),
    ("To the right", Turn::Quarter),
    ("Upside down", Turn::Half),
];
const SIDES: [(&str, Side); 4] = [
    ("Right", Side::Right),
    ("Left", Side::Left),
    ("Above", Side::Above),
    ("Below", Side::Below),
];

#[derive(Debug)]
pub struct Named {
    name: String,
    label: &'static str,
    modes: Vec<ModeHere>,
}

impl Named {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn of(screen: ScreenHere) -> Self {
        let is_unnamed = screen.model.is_empty() || screen.model == screen.name;
        let label = if is_unnamed {
            screen.name.clone()
        } else {
            format!("{} ({})", screen.model, screen.name)
        };

        Self {
            name: screen.name,
            label: Box::leak(label.into_boxed_str()),
            modes: screen.modes,
        }
    }
}

pub fn groups(screens: &[Named]) -> Vec<&'static str> {
    let mut groups = vec![
        "Shown", "Arranged", "Size", "Turned", "Colours", "HDR", "Pace", "Rest",
    ];

    groups.retain(|group| *group != "Arranged" || screens.len() > 1);
    groups
}

pub fn changed(settings: &mut Settings, screens: &[Named], key: &str, said: &Said) {
    let text = match said {
        Said::Text(text) => text.trim(),
        _ => "",
    };

    if key == MAIN {
        let main = screens.iter().find(|screen| screen.label == text);

        for screen in settings.screens.values_mut() {
            screen.is_main = false;
        }

        if let Some(main) = main {
            wished_for(settings, &main.name).is_main = true;
        }

        return;
    }

    let Some((kind, name)) = key.split_once('.') else {
        return;
    };
    let main = main_of(settings, screens).map(|main| main.name.clone());
    let screen = wished_for(settings, name);

    match &key[..=kind.len()] {
        ON => screen.is_on = *said != Said::Yes(false),
        MODE => screen.mode = mode_said(text),
        TURNED => screen.turned = named(&TURNS, text).unwrap_or_default(),
        VARIES => screen.varies = named(&PACES, text).unwrap_or_default(),
        TEARS => screen.tears = *said != Said::Yes(false),
        CORRECTED => screen.is_corrected = *said != Said::Yes(false),
        HDR => screen.is_hdr = *said == Said::Yes(true),

        STANDS => {
            screen.stands = named(&SIDES, text)
                .filter(|side| *side != Side::Right)
                .zip(main)
                .map(|(side, main)| Stands::Beside(side, main));
        }

        SCALE => {
            screen.scale = match said {
                Said::Fraction(scale) if *scale > 0.0 => Some(*scale),
                _ => None,
            };
        }

        WHITE => {
            screen.white_nits = match said {
                Said::Number(nits) => u32::try_from(*nits).unwrap_or(Screen::USUAL_WHITE_NITS),
                _ => Screen::USUAL_WHITE_NITS,
            };
        }

        _ => {}
    }
}

pub fn fields(settings: &Settings, screens: &[Named]) -> Vec<Field> {
    let usual = Screen::default();
    let wished = |screen: &Named| {
        settings
            .screens
            .get(&screen.name)
            .cloned()
            .unwrap_or_default()
    };
    let main = main_of(settings, screens).map(|main| main.name.as_str());
    let is_one_of_several = screens.len() > 1;
    let mut fields = Vec::new();
    let mut add = |group: &'static str, field: Field| {
        fields.push(Field {
            section: SECTION,
            group,
            ..field
        });
    };

    for screen in screens.iter().filter(|_| is_one_of_several) {
        add(
            "Shown",
            Field::new(
                &format!("{ON}{}", screen.name),
                screen.label,
                "Whether anything is shown on it",
                Control::switch(wished(screen).is_on),
                &Control::switch(true),
            ),
        );
    }

    for screen in screens {
        add(
            "Shown",
            Field::new(
                &format!("{MODE}{}", screen.name),
                screen.label,
                "How many pixels it shows, and how often anew. The fastest has its own size",
                modes_of(screen, wished(screen).mode),
                &modes_of(screen, None),
            ),
        );
    }

    if is_one_of_several {
        let labels: Vec<String> = screens
            .iter()
            .map(|screen| screen.label.to_owned())
            .collect();
        let label_of = |name: Option<&str>| {
            screens
                .iter()
                .find(|screen| Some(screen.name.as_str()) == name)
                .map_or("", |screen| screen.label)
        };
        let first = screens.first().map(|screen| screen.name.as_str());

        add(
            "Arranged",
            Field::new(
                MAIN,
                "The main one",
                "Has the panel, and is where others stand beside",
                pick(labels.clone(), label_of(main), "Screens"),
                &pick(labels, label_of(first), "Screens"),
            ),
        );
    }

    for screen in screens
        .iter()
        .filter(|screen| is_one_of_several && Some(screen.name.as_str()) != main)
    {
        let side = match wished(screen).stands {
            Some(Stands::Beside(side, _)) => side,
            _ => Side::Right,
        };

        add(
            "Arranged",
            Field::new(
                &format!("{STANDS}{}", screen.name),
                screen.label,
                "On which side of the main one it stands",
                choice(&SIDES, side),
                &choice(&SIDES, Side::Right),
            ),
        );
    }

    for screen in screens {
        let Screen {
            scale: size,
            turned,
            is_corrected,
            is_hdr,
            white_nits,
            varies,
            tears,
            ..
        } = wished(screen);
        let key = |kind: &str| format!("{kind}{}", screen.name);
        let nits = |count| number(count, WHITES, "nits");

        add(
            "Size",
            Field::new(
                &key(SCALE),
                screen.label,
                "How large everything on this screen is",
                scale(size),
                &scale(None),
            ),
        );
        add(
            "Turned",
            Field::new(
                &key(TURNED),
                screen.label,
                "How the screen itself was turned, so that its picture stands upright",
                choice(&TURNS, turned),
                &choice(&TURNS, Turn::Upright),
            ),
        );
        add(
            "Colours",
            Field::new(
                &key(CORRECTED),
                screen.label,
                "Colours as they are meant. Without it they are as the screen makes them, \
                 and a game that fills it is shown sooner",
                Control::switch(is_corrected),
                &Control::switch(true),
            ),
        );
        add(
            "HDR",
            Field::new(
                &key(HDR),
                screen.label,
                "Light far brighter than white, for films and games made for it, where \
                 the screen can",
                Control::switch(is_hdr),
                &Control::switch(false),
            ),
        );

        if is_hdr {
            add(
                "HDR",
                Field::new(
                    &key(WHITE),
                    "White",
                    "How bright a white page is while the screen shows HDR",
                    nits(white_nits),
                    &nits(usual.white_nits),
                ),
            );
        }

        add(
            "Pace",
            Field::new(
                &key(VARIES),
                screen.label,
                "When it waits for the pictures of a game, where it can",
                choice(&PACES, varies),
                &choice(&PACES, Varies::default()),
            ),
        );
        add(
            "Pace",
            Field::new(
                &key(TEARS),
                "Without waiting",
                "A game that fills the screen and asks for it is shown the moment a picture is \
                 done, even where that tears it",
                Control::switch(tears),
                &Control::switch(true),
            ),
        );
    }

    fields
}

fn wished_for<'a>(settings: &'a mut Settings, screen: &str) -> &'a mut Screen {
    settings.screens.entry(screen.to_owned()).or_default()
}

fn main_of<'a>(settings: &Settings, screens: &'a [Named]) -> Option<&'a Named> {
    screens
        .iter()
        .find(|screen| {
            settings
                .screens
                .get(&screen.name)
                .is_some_and(|screen| screen.is_main)
        })
        .or(screens.first())
}

fn pick(options: Vec<String>, chosen: &str, heading: &'static str) -> Control {
    Control::Pick(Pick {
        options,
        chosen: chosen.to_owned(),
        sought: "Look for one",
        nothing: "None is called that",
        heading,
        are_families: false,
        is_beside: false,
    })
}

fn modes_of(screen: &Named, wished: Option<WishedMode>) -> Control {
    let mut options = vec![FASTEST.to_owned()];

    for mode in &screen.modes {
        let shown = mode_shown(*mode);

        if !options.contains(&shown) {
            options.push(shown);
        }
    }

    let chosen = wished.map_or_else(
        || FASTEST.to_owned(),
        |wished| {
            let away = |mode: &&ModeHere| {
                wished.hertz.map_or(-f64::from(mode.millihertz), |hertz| {
                    (hertz * 1000.0 - f64::from(mode.millihertz)).abs()
                })
            };

            screen
                .modes
                .iter()
                .filter(|mode| {
                    (mode.width, mode.height) == (wished.width.into(), wished.height.into())
                })
                .min_by(|first, second| away(first).total_cmp(&away(second)))
                .map_or_else(|| wished.to_string(), |mode| mode_shown(*mode))
        },
    );

    pick(options, &chosen, "Modes")
}

fn mode_shown(mode: ModeHere) -> String {
    let hertz = (f64::from(mode.millihertz) / 10.0).round() / 100.0;

    format!("{} × {}, {hertz} Hz", mode.width, mode.height)
}

fn mode_said(text: &str) -> Option<WishedMode> {
    let (size, hertz) = text.split_once(',')?;
    let (width, height) = size.split_once('×')?;

    Some(WishedMode {
        width: width.trim().parse().ok()?,
        height: height.trim().parse().ok()?,
        hertz: hertz.trim().strip_suffix("Hz")?.trim().parse().ok(),
    })
}

fn scale(chosen: Option<f64>) -> Control {
    const SCALES: [(&str, f64); 5] = [
        ("Fitting", 0.0),
        ("100 %", 1.0),
        ("125 %", 1.25),
        ("150 %", 1.5),
        ("200 %", 2.0),
    ];

    let away = |scale: f64| (scale - chosen.unwrap_or_default()).abs();
    let at = (0..SCALES.len())
        .min_by(|first, second| away(SCALES[*first].1).total_cmp(&away(SCALES[*second].1)))
        .unwrap_or_default();

    Control::Choice(
        SCALES
            .iter()
            .map(|(name, scale)| (*name, Said::Fraction(*scale)))
            .collect(),
        at,
    )
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;
    use vde_core::Turn;
    use vde_toolkit::{
        wayland::{ModeHere, ScreenHere},
        widgets::{Control, Said},
    };

    use super::{Named, changed, fields};

    fn screens() -> [Named; 2] {
        ["DP-1", "DP-2"].map(|name| {
            Named::of(ScreenHere {
                name: name.to_owned(),
                model: "Panel".to_owned(),
                modes: [59_951, 164_906]
                    .map(|millihertz| ModeHere {
                        width: 2560,
                        height: 1440,
                        millihertz,
                    })
                    .to_vec(),
            })
        })
    }

    fn chosen(settings: &Settings, key: &str) -> Option<String> {
        fields(settings, &screens())
            .into_iter()
            .find(|field| field.key == key)
            .map(|field| match field.control {
                Control::Pick(pick) => pick.chosen,
                control => control.shown(),
            })
    }

    fn say(settings: &mut Settings, key: &str, text: &str) {
        changed(settings, &screens(), key, &Said::Text(text.to_owned()));
    }

    #[test]
    fn a_mode_is_chosen_from_those_the_screen_has() {
        let mut settings = Settings::default();

        say(&mut settings, "mode.DP-1", "2560 × 1440, 164.91 Hz");
        assert_eq!(
            chosen(&settings, "mode.DP-1").as_deref(),
            Some("2560 × 1440, 164.91 Hz")
        );
        assert_eq!(
            settings.screens["DP-1"].mode.unwrap().to_string(),
            "2560x1440@164.91"
        );

        say(&mut settings, "mode.DP-1", super::FASTEST);
        assert_eq!(settings.screens["DP-1"].mode, None);
    }

    #[test]
    fn screens_are_arranged_around_the_main_one() {
        let mut settings = Settings::default();

        say(&mut settings, "main-screen", "Panel (DP-2)");
        say(&mut settings, "stands.DP-1", "Left");
        say(&mut settings, "turned.DP-1", "To the left");

        assert!(settings.screens["DP-2"].is_main);
        assert_eq!(chosen(&settings, "stands.DP-2"), None);
        assert_eq!(
            settings.screens["DP-1"]
                .stands
                .as_ref()
                .unwrap()
                .to_string(),
            "left-of DP-2"
        );
        assert_eq!(settings.screens["DP-1"].turned, Turn::ThreeQuarters);

        say(&mut settings, "main-screen", "Panel (DP-1)");
        assert!(!settings.screens["DP-2"].is_main && settings.screens["DP-1"].is_main);
    }
}
