use vde_core::Picture;
use vde_widgets::{Icon, Size};

use crate::element::{Button, Element, Text, Tone};

#[derive(Clone, Debug)]
pub struct News<M> {
    pub picture: Option<Picture>,
    pub title: String,
    pub is_urgent: bool,
    pub told: String,
    pub body: String,
    pub share: Option<f32>,
    pub actions: Vec<(String, M)>,
    pub dismissed: M,
}

impl<M: Clone> From<News<M>> for Element<M> {
    fn from(news: News<M>) -> Self {
        const SIDE: f32 = 32.0;
        const ABOVE_THE_ACTIONS: f32 = 6.0;

        let title = Self::Prose(Text {
            text: news.title,
            tone: if news.is_urgent {
                Tone::Danger
            } else {
                Tone::Plain
            },
            is_bold: true,
            ..Text::default()
        });
        let told = Self::Text(Text {
            text: news.told,
            size: Size::Small,
            tone: Tone::Faint,
            is_bold: false,
        });

        let head = Self::beside(vec![
            title,
            told,
            Self::icon(Icon::Close, Some(news.dismissed)).told("Clear it"),
        ]);
        let body = (!news.body.is_empty()).then(|| Self::prose(news.body, Tone::Faint));
        let share = news.share.map(Self::Progress);
        let actions = (!news.actions.is_empty()).then(|| {
            let buttons = news
                .actions
                .into_iter()
                .enumerate()
                .map(|(place, (name, means))| {
                    Self::Button(Button {
                        text: name,
                        icon: None,
                        is_main: place == 0,
                        means: Some(means),
                    })
                });

            Self::around(0.0, ABOVE_THE_ACTIONS, Self::row(buttons.collect()))
        });

        let told = Self::close(
            std::iter::once(head)
                .chain(body)
                .chain(share)
                .chain(actions)
                .collect(),
        );
        let picture = news.picture.map(|picture| Self::Picture(picture, SIDE));

        Self::card(Self::beside(picture.into_iter().chain([told]).collect()))
    }
}
