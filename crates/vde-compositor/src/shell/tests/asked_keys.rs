use vde_protocol::client::{
    vde_asked_keys_v1::{self, VdeAskedKeysV1},
    vde_shell_v1::VdeShellV1,
};
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::{Desk, Heard, parts::PART};

#[derive(Debug, PartialEq, Eq)]
pub struct Asked {
    id: String,
    is_pressed: bool,
    has_a_token: bool,
}

impl Dispatch<VdeAskedKeysV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &VdeAskedKeysV1,
        event: vde_asked_keys_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let vde_asked_keys_v1::Event::Struck {
            id,
            is_pressed,
            token,
            ..
        } = event
        {
            heard.asked_keys.push(Asked {
                id,
                is_pressed: is_pressed != 0,
                has_a_token: !token.is_empty(),
            });
        }
    }
}

fn struck(id: &str, is_pressed: bool) -> Asked {
    Asked {
        id: id.to_owned(),
        is_pressed,
        has_a_token: is_pressed,
    }
}

#[test]
fn a_key_is_told_only_to_a_program_that_listens_and_is_let_go_of_by_the_lock() {
    let mut desk = Desk::new();

    let mut portal = desk.let_in(PART);

    let keys = portal
        .global::<VdeShellV1>()
        .get_asked_keys(&portal.handle, ());

    desk.talk(&mut portal);

    assert!(!desk.shell.strikes_for("talk", "push", true));

    keys.listens("talk".to_owned(), "push".to_owned());
    desk.talk(&mut portal);

    assert!(desk.shell.strikes_for("talk", "push", true));
    assert!(desk.shell.strikes_for("talk", "push", false));
    assert!(!desk.shell.strikes_for("talk", "push", false));
    assert!(!desk.shell.strikes_for("other", "push", true));
    assert!(desk.shell.strikes_for("talk", "push", true));

    desk.shell.let_go_of_keys();
    desk.talk(&mut portal);

    assert_eq!(
        portal.heard.asked_keys,
        [
            struck("push", true),
            struck("push", false),
            struck("push", true),
            struck("push", false),
        ]
    );

    keys.listens_no_more("talk".to_owned());
    desk.talk(&mut portal);

    assert!(!desk.shell.strikes_for("talk", "push", true));
}
