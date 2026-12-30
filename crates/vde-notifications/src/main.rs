mod board;
mod error;
mod notice;
mod service;

use std::{
    process::ExitCode,
    sync::{Arc, mpsc::channel},
    thread,
};

use vde_core::Size;
use vde_toolkit::{
    App, Desk, Element, Place, Ready, Sign, Text, Tone, config::Settings, widgets::Icon,
};

use crate::{
    board::{Board, Why},
    error::Result,
    notice::{Notice, Share, Urgency},
};

struct Notifications {
    board: Arc<Board>,
    at_most: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Message {
    Changed,
    Dismiss(u32),
    Choose(u32, String),
}

impl App for Notifications {
    type Message = Message;

    fn title(&self) -> String {
        "Notifications".to_owned()
    }

    fn place(&self) -> Place {
        Place::Notices
    }

    fn size(&self) -> Size {
        Size {
            width: 380,
            height: 100,
        }
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let post = desk.post();

        self.board.tells(move || {
            post.send(Message::Changed);
        });
        desk.post().send(Message::Changed);
    }

    fn settled(&mut self, settings: &Settings, _: &mut Desk<Message>) {
        self.at_most = at_most(settings);
    }

    fn view(&self) -> Element<Message> {
        let notices = self.board.notices();
        let waiting = notices.len().saturating_sub(self.at_most);
        let more = (waiting > 0)
            .then(|| Element::card(Element::toned(format!("{waiting} more"), Tone::Faint)));

        Element::column(
            notices
                .iter()
                .take(self.at_most)
                .map(card_of)
                .chain(more)
                .collect(),
        )
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Changed => {}
            Message::Dismiss(id) => self.board.close(&[id], Why::Dismissed),
            Message::Choose(id, action) => self.board.choose(id, &action),
        }

        if self.board.notices().is_empty() {
            desk.close();
        }
    }
}

fn at_most(settings: &Settings) -> usize {
    settings.notifications.at_most.clamp(1, 20) as usize
}

fn answer_of(notice: &Notice, share: Share) -> Element<Message> {
    let icon = match notice.icon.as_str() {
        "audio-volume-muted" => Icon::Silent,
        "audio-volume-low" => Icon::Quiet,
        "audio-volume-high" => Icon::Loud,
        "microphone-sensitivity-muted" | "microphone-sensitivity-high" => Icon::Microphone,
        "display-brightness" => Icon::Sun,
        _ => Icon::Bell,
    };
    let sign = Element::Sign(Sign {
        icon,
        text: String::new(),
        tone: Tone::Plain,
        means: None,
        wheeled: None,
    });
    let named = Element::row(vec![
        Element::at_most(260.0, Element::text(&notice.summary)),
        Element::Spread,
        Element::toned(share.told(), Tone::Faint),
    ]);
    let told = Element::column(vec![named, Element::Progress(share.part())]);

    Element::card(Element::row(vec![sign, told]))
}

fn card_of(notice: &Notice) -> Element<Message> {
    if let Some(share) = notice.share.filter(|_| notice.is_passing) {
        return answer_of(notice, share);
    }

    let heading = Element::Prose(Text {
        text: if notice.summary.is_empty() {
            notice.program.clone()
        } else {
            notice.summary.clone()
        },
        tone: if notice.urgency == Urgency::Critical {
            Tone::Danger
        } else {
            Tone::Plain
        },
        is_bold: true,
        ..Text::default()
    });
    let dismiss = Element::icon(Icon::Close, Some(Message::Dismiss(notice.id)));
    let body = (!notice.body.is_empty()).then(|| Element::prose(&notice.body, Tone::Faint));
    let actions = (!notice.actions.is_empty()).then(|| {
        Element::row(
            notice
                .actions
                .iter()
                .map(|action| {
                    Element::button(&action.name, Message::Choose(notice.id, action.key.clone()))
                })
                .collect(),
        )
    });

    let picture = notice
        .picture
        .clone()
        .map(|picture| Element::Picture(picture, 32.0));

    let progress = notice.share.map(|share| Element::Progress(share.part()));

    Element::card(Element::column(
        std::iter::once(Element::row(
            picture.into_iter().chain([heading, dismiss]).collect(),
        ))
        .chain(body)
        .chain(progress)
        .chain(actions)
        .collect(),
    ))
}

fn main() -> ExitCode {
    vde_core::outcome("vde-notifications", done())
}

fn done() -> Result<()> {
    let ready = Ready::new()?;
    let (says, said) = channel();
    let board = Arc::new(Board::new(says));
    let wait_until_lost = ready.wait_until_lost();
    let watched = Arc::clone(&board);

    thread::spawn(move || {
        wait_until_lost();
        watched.is_lost();
    });
    service::offered(&board, said)?;

    loop {
        board.wait_for_a_notice()?;
        ready.run(Notifications {
            board: Arc::clone(&board),
            at_most: at_most(&ready.settings()),
        })?;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc::channel};

    use vde_toolkit::{App, Desk};

    use super::{Message, Notifications};
    use crate::{board::Board, notice::Notice};

    #[test]
    fn dismissing_one_notice_keeps_the_others() {
        let (says, _said) = channel();
        let board = Arc::new(Board::new(says));
        let [first, second] =
            ["First", "Second"].map(|summary| board.pin(Notice::new("", summary, "", &[]), 0).0);
        let mut shown = Notifications {
            board: Arc::clone(&board),
            at_most: 5,
        };

        shown.update(Message::Dismiss(first), &mut Desk::default());

        let left: Vec<u32> = board.notices().iter().map(|notice| notice.id).collect();

        assert_eq!(left, [second]);
    }
}
