use vde_status::{Play, Playing};
use vde_toolkit::{Element, Tone, widgets::Icon};

use crate::{
    Message,
    faces::{Drawing, Faces},
};

pub fn cover_of(playing: &Playing) -> Option<Drawing> {
    Some(Drawing {
        name: playing.cover.clone()?,
        folder: None,
    })
}

pub fn card(playing: &Playing, faces: Option<&Faces>) -> Element<Message> {
    const SIDE: f32 = 56.0;
    const WIDEST: f32 = 230.0;

    let cover = faces.and_then(|faces| {
        cover_of(playing)
            .and_then(|cover| faces.drawn(&cover))
            .or_else(|| faces.of(playing.icon.as_deref()?)?.picture.clone())
    });
    let by = if playing.by.is_empty() && playing.title != playing.program {
        &playing.program
    } else {
        &playing.by
    };
    let told = Element::column(vec![
        Element::at_most(WIDEST, Element::text(&playing.title)),
        Element::at_most(WIDEST, Element::toned(by, Tone::Faint)),
    ]);
    let button = |icon, play, can: bool, told: &str| {
        let means = can.then(|| Message::Play(playing.player.clone(), play));

        Element::icon(icon, means).told(told)
    };
    let (icon, says) = if playing.is_playing {
        (Icon::Pause, "Pause")
    } else {
        (Icon::Play, "Play")
    };

    let row = cover
        .map(|cover| Element::Picture(cover, SIDE))
        .into_iter()
        .chain([
            told,
            Element::Spread,
            button(
                Icon::Previous,
                Play::Previous,
                playing.has_a_previous,
                "The one before",
            ),
            button(icon, Play::PlayOrPause, true, says),
            button(Icon::Next, Play::Next, playing.has_a_next, "The next one"),
        ])
        .collect();

    Element::card(Element::row(row))
}
