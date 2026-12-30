use std::process::ExitCode;

use vde_toolkit::{App, Element};

#[derive(Default)]
struct Notifications {
    shown: Vec<Notification>,
}

struct Notification {
    id: u32,
    summary: String,
}

enum Message {
    Dismiss(u32),
}

impl App for Notifications {
    type Message = Message;

    fn title(&self) -> String {
        "Notifications".to_owned()
    }

    fn view(&self) -> Element<Message> {
        Element::Column(
            self.shown
                .iter()
                .map(|shown| {
                    Element::Row(vec![
                        Element::label(&shown.summary),
                        Element::button("Dismiss", Message::Dismiss(shown.id)),
                    ])
                })
                .collect(),
        )
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Dismiss(id) => self.shown.retain(|shown| shown.id != id),
        }
    }
}

fn main() -> ExitCode {
    vde_core::outcome(
        "vde-notifications",
        vde_toolkit::run(Notifications::default()),
    )
}

#[cfg(test)]
mod tests {
    use vde_toolkit::App;

    use super::{Message, Notification, Notifications};

    #[test]
    fn dismissing_one_notification_keeps_the_others() {
        let mut notifications = Notifications {
            shown: [1, 2]
                .map(|id| Notification {
                    id,
                    summary: id.to_string(),
                })
                .into(),
        };

        notifications.update(Message::Dismiss(1));

        let left: Vec<u32> = notifications.shown.iter().map(|shown| shown.id).collect();

        assert_eq!(left, [2]);
    }
}
