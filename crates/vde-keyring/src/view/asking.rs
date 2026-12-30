use std::rc::Rc;

use vde_toolkit::{
    Dialog, Element, SecretTyping, Tone, Typing,
    widgets::{Icon, Size},
};

use crate::{
    app::{Asks, COPY_PASSWORD, COPY_PASSWORD_AGAIN, Keyring, Message, NEW_RING},
    parts::{View, button, dangerous, gap, main_button, prose},
    words,
};

const WIDE: f32 = 360.0;

fn dialog_of(title: &str, icon: Icon, view: Vec<View>) -> Dialog<Message> {
    Dialog {
        title: title.to_owned(),
        icon,
        view: Element::column(view),
        wide: WIDE,
        tall: 0.0,
        closed: Message::ClosesTheDialog,
    }
}

fn secret_field(
    key: &str,
    text: vde_core::Secret,
    unless_typed: &str,
    takes_the_keys: bool,
    typed: fn(vde_core::Secret) -> Message,
    entered: Option<Message>,
) -> View {
    Element::Secret(SecretTyping {
        key: key.to_owned(),
        text,
        unless_typed: unless_typed.to_owned(),
        icon: Some(Icon::Lock),
        takes_the_keys,
        is_wide: true,
        is_hidden: true,
        typed: Rc::new(typed),
        entered,
    })
}

fn said(text: impl Into<String>) -> View {
    prose(text, Size::Small, Tone::Faint)
}

fn cancel() -> View {
    button(vde_words::common::cancel(), Some(Message::ClosesTheDialog))
}

pub fn dialog(app: &Keyring) -> Option<Dialog<Message>> {
    let asking = app.asking.as_ref()?;

    Some(match asking {
        Asks::NewKeyring { name } => {
            let can_be_made = !name.trim().is_empty();
            let field = Element::Typing(Typing {
                key: NEW_RING.to_owned(),
                text: name.clone(),
                unless_typed: words::keyring_name().to_owned(),
                icon: None,
                takes_the_keys: true,
                is_wide: true,
                selects: None,
                typed: Rc::new(Message::NamedTheNewRing),
                entered: Some(Message::MakesTheRing),
            });

            dialog_of(
                words::new_keyring(),
                Icon::Key,
                vec![
                    field,
                    said(words::new_keyring_about()),
                    Element::answers(vec![
                        cancel(),
                        main_button(
                            words::make_keyring(),
                            can_be_made.then_some(Message::MakesTheRing),
                        ),
                    ]),
                ],
            )
        }

        Asks::RemoveKeyring { ring } => {
            let many = app
                .listed
                .rings
                .iter()
                .find(|known| known.id == *ring)
                .map_or(0, |known| known.items.len()) as u64;
            let about = if many == 0 {
                words::remove_the_empty_keyring_about().to_owned()
            } else {
                words::remove_the_keyring_about(many)
            };

            dialog_of(
                words::remove_keyring_title(),
                Icon::Trash,
                vec![
                    prose(
                        words::remove_the_keyring(app.called_ring(ring)),
                        Size::Plain,
                        Tone::Plain,
                    ),
                    said(about),
                    gap(2.0),
                    Element::answers(vec![
                        dangerous(
                            "remove-for-good",
                            Icon::Trash,
                            words::remove_for_good(),
                            Message::RemovesTheRing,
                        ),
                        main_button(words::keep_it(), Some(Message::ClosesTheDialog)),
                    ]),
                ],
            )
        }

        Asks::SaveACopy {
            first,
            second,
            do_differ,
        } => {
            let can_be_saved = !first.is_empty() && !second.is_empty();
            let mut all = vec![
                said(words::save_a_copy_about()),
                secret_field(
                    COPY_PASSWORD,
                    first.clone(),
                    words::copy_password(),
                    true,
                    Message::TypedTheFirst,
                    Some(Message::SavesTheCopy),
                ),
                secret_field(
                    COPY_PASSWORD_AGAIN,
                    second.clone(),
                    words::once_more(),
                    false,
                    Message::TypedTheSecond,
                    Some(Message::SavesTheCopy),
                ),
            ];

            if *do_differ {
                all.push(prose(
                    words::the_passwords_differ(),
                    Size::Small,
                    Tone::Danger,
                ));
            }

            all.push(Element::answers(vec![
                cancel(),
                main_button(
                    words::save_ellipsis(),
                    can_be_saved.then_some(Message::SavesTheCopy),
                ),
            ]));
            dialog_of(words::save_a_copy_title(), Icon::Save, all)
        }

        Asks::BringBack {
            from,
            password,
            problem,
            is_working,
        } => {
            let file = from
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let can_be_brought = !password.is_empty() && !is_working;
            let mut all = vec![
                said(words::bring_back_about(file)),
                secret_field(
                    COPY_PASSWORD,
                    password.clone(),
                    words::password(),
                    true,
                    Message::TypedTheCopyPassword,
                    Some(Message::BringsTheCopyBack),
                ),
            ];

            if let Some(problem) = problem {
                all.push(prose(problem.to_string(), Size::Small, Tone::Danger));
            }

            all.push(Element::answers(vec![
                cancel(),
                main_button(
                    words::bring_back(),
                    can_be_brought.then_some(Message::BringsTheCopyBack),
                ),
            ]));
            dialog_of(words::bring_back_title(), Icon::Upload, all)
        }
    })
}
