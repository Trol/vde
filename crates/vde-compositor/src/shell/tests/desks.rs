use vde_wm::WindowId;
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop, event_created_child,
    protocol::wl_output::WlOutput,
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1,
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1, State},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};

use super::{Desk, Heard, watcher::watching};

#[derive(Debug)]
pub struct Page {
    pub raw: ExtWorkspaceHandleV1,
    name: String,
    state: State,
}

delegate_noop!(Heard: ignore ExtWorkspaceGroupHandleV1);

impl Dispatch<ExtWorkspaceManagerV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_manager_v1::Event::Workspace { workspace } => heard.pages.push(Page {
                raw: workspace,
                name: String::new(),
                state: State::empty(),
            }),

            ext_workspace_manager_v1::Event::Finished => heard.over.push("desktops"),
            _ => {}
        }
    }

    event_created_child!(Self, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
    ]);
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        raw: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let at = heard
            .pages
            .iter()
            .position(|page| page.raw == *raw)
            .unwrap();

        match event {
            ext_workspace_handle_v1::Event::Name { name } => heard.pages[at].name = name,

            ext_workspace_handle_v1::Event::State {
                state: WEnum::Value(state),
            } => heard.pages[at].state = state,

            ext_workspace_handle_v1::Event::Removed => {
                heard.pages.remove(at);
            }

            _ => {}
        }
    }
}

#[test]
fn a_bar_of_any_kind_shows_the_desktops_and_goes_to_another() {
    let mut desk = Desk::new();

    let mut program = desk.enter();
    let mut bar = desk.enter();

    program.opened(&mut desk, 200, 100);

    let _output: WlOutput = bar.global();
    let manager: ExtWorkspaceManagerV1 = bar.global();

    desk.talk(&mut bar);

    let told = |bar: &super::Program| -> Vec<(String, State)> {
        bar.heard
            .pages
            .iter()
            .map(|page| (page.name.clone(), page.state))
            .collect()
    };

    assert_eq!(told(&bar), [("Desktop 1".to_owned(), State::Active)]);

    desk.shell.has_desks(3);
    desk.talk(&mut bar);

    assert_eq!(bar.heard.pages.len(), 3);

    bar.heard.pages[2].raw.activate();
    desk.talk(&mut bar);

    assert_eq!(desk.areas().len(), 1);

    manager.commit();
    desk.talk(&mut bar);

    assert!(desk.areas().is_empty());
    assert_eq!(bar.heard.pages[2].state, State::Active);
    assert_eq!(bar.heard.pages[0].state, State::empty());

    desk.shell.has_desks(1);
    desk.talk(&mut bar);

    assert_eq!(bar.heard.pages.len(), 1);
    assert_eq!(desk.areas().len(), 1);
}

#[test]
fn a_window_goes_along_to_another_desktop_and_the_panel_brings_the_person_back() {
    let mut desk = Desk::new();

    desk.shell.has_desks(3);

    let mut program = desk.enter();
    let mut panel = watching(&mut desk);

    program.named(&mut desk, "First");
    program.named(&mut desk, "Second");
    desk.shell.step_the_desk(false, true);
    desk.talk(&mut panel);

    let desks = |panel: &super::Program| -> Vec<(u32, bool)> {
        panel.heard.windows.iter().map(|told| told.desk()).collect()
    };

    assert_eq!(panel.heard.desks, [3, 2, 0]);
    assert_eq!(desks(&panel), [(1, false), (2, true)]);
    assert_eq!(desk.areas().len(), 1);

    panel.heard.windows[0].raw().activate();
    desk.talk(&mut panel);

    assert_eq!(panel.heard.desks, [3, 1, 0]);

    panel.heard.windows[1].raw().send(0);
    desk.talk(&mut panel);

    assert_eq!(desks(&panel), [(1, true), (0, true)]);
    assert_eq!(desk.areas().len(), 2);

    let second = desk.shell.desktop.latest_first()[1].0;

    assert_ne!(second, WindowId::default());

    desk.shell.go_to_the_desk(2);

    assert_eq!(desk.areas().len(), 1);
}
