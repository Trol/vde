use std::{collections::HashMap, rc::Rc, thread};

use jiff::ZonedDateTime;
use vde_config::{Fitting, Icons, Painted, Settings, Text, Turns, Wall, Wallpaper};
use vde_core::{Edge, Picture, Rgb};
use vde_dates::{Dates, Place, is_light_at, light_changes_after};
use vde_programs::{Dress, Shelf};
use vde_scenery::Scenery;
use vde_theme::{Appearance, FOLDERS};
use vde_toolkit::{
    Desk, Drops, Element, Pen, Post, Setting, Shown,
    widgets::{Entry, Icon, Ink, Rect, Sketch},
};

use crate::{
    Choices, Message, SettingsApp,
    pages::{accent, times::Moment, windows},
    sheet::{Change, POINTS, Reach, Row, Sheet},
    words,
};

pub const FONT: &str = "font";
pub const FIXED_FONT: &str = "fixed font";
pub const POINTER: &str = "pointer";
pub const ICONS: &str = "icons";

const PAPIRUS: &str = "Papirus";
const WALLS: [Painted; 4] = [
    Painted::Hills,
    Painted::Dusk,
    Painted::Lagoon,
    Painted::Ember,
];

#[derive(Clone, Copy)]
struct Look {
    wall: Rgb,
    window: Rgb,
    bar: Rgb,
    line: Rgb,
}

#[derive(Default)]
pub struct Walls {
    painted: Vec<Scenery>,
    own: Scenery,
}

#[derive(Default)]
pub struct Packs {
    pictures: HashMap<String, Vec<Picture>>,
}

impl Look {
    const DARK: Self = Self {
        wall: Rgb::new(0x26, 0x23, 0x2e),
        window: Rgb::new(0x17, 0x17, 0x1a),
        bar: Rgb::new(0x22, 0x22, 0x27),
        line: Rgb::new(0x4a, 0x4a, 0x54),
    };
    const LIGHT: Self = Self {
        wall: Rgb::new(0xd9, 0xd3, 0xe6),
        window: Rgb::new(0xfa, 0xfa, 0xfa),
        bar: Rgb::new(0xec, 0xec, 0xef),
        line: Rgb::new(0xc9, 0xc9, 0xd0),
    };

    fn draw(self, within: Rect, on: &mut Sketch<'_>) {
        let radius = on.of(5.0);
        let window = Rect::new(
            within.x + within.width * 0.18,
            within.y + within.height * 0.16,
            within.width * 0.64,
            within.height * 0.6,
        );
        let bar = on.of(12.0);
        let foot = on.of(10.0);
        let thick = on.of(5.0);

        on.fill(within, self.wall, 0.0);
        on.fill(window, self.window, radius);
        on.fill(
            Rect {
                height: bar,
                ..window
            },
            self.bar,
            radius,
        );
        on.fill(
            Rect {
                y: window.y + bar / 2.0,
                height: bar / 2.0,
                ..window
            },
            self.bar,
            0.0,
        );

        for (place, share) in [0.55, 0.36].into_iter().enumerate() {
            let line = Rect::new(
                window.x + bar * 0.8,
                window.y + bar * 1.7 + place as f32 * thick * 2.6,
                window.width * share,
                thick,
            );

            on.fill(line, self.line, thick / 2.0);
        }

        on.fill(
            Rect {
                y: within.bottom() - foot,
                height: foot,
                ..within
            },
            self.bar,
            0.0,
        );
    }
}

impl Walls {
    pub fn look(&mut self, settings: &Settings, screen: Option<&str>, post: &Post<Message>) {
        let ready = || {
            let post = post.clone();

            move || post.send(Message::Ready)
        };

        self.painted.resize_with(WALLS.len(), Scenery::default);

        for (scenery, painted) in self.painted.iter_mut().zip(WALLS) {
            let wall = Wall {
                picture: None,
                painted,
                fitting: Fitting::Filled,
            };

            scenery.show(&wall, ready());
        }

        let shown = Wall {
            fitting: Fitting::Filled,
            ..settings.wallpaper.for_screen(screen)
        };

        self.own.show(&shown, ready());
    }

    pub fn accent(&self, wallpaper: &Wallpaper) -> Option<Rgb> {
        if wallpaper.picture.is_some() {
            return self.own.accent();
        }

        self.painted
            .iter()
            .zip(WALLS)
            .find(|(_, painted)| *painted == wallpaper.painted)
            .and_then(|(scenery, _)| scenery.accent())
    }
}

impl Packs {
    pub fn forget(&mut self) {
        self.pictures.clear();
    }

    pub fn learn(&mut self, theme: String, pictures: Vec<Picture>) {
        self.pictures.insert(theme, pictures);
    }

    pub fn look(&self, app: &SettingsApp, desk: &Desk<Message>) {
        const NAMES: [&str; 4] = ["folder", "firefox", "steam", "blender"];
        const SIDE: u32 = 64;

        let wanted: Vec<String> = packs_of(&app.choices.icon_themes)
            .into_iter()
            .filter(|theme| !self.pictures.contains_key(theme))
            .collect();
        let folders = app.settings.folders();
        let is_on_dark = app.settings.appearance == Appearance::Dark;
        let post = desk.post();

        if wanted.is_empty() {
            return;
        }

        thread::spawn(move || {
            for theme in wanted {
                let mut shelf = Shelf::default();

                let icons = shelf.icons(&Dress {
                    theme: Some(theme.clone()),
                    folders: folders.clone(),
                    is_on_dark,
                    accent: None,
                });
                let pictures = NAMES
                    .iter()
                    .filter_map(|name| icons.drawn(name, SIDE))
                    .collect();

                if !post.send(Message::Pack(theme, pictures)) {
                    return;
                }
            }
        });
    }
}

fn packs_of(themes: &[String]) -> Vec<String> {
    const MOST: usize = 6;
    const KINDS: [&str; 6] = ["-dark", "-light", "-Dark", "-Light", "_dark", "_light"];

    let of_their_own = themes
        .iter()
        .filter(|theme| {
            !theme.starts_with(PAPIRUS)
                && KINDS
                    .iter()
                    .filter_map(|kind| theme.strip_suffix(kind))
                    .all(|base| !themes.iter().any(|other| other == base))
        })
        .cloned();

    [PAPIRUS.to_owned()]
        .into_iter()
        .chain(of_their_own)
        .take(MOST)
        .collect()
}

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    let settings = &app.settings;

    sheet.free("", looks(settings));

    if settings.day.follows {
        let rows = of_the_day(sheet, app.place.as_ref(), &ZonedDateTime::now());

        sheet.group(words::appearance_day_and_night(), rows);
    }

    let mut colours = accent::rows(sheet, app);

    colours.push(sheet.switch(
        words::appearance_dress_others(),
        words::appearance_dress_others_about(),
        |settings| &mut settings.dresses_others,
    ));

    sheet.group("", colours);
    sheet.free(words::appearance_wallpaper(), walls(app));

    let wallpaper = of_the_wallpaper(sheet, app);

    sheet.group("", wallpaper);
    sheet.free(words::icons(), packs(app));

    let icons = of_icons(sheet, app);
    let text = of_text(sheet, &app.choices);
    let windows = windows::title_bars(sheet)
        .into_iter()
        .chain(of_the_pointer(sheet, &app.choices))
        .collect();

    sheet.group("", icons);
    sheet.group(words::appearance_text(), text);
    sheet.group(words::appearance_windows_and_pointer(), windows);
}

fn of_the_day(sheet: &mut Sheet, place: Option<&Place>, now: &ZonedDateTime) -> Vec<Row> {
    let day = sheet.now(|settings| &mut settings.day);
    let hours = sheet.now(|settings| &mut settings.time.hours);

    let next = light_changes_after(&day, place, now)
        .map(|at| at.to_zoned_datetime(now.time_zone().clone()).time())
        .map(|time| Dates::of_the_person(hours).time(time))
        .map(|time| {
            if is_light_at(&day, place, now) {
                words::appearance_turns_dark(time)
            } else {
                words::appearance_turns_light(time)
            }
        })
        .unwrap_or_default();
    let mut options = vec![(words::night_light_chosen_hours(), Turns::Times)];

    if place.is_some() {
        options.insert(0, (words::appearance_with_the_sun(), Turns::Sun));
    }

    let mut rows = vec![
        sheet.choice(words::appearance_changes(), &next, &options, |settings| {
            &mut settings.day.when
        }),
    ];

    if day.when == Turns::Times || place.is_none() {
        rows.extend([Moment::LightFrom, Moment::DarkFrom].map(|moment| moment.row(sheet)));
    }

    rows
}

pub fn looks(settings: &Settings) -> Element<Message> {
    const TALL: f32 = 112.0;

    let look = |name: &str, is_chosen, draw: Pen, change| {
        Element::Shown(Shown {
            name: name.to_owned(),
            tall: TALL,
            draw,
            is_chosen,
            is_open: false,
            means: Some(Message::Change(change)),
            menu: None,
        })
    };
    let always = |appearance: Appearance| {
        Change::by(move |settings| {
            settings.day.follows = false;
            settings.appearance = appearance;
        })
    };
    let follows = settings.day.follows;
    let is = |appearance| !follows && settings.appearance == appearance;

    Element::row(vec![
        look(
            words::appearance_dark(),
            is(Appearance::Dark),
            Rc::new(|within, on| Look::DARK.draw(within, on)),
            always(Appearance::Dark),
        ),
        look(
            words::appearance_light(),
            is(Appearance::Light),
            Rc::new(|within, on| Look::LIGHT.draw(within, on)),
            always(Appearance::Light),
        ),
        look(
            words::appearance_follow_day(),
            follows,
            Rc::new(|within, on| {
                let half = Rect {
                    width: (within.width / 2.0).round(),
                    ..within
                };

                Look::LIGHT.draw(half, on);
                Look::DARK.draw(half.moved(half.width, 0.0), on);
            }),
            Change::to(|settings: &mut Settings| &mut settings.day.follows, true),
        ),
    ])
}

pub fn desk_with_its_bar(edge: Edge, is_on_dark: bool) -> Pen {
    const THICK: f32 = 9.0;
    const SIGN: f32 = 4.0;
    const SIGNS: usize = 3;

    Rc::new(move |within, on| {
        let look = if is_on_dark { Look::DARK } else { Look::LIGHT };
        let thick = on.of(THICK);
        let bar = match edge {
            Edge::Top => Rect {
                height: thick,
                ..within
            },
            Edge::Bottom => Rect {
                y: within.bottom() - thick,
                height: thick,
                ..within
            },
            Edge::Left => Rect {
                width: thick,
                ..within
            },
            Edge::Right => Rect {
                x: within.right() - thick,
                width: thick,
                ..within
            },
        };
        let is_upright = matches!(edge, Edge::Left | Edge::Right);
        let sign = on.of(SIGN);
        let inside = (thick - sign) / 2.0;

        on.fill(within, look.wall, 0.0);
        on.fill(bar, look.window, 0.0);

        for place in 0..SIGNS {
            let along = inside + place as f32 * sign * 1.8;
            let (across, down) = if is_upright {
                (inside, along)
            } else {
                (along, inside)
            };
            let ink = if place == 0 {
                on.wear.accent
            } else {
                look.line
            };

            on.fill(
                Rect::new(bar.x + across, bar.y + down, sign, sign),
                ink,
                sign / 4.0,
            );
        }
    })
}

fn walls(app: &SettingsApp) -> Element<Message> {
    const TALL: f32 = 84.0;

    let settings = &app.settings;
    let screen = app.wallpaper_screen.clone();

    let shown = settings.wallpaper.for_screen(screen.as_deref());
    let is_own = shown.picture.is_some();
    let wall = |name: &str, scenery: Scenery, is_chosen, means| {
        Element::Shown(Shown {
            name: String::new(),
            tall: TALL,
            draw: Rc::new(move |within, on| {
                let ground = on.wear.floor;

                on.fill(within, ground, 0.0);
                scenery.draw(within, on);
            }),
            is_chosen,
            is_open: false,
            means,
            menu: None,
        })
        .called(name)
    };

    let painted = app.walls.painted.iter().zip(WALLS).map(|(scenery, kind)| {
        let change = match screen.clone() {
            None => accent::hung(kind, scenery.accent()),
            Some(name) => Change::by(move |settings| {
                let entry = settings.wallpaper.screens.entry(name.clone()).or_default();

                entry.picture = None;
                entry.painted = Some(kind);
            }),
        };

        wall(
            name_of_a_painting(kind),
            scenery.clone(),
            !is_own && shown.painted == kind,
            Some(Message::Change(change)),
        )
    });
    let own = is_own.then(|| wall(words::your_picture(), app.walls.own.clone(), true, None));
    let choose = Element::Shown(Shown {
        name: String::new(),
        tall: TALL,
        draw: Rc::new(|within, on| {
            let choose = words::choose_ellipsis();

            let faint = on.wear.faint;
            let ground = on.wear.ground;
            let side = on.of(16.0);
            let written = on.measure.width_of(choose);

            let left = within.x + (within.width - written - side * 1.5) / 2.0;
            let sign = Rect {
                x: left,
                width: side,
                ..within
            };
            let text = Rect {
                x: left + side * 1.5,
                width: written + side,
                ..within
            };

            on.icon_within(sign, 16.0, Icon::Plus, faint, ground);
            on.left(text, choose, Ink::of(faint, ground));
        }),
        is_chosen: false,
        is_open: true,
        means: Some(Message::ChooseAWallpaper),
        menu: None,
    })
    .called(words::choose_wallpaper());

    Element::row(painted.chain(own).chain([choose]).collect())
}

fn of_the_wallpaper(sheet: &mut Sheet, app: &SettingsApp) -> Vec<Row> {
    let fittings = [
        (words::fit_filled(), Fitting::Filled),
        (words::fit_fitted(), Fitting::Fitted),
        (words::fit_centred(), Fitting::Centred),
        (words::fit_tiled(), Fitting::Tiled),
    ];

    let mut rows = Vec::new();
    let has_many_screens = app.screens.here.len() > 1 || !app.settings.wallpaper.screens.is_empty();

    if has_many_screens {
        let mut options: Vec<(String, Option<String>)> =
            vec![(words::appearance_all_screens().to_owned(), None)];

        for screen in &app.screens.here {
            options.push((screen.label(), Some(screen.name().to_owned())));
        }

        for name in app.settings.wallpaper.screens.keys() {
            if !app.screens.here.iter().any(|screen| screen.name() == name) {
                options.push((name.clone(), Some(name.clone())));
            }
        }

        let current = app.wallpaper_screen.clone();
        let text = options
            .iter()
            .find(|(_, value)| *value == current)
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| words::appearance_all_screens().to_owned());
        let menu = Rc::new(move || {
            let entries = options
                .iter()
                .map(|(name, value)| Entry {
                    means: Message::WallpaperScreen(value.clone()),
                    icon: if *value == current {
                        Icon::Check
                    } else {
                        Icon::Blank
                    },
                    text: name.clone(),
                    about: String::new(),
                    chords: Vec::new(),
                    marked: None,
                })
                .collect();

            vec![entries]
        });

        rows.push(Row::of(
            words::screen(),
            words::appearance_wallpaper_screen_about(),
            Element::setting(
                words::screen(),
                words::appearance_wallpaper_screen_about(),
                Setting::Drops {
                    text,
                    drops: Drops::Menu(menu),
                },
                None,
            ),
        ));

        if let Some(screen) = app.wallpaper_screen.clone()
            && app.settings.wallpaper.screens.contains_key(&screen)
        {
            let clear = Change::by(move |settings| {
                settings.wallpaper.screens.remove(&screen);
            });

            rows.push(Row::of(
                words::appearance_same_as_all_screens(),
                words::appearance_same_as_all_screens_about(),
                Element::setting(
                    words::appearance_same_as_all_screens(),
                    words::appearance_same_as_all_screens_about(),
                    Setting::Switch {
                        is_on: false,
                        turned: clear.into(),
                    },
                    None,
                ),
            ));
        }
    }

    let fit_row = match app.wallpaper_screen.clone() {
        None => sheet.choice(
            words::appearance_fit(),
            words::appearance_fit_about(),
            &fittings,
            |settings| &mut settings.wallpaper.fitting,
        ),

        Some(screen) => {
            let current = app.settings.wallpaper.for_screen(Some(&screen)).fitting;
            let has_own = app
                .settings
                .wallpaper
                .screens
                .get(&screen)
                .and_then(|own| own.fitting)
                .is_some();
            let options = fittings
                .into_iter()
                .map(|(name, fitting)| {
                    let screen = screen.clone();
                    let change = Change::by(move |settings| {
                        let entry = settings
                            .wallpaper
                            .screens
                            .entry(screen.clone())
                            .or_default();

                        entry.fitting = Some(fitting);
                    });

                    (name.to_owned(), change.into())
                })
                .collect();
            let undo = has_own.then(|| {
                let screen = screen.clone();

                Change::by(move |settings| {
                    if let Some(entry) = settings.wallpaper.screens.get_mut(&screen) {
                        entry.fitting = None;

                        if entry.is_empty() {
                            settings.wallpaper.screens.remove(&screen);
                        }
                    }
                })
                .into()
            });

            Row::of(
                words::appearance_fit(),
                words::appearance_fit_about(),
                Element::setting(
                    words::appearance_fit(),
                    words::appearance_fit_about(),
                    Setting::Choice {
                        chosen: fittings.iter().position(|(_, value)| *value == current),
                        options,
                    },
                    undo,
                ),
            )
        }
    };

    rows.push(fit_row);
    rows
}

fn packs(app: &SettingsApp) -> Element<Message> {
    const TALL: f32 = 64.0;
    const IN_A_ROW: usize = 3;

    let chosen = app.settings.icons.theme.clone();
    let shown = |theme: String| {
        let is_usual = theme == PAPIRUS;
        let is_chosen = match &chosen {
            Some(chosen) => *chosen == theme,
            None => is_usual,
        };
        let pictures = app.packs.pictures.get(&theme).cloned().unwrap_or_default();

        Element::Shown(Shown {
            name: capitalised(&theme),
            tall: TALL,
            draw: Rc::new(move |within, on| {
                let side = on.of(34.0);
                let step = side + on.of(12.0);
                let whole = step * pictures.len() as f32 - on.of(12.0);
                let left = within.x + (within.width - whole) / 2.0;

                for (place, picture) in pictures.iter().enumerate() {
                    let at = Rect::new(
                        (left + step * place as f32).round(),
                        (within.y + (within.height - side) / 2.0).round(),
                        side,
                        side,
                    );

                    on.picture(at, picture);
                }
            }),
            is_chosen,
            is_open: false,
            means: Some(Message::Change(Change::to(
                |settings: &mut Settings| &mut settings.icons.theme,
                (!is_usual).then_some(theme),
            ))),
            menu: None,
        })
    };
    let all = packs_of(&app.choices.icon_themes);

    let rows = all.chunks(IN_A_ROW).map(|packs| {
        let missing = IN_A_ROW - packs.len();
        let empty = (0..missing).map(|_| Element::Spread);

        Element::row(packs.iter().cloned().map(shown).chain(empty).collect())
    });

    Element::column(rows.collect())
}

fn capitalised(name: &str) -> String {
    let mut letters = name.chars();

    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn of_icons(sheet: &mut Sheet, app: &SettingsApp) -> Vec<Row> {
    let ready = FOLDERS
        .iter()
        .map(|(name, _)| ((*name).to_owned(), name.to_lowercase()));
    let colours = [(
        words::appearance_as_accent().to_owned(),
        Icons::AS_THE_ACCENT.to_owned(),
    )]
    .into_iter()
    .chain(ready)
    .chain([(
        words::appearance_as_icons_have_them().to_owned(),
        String::new(),
    )])
    .collect();
    let theme = app
        .settings
        .icons
        .theme
        .clone()
        .unwrap_or_else(|| PAPIRUS.to_owned());

    vec![
        sheet.drops(words::appearance_folder_colour(), "", colours, |settings| {
            &mut settings.icons.folders
        }),
        sheet.leaf(
            words::appearance_all_icons(),
            "",
            (theme, ICONS),
            |settings| &mut settings.icons.theme,
        ),
    ]
}

fn of_text(sheet: &mut Sheet, choices: &Choices) -> Vec<Row> {
    let size = |settings: &mut Settings, size: f64| settings.text.size = size;
    let font = sheet
        .now(|settings| &mut settings.text.font)
        .unwrap_or_else(|| choices.usual_font.clone());
    let fixed = sheet
        .now(|settings| &mut settings.text.fixed_font)
        .unwrap_or_else(|| choices.usual_fixed_font.clone());
    let share = sheet.now(|settings| &mut settings.text).share();
    let usual = Text::default().size;

    let undo = (share.total_cmp(&usual).is_ne())
        .then(|| Change::by(move |settings| size(settings, usual)));

    vec![
        sheet.leaf(words::appearance_font(), "", (font, FONT), |settings| {
            &mut settings.text.font
        }),
        sheet.leaf(
            words::appearance_font_for_code(),
            "",
            (fixed, FIXED_FONT),
            |settings| &mut settings.text.fixed_font,
        ),
        Sheet::slid(
            (words::appearance_text_size(), ""),
            (share * POINTS, Reach::OF_LETTERS),
            undo,
            move |points| Change::by(move |settings| size(settings, points / POINTS)),
        ),
    ]
}

fn of_the_pointer(sheet: &mut Sheet, choices: &Choices) -> Vec<Row> {
    let sizes = [
        (words::size_small(), Some(18)),
        (words::speed_normal(), None),
        (words::size_large(), Some(32)),
        (words::size_huge(), Some(48)),
    ];

    let theme = sheet
        .now(|settings| &mut settings.pointer.theme)
        .unwrap_or_else(|| choices.usual_pointer.clone());

    vec![
        sheet.leaf(
            words::appearance_pointer(),
            "",
            (theme, POINTER),
            |settings| &mut settings.pointer.theme,
        ),
        sheet.choice(words::appearance_pointer_size(), "", &sizes, |settings| {
            &mut settings.pointer.size
        }),
    ]
}

fn as_delivered(usual: &str) -> String {
    words::appearance_as_delivered(usual)
}

pub fn chosen_of(leaf: &str, app: &SettingsApp) -> Option<String> {
    let (settings, choices) = (&app.settings, &app.choices);

    let (chosen, usual) = match leaf {
        FONT => (&settings.text.font, choices.usual_font.as_str()),
        FIXED_FONT => (&settings.text.fixed_font, choices.usual_fixed_font.as_str()),
        POINTER => (&settings.pointer.theme, choices.usual_pointer.as_str()),
        ICONS => (&settings.icons.theme, PAPIRUS),
        _ => return None,
    };

    Some(chosen.clone().unwrap_or_else(|| as_delivered(usual)))
}

pub fn options_of(leaf: &str, app: &SettingsApp) -> Vec<(String, Change)> {
    fn named(
        usual: &str,
        names: &[String],
        change: impl Fn(Option<String>) -> Change,
    ) -> Vec<(String, Change)> {
        [(as_delivered(usual), change(None))]
            .into_iter()
            .chain(
                names
                    .iter()
                    .map(|name| (name.clone(), change(Some(name.clone())))),
            )
            .collect()
    }

    let choices = &app.choices;

    match leaf {
        FONT => named(&choices.usual_font, &choices.fonts, |font| {
            Change::to(|settings: &mut Settings| &mut settings.text.font, font)
        }),
        FIXED_FONT => named(&choices.usual_fixed_font, &choices.fixed_fonts, |font| {
            Change::to(
                |settings: &mut Settings| &mut settings.text.fixed_font,
                font,
            )
        }),
        POINTER => named(&choices.usual_pointer, &choices.pointer_themes, |theme| {
            Change::to(|settings: &mut Settings| &mut settings.pointer.theme, theme)
        }),
        ICONS => named(PAPIRUS, &choices.icon_themes, |theme| {
            Change::to(|settings: &mut Settings| &mut settings.icons.theme, theme)
        }),
        _ => Vec::new(),
    }
}

fn name_of_a_painting(painted: Painted) -> &'static str {
    match painted {
        Painted::Hills => words::painting_of_hills(),
        Painted::Dusk => words::painting_of_dusk(),
        Painted::Lagoon => words::painting_of_a_lagoon(),
        Painted::Ember => words::painting_of_embers(),
    }
}

#[cfg(test)]
mod tests {
    use vde_config::{Fitting, Painted, ScreenWallpaper, Settings};

    use super::{of_the_wallpaper, packs_of};
    use crate::{SettingsApp, sheet::Sheet};

    #[test]
    fn a_pack_is_offered_once_and_not_again_for_dark_and_light() {
        let themes = [
            "breeze",
            "breeze-dark",
            "Papirus-Dark",
            "Qogir",
            "Qogir-Light",
            "Lone-dark",
        ]
        .map(str::to_owned);

        assert_eq!(
            packs_of(&themes),
            ["Papirus", "breeze", "Qogir", "Lone-dark"]
        );
    }

    #[test]
    fn wallpaper_rows_offer_fit_and_per_screen_choices_when_needed() {
        let app = SettingsApp {
            settings: Settings::default(),
            ..SettingsApp::default()
        };
        let mut sheet = Sheet::of(&app.settings);

        let rows = of_the_wallpaper(&mut sheet, &app);

        assert_eq!(rows.len(), 1);
        assert!(rows[0].is_about(&["fit".to_owned()]));

        let mut settings = Settings::default();

        settings.wallpaper.screens.insert(
            "DP-1".to_owned(),
            ScreenWallpaper {
                picture: None,
                painted: Some(Painted::Dusk),
                fitting: Some(Fitting::Tiled),
            },
        );

        let per_screen = SettingsApp {
            settings,
            wallpaper_screen: Some("DP-1".to_owned()),
            ..SettingsApp::default()
        };
        let mut sheet = Sheet::of(&per_screen.settings);

        let rows = of_the_wallpaper(&mut sheet, &per_screen);

        assert_eq!(rows.len(), 3);
        assert!(rows[0].is_about(&["screen".to_owned()]));
        assert!(rows[1].is_about(&["same".to_owned()]));
        assert!(rows[2].is_about(&["fit".to_owned()]));
    }
}
