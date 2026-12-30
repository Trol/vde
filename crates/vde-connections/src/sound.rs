use std::rc::Rc;

use vde_core::Picture;
use vde_status::{Card, Device, Mixer, Of, Player, Sound, Way};
use vde_toolkit::{
    Drawn, Element, End, Item, Leaf, Menus, Plate, Tone,
    widgets::{Entry, Icon, Number},
};

use crate::shared::{fixed, head, heading, icon_of_a_device};

pub const NAME: &str = "sound";
const FULL: f32 = 1.0;

struct Kind {
    name: &'static str,
    of: fn(u32) -> Of,
    is_for_listening: bool,
}

impl Kind {
    const INPUT: Self = Self {
        name: "Microphone",
        of: Of::Input,
        is_for_listening: false,
    };
    const OUTPUT: Self = Self {
        name: "Play on",
        of: Of::Output,
        is_for_listening: true,
    };
}

#[derive(Clone, Debug)]
pub enum Asked {
    Choose(Of),
    Mute(Of),
    Put(Of, f32),
    Lead(Of, String),
    Set(u32, String),
}

impl Asked {
    pub fn of(self, mixer: &Mixer) {
        match self {
            Self::Choose(of) => mixer.choose(of),
            Self::Mute(of) => mixer.mute_or_not(of),
            Self::Put(of, share) => mixer.put(of, share),
            Self::Lead(of, way) => mixer.lead(of, way),
            Self::Set(card, way) => mixer.set_the_card(card, way),
        }
    }
}

pub fn leaf<M: Clone + From<Asked> + 'static>(
    sound: Option<&Sound>,
    picture_of: impl Fn(&Player) -> Option<Picture>,
    playing: Vec<Element<M>>,
    settings: M,
) -> Leaf<M> {
    const WIDE: f32 = 400.0;
    const TALLEST: f32 = 680.0;

    Leaf {
        view: Element::column(
            [head(
                "Sound",
                Some(Element::link("Sound settings", settings)),
            )]
            .into_iter()
            .chain(playing)
            .chain([view(sound, picture_of)])
            .collect(),
        ),
        wide: WIDE,
        tallest: TALLEST,
    }
}

pub fn view<M: Clone + From<Asked> + 'static>(
    sound: Option<&Sound>,
    picture_of: impl Fn(&Player) -> Option<Picture>,
) -> Element<M> {
    let Some(sound) = sound else {
        return Element::toned("No sound server is running", Tone::Faint);
    };
    let mut parts = devices(&sound.outputs, &Kind::OUTPUT);

    if !sound.players.is_empty() {
        parts.push(heading("Programs"));
        parts.extend(sound.players.iter().map(|player| {
            let of_the_program = sound
                .players
                .iter()
                .filter(|other| other.program == player.program);

            of_a_player(player, picture_of(player), of_the_program.count() > 1)
        }));
    }

    parts.extend(devices(&sound.inputs, &Kind::INPUT));
    Element::column(parts)
}

pub fn cards<M: Clone + From<Asked> + 'static>(cards: &[Card]) -> Vec<Element<M>> {
    let several: Vec<Element<M>> = cards
        .iter()
        .filter_map(|card| {
            let index = card.index;

            ways(&card.name, &card.ways, move |way| Asked::Set(index, way))
        })
        .collect();

    if several.is_empty() {
        return Vec::new();
    }

    vec![Element::Parting, heading("Cards"), Element::column(several)]
}

pub fn icon_of(share: f32, is_muted: bool) -> Icon {
    if is_muted || share <= 0.0 {
        Icon::Silent
    } else if share < 0.5 {
        Icon::Quiet
    } else {
        Icon::Loud
    }
}

fn devices<M: Clone + From<Asked> + 'static>(devices: &[Device], kind: &Kind) -> Vec<Element<M>> {
    let Some(chosen) = devices.iter().find(|device| device.is_chosen) else {
        return Vec::new();
    };
    let of = (kind.of)(chosen.index);

    let slider = slider(
        of,
        chosen.share,
        chosen.is_muted,
        if kind.is_for_listening {
            icon_of(chosen.share, chosen.is_muted)
        } else {
            Icon::Microphone
        },
    );
    let ways = ways("Through", &chosen.ways, move |way| Asked::Lead(of, way));
    let plate = |device: &Device| {
        let icon = if kind.is_for_listening {
            icon_of_a_device(&device.name)
        } else {
            Icon::Microphone
        };

        Element::Plate(Plate {
            end: if device.is_chosen {
                End::Icon(Icon::Check)
            } else {
                End::Nothing
            },
            is_chosen: device.is_chosen,
            means: Some(M::from(Asked::Choose((kind.of)(device.index)))),
            ..Plate::of(icon, &device.name)
        })
    };
    let listed = Element::column(devices.iter().map(plate).collect());
    let name = heading(kind.name);

    if kind.is_for_listening {
        [slider, Element::Parting, name, listed]
            .into_iter()
            .chain(ways)
            .collect()
    } else if devices.len() > 1 {
        [name, listed, slider].into_iter().chain(ways).collect()
    } else {
        [name, slider].into_iter().chain(ways).collect()
    }
}

fn ways<M: Clone + From<Asked> + 'static>(
    name: &str,
    ways: &[Way],
    asked: impl Fn(String) -> Asked + 'static,
) -> Option<Element<M>> {
    if ways.len() < 2 {
        return None;
    }

    let taken = ways.iter().find(|way| way.is_taken);
    let ways = ways.to_vec();
    let menu: Menus<M> = Rc::new(move || {
        let entry = |way: &Way| Entry {
            means: M::from(asked(way.id.clone())),
            icon: if way.is_taken {
                Icon::Check
            } else {
                Icon::Loud
            },
            text: way.name.clone(),
            about: String::new(),
            chords: Vec::new(),
            marked: None,
        };

        vec![ways.iter().map(entry).collect()]
    });

    Some(Element::Item(Item {
        icon: None,
        picture: None,
        text: name.to_owned(),
        tone: Tone::Plain,
        about: taken.map_or_else(String::new, |way| way.name.clone()),
        is_chosen: false,
        means: None,
        menu: Some(menu),
    }))
}

fn of_a_player<M: Clone + From<Asked> + 'static>(
    player: &Player,
    picture: Option<Picture>,
    is_one_of_several: bool,
) -> Element<M> {
    const SIDE: f32 = 20.0;
    const NAME: f32 = 104.0;

    let sign = picture.map_or_else(
        || {
            Element::Drawn(Drawn {
                wide: Some(SIDE),
                tall: SIDE,
                draw: Rc::new(|within, on| {
                    let (ink, ground) = (on.wear.faint, on.wear.ground);

                    on.icon_within(within, SIDE, Icon::Music, ink, ground);
                }),
            })
        },
        |picture| Element::Picture(picture, SIDE),
    );
    let name = if is_one_of_several && !player.about.is_empty() {
        &player.about
    } else {
        &player.program
    };

    Element::row(vec![
        sign,
        fixed(NAME, Element::text(name)),
        slider(
            Of::Player(player.index),
            player.share,
            player.is_muted,
            icon_of(player.share, player.is_muted),
        ),
    ])
}

fn slider<M: Clone + From<Asked> + 'static>(
    of: Of,
    share: f32,
    is_muted: bool,
    icon: Icon,
) -> Element<M> {
    let number = Number {
        value: f64::from(share.clamp(0.0, FULL)),
        least: 0.0,
        most: f64::from(FULL),
        step: 0.01,
        unit: "%",
        is_whole: false,
        is_slid: true,
        is_said_at_the_end: false,
    };
    let mute = Element::icon(
        if is_muted { Icon::Silent } else { icon },
        Some(M::from(Asked::Mute(of))),
    );

    Element::row(vec![
        mute.told(if is_muted { "Make it heard" } else { "Mute" }),
        Element::Slider(
            number,
            Rc::new(move |share| M::from(Asked::Put(of, share as f32))),
        ),
    ])
}
