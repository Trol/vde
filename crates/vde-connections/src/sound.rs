use std::rc::Rc;

use vde_core::Picture;
use vde_status::{Card, Device, Mixer, Of, Player, Sound, Way};
use vde_toolkit::{
    Element, Item, Leaf, Menus, Text, Tone,
    widgets::{Entry, Icon, Number, Size},
};

pub const NAME: &str = "sound";
const FULL: f32 = 1.0;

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
) -> Leaf<M> {
    const WIDE: f32 = 420.0;
    const TALLEST: f32 = 560.0;

    Leaf {
        view: Element::column(
            playing
                .into_iter()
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
    let mut parts = Vec::new();

    if let Some(sound) = sound {
        parts.extend(devices("Output", &sound.outputs, Of::Output, true));
        parts.extend(devices("Input", &sound.inputs, Of::Input, false));

        if !sound.players.is_empty() {
            parts.push(Element::Parting);
            parts.push(heading("Programs"));
        }

        for player in &sound.players {
            parts.extend(of_a_player(player, picture_of(player)));
        }
    } else {
        parts.push(Element::toned("No sound server is running", Tone::Faint));
    }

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

fn devices<M: Clone + From<Asked> + 'static>(
    name: &str,
    devices: &[Device],
    of: impl Fn(u32) -> Of,
    is_first: bool,
) -> Vec<Element<M>> {
    let Some(chosen) = devices.iter().find(|device| device.is_chosen) else {
        return Vec::new();
    };
    let mut parts = Vec::new();

    if !is_first {
        parts.push(Element::Parting);
    }

    parts.push(heading(name));

    if devices.len() > 1 {
        parts.push(Element::column(
            devices
                .iter()
                .map(|device| {
                    Element::Item(Item {
                        icon: None,
                        picture: None,
                        text: device.name.clone(),
                        tone: Tone::Plain,
                        about: String::new(),
                        is_chosen: device.is_chosen,
                        means: Some(M::from(Asked::Choose(of(device.index)))),
                        menu: None,
                    })
                })
                .collect(),
        ));
    } else {
        parts.push(Element::text(&chosen.name));
    }

    let of = of(chosen.index);

    parts.push(slider(of, chosen.share, chosen.is_muted));
    parts.extend(ways("Through", &chosen.ways, move |way| {
        Asked::Lead(of, way)
    }));
    parts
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
) -> [Element<M>; 2] {
    const SIDE: f32 = 20.0;

    let what = if player.about == player.program {
        String::new()
    } else {
        player.about.clone()
    };
    let name = picture
        .map(|picture| Element::Picture(picture, SIDE))
        .into_iter()
        .chain([
            Element::text(&player.program),
            Element::at_most(220.0, Element::toned(what, Tone::Faint)),
        ])
        .collect();

    [
        Element::row(name),
        slider(Of::Player(player.index), player.share, player.is_muted),
    ]
}

fn slider<M: Clone + From<Asked> + 'static>(of: Of, share: f32, is_muted: bool) -> Element<M> {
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
    let mute = Element::icon(icon_of(share, is_muted), Some(M::from(Asked::Mute(of))));

    Element::row(vec![
        mute.told(if is_muted { "Make it heard" } else { "Mute" }),
        Element::Slider(
            number,
            Rc::new(move |share| M::from(Asked::Put(of, share as f32))),
        ),
    ])
}

pub fn heading<M>(name: &str) -> Element<M> {
    Element::Text(Text {
        text: name.to_owned(),
        size: Size::Small,
        tone: Tone::Faint,
        is_bold: true,
    })
}
