use std::rc::Rc;

use vde_core::Picture;
use vde_widgets::Icon;

use crate::element::{Button, Drawn, Element, Text, Tone};

#[derive(Clone, Debug)]
pub struct Plea<M> {
    pub icon: Icon,
    pub picture: Option<Picture>,
    pub title: String,
    pub about: Vec<String>,
    pub within: Vec<Element<M>>,
    pub denies: (String, M),
    pub grants: (String, Option<M>),
}

impl<M: Clone> From<Plea<M>> for Element<M> {
    fn from(plea: Plea<M>) -> Self {
        const SIDE: f32 = 38.0;
        const ABOVE_THE_BUTTONS: f32 = 6.0;

        let sign = plea.picture.map_or_else(
            || sign_of(plea.icon, SIDE),
            |picture| Self::Picture(picture, SIDE),
        );
        let title = Self::Prose(Text {
            text: plea.title,
            is_bold: true,
            ..Text::default()
        });
        let about = plea
            .about
            .into_iter()
            .filter(|about| !about.is_empty())
            .map(|about| Self::prose(about, Tone::Faint));
        let told = Self::close(std::iter::once(title).chain(about).collect());
        let (denies, means) = plea.denies;
        let buttons = Self::row(vec![
            Self::button(denies, means),
            Self::Button(Button {
                text: plea.grants.0,
                icon: None,
                is_main: true,
                means: plea.grants.1,
            }),
        ]);

        Self::column(
            [Self::beside(vec![sign, told])]
                .into_iter()
                .chain(plea.within)
                .chain([Self::around(0.0, ABOVE_THE_BUTTONS, buttons)])
                .collect(),
        )
    }
}

fn sign_of<M>(icon: Icon, side: f32) -> Element<M> {
    const WITHIN: f32 = 20.0;

    Element::Drawn(Drawn {
        wide: Some(side),
        tall: side,
        draw: Rc::new(move |whole, on| {
            let (ink, ground) = (on.wear.accent, on.wear.lifted);
            let across = on.of(side);
            let round = vde_widgets::Rect {
                height: across,
                width: across,
                ..whole
            };

            on.fill(round, ground, across / 2.0);
            on.icon_within(round, WITHIN, icon, ink, ground);
        }),
    })
}
