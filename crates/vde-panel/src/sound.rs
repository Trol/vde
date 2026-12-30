use std::rc::Rc;

use vde_core::Picture;
use vde_status::{Device, Of, Player, Sound};
use vde_toolkit::{
    Element, Item, Leaf, Text, Tone,
    widgets::{Icon, Number, Size},
};

use crate::Message;

pub const NAME: &str = "sound";
const FULL: f32 = 1.0;

pub fn leaf(
    sound: Option<&Sound>,
    picture_of: impl Fn(&Player) -> Option<Picture>,
) -> Leaf<Message> {
    const WIDE: f32 = 360.0;
    const TALLEST: f32 = 560.0;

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

    Leaf {
        view: Element::column(parts),
        wide: WIDE,
        tallest: TALLEST,
    }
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

fn devices(
    name: &str,
    devices: &[Device],
    of: impl Fn(u32) -> Of,
    is_first: bool,
) -> Vec<Element<Message>> {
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
                        means: Some(Message::ChooseSound(of(device.index))),
                        menu: None,
                    })
                })
                .collect(),
        ));
    } else {
        parts.push(Element::text(&chosen.name));
    }

    parts.push(slider(of(chosen.index), chosen.share, chosen.is_muted));
    parts
}

fn of_a_player(player: &Player, picture: Option<Picture>) -> [Element<Message>; 2] {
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

fn slider(of: Of, share: f32, is_muted: bool) -> Element<Message> {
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
    let mute = Element::icon(icon_of(share, is_muted), Some(Message::Mute(of)));

    Element::row(vec![
        mute.told(if is_muted { "Make it heard" } else { "Mute" }),
        Element::Slider(
            number,
            Rc::new(move |share| Message::PutSound(of, share as f32)),
        ),
    ])
}

pub fn heading(name: &str) -> Element<Message> {
    Element::Text(Text {
        text: name.to_owned(),
        size: Size::Small,
        tone: Tone::Faint,
        is_bold: true,
    })
}
