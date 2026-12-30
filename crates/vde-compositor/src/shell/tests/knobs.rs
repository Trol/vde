use vde_input::Knob;
use vde_protocol::client::{
    vde_knobs_v1::{self, VdeKnobsV1},
    vde_shell_v1::VdeShellV1,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

use super::{Desk, Heard, parts::PART};

impl Dispatch<VdeKnobsV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &VdeKnobsV1,
        event: vde_knobs_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            vde_knobs_v1::Event::Pressed {
                knob: WEnum::Value(knob),
            } => heard.turned.push((knob, true)),
            vde_knobs_v1::Event::Released {
                knob: WEnum::Value(knob),
            } => heard.turned.push((knob, false)),
            _ => {}
        }
    }
}

#[test]
fn a_knob_is_turned_only_while_a_part_listens() {
    let mut desk = Desk::new();

    let mut panel = desk.let_in(PART);

    assert!(!desk.shell.is_turned(Knob::Louder, true));

    let knobs = panel.global::<VdeShellV1>().get_knobs(&panel.handle, ());

    desk.talk(&mut panel);

    assert!(desk.shell.is_turned(Knob::Louder, true));
    assert!(desk.shell.is_turned(Knob::Louder, false));

    desk.talk(&mut panel);

    assert_eq!(
        panel.heard.turned,
        [
            (vde_knobs_v1::Knob::Louder, true),
            (vde_knobs_v1::Knob::Louder, false)
        ]
    );

    knobs.destroy();
    desk.talk(&mut panel);

    assert!(!desk.shell.is_turned(Knob::Louder, true));
}
