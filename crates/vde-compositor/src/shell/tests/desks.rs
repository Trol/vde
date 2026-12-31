use vde_wm::WindowId;
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, event_created_child, protocol::wl_output::WlOutput,
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1, State},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};

use super::{Desk, Heard, LEFT, screen, watcher::watching};

#[derive(Debug)]
pub struct Page {
    pub raw: ExtWorkspaceHandleV1,
    name: String,
    state: State,
}

#[derive(Debug)]
pub struct Group {
    raw: ExtWorkspaceGroupHandleV1,
    outputs: usize,
    pages: Vec<ExtWorkspaceHandleV1>,
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        raw: &ExtWorkspaceGroupHandleV1,
        event: ext_workspace_group_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let at = heard
            .groups
            .iter()
            .position(|group| group.raw == *raw)
            .unwrap();
        let group = &mut heard.groups[at];

        match event {
            ext_workspace_group_handle_v1::Event::OutputEnter { .. } => group.outputs += 1,
            ext_workspace_group_handle_v1::Event::OutputLeave { .. } => group.outputs -= 1,

            ext_workspace_group_handle_v1::Event::WorkspaceEnter { workspace } => {
                group.pages.push(workspace);
            }

            ext_workspace_group_handle_v1::Event::WorkspaceLeave { workspace } => {
                group.pages.retain(|page| *page != workspace);
            }

            ext_workspace_group_handle_v1::Event::Removed => {
                heard.groups.remove(at);
            }

            _ => {}
        }
    }
}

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

            ext_workspace_manager_v1::Event::WorkspaceGroup { workspace_group } => {
                heard.groups.push(Group {
                    raw: workspace_group,
                    outputs: 0,
                    pages: Vec::new(),
                });
            }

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

    desk.shell.has_desks(3, false);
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

    desk.shell.has_desks(1, false);
    desk.talk(&mut bar);

    assert_eq!(bar.heard.pages.len(), 1);
    assert_eq!(desk.areas().len(), 1);
}

#[test]
fn a_window_goes_along_to_another_desktop_and_the_panel_brings_the_person_back() {
    let mut desk = Desk::new();

    desk.shell.has_desks(3, false);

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

    desk.shell.go_to_the_desk(2, "");

    assert_eq!(desk.areas().len(), 1);
}

fn with_two_screens_apart() -> Desk {
    let mut desk = Desk::new();

    desk.shell
        .show_on(vec![screen("DP-1", 1.0), screen("DP-2", 1.0)]);
    desk.shell.has_desks(3, true);
    desk
}

#[test]
fn a_bar_is_told_of_the_desktops_of_each_screen_where_they_stand_apart() {
    let mut desk = with_two_screens_apart();

    let mut bar = desk.enter();

    let _outputs: [WlOutput; 2] = [bar.global(), bar.nth_global(1)];
    let manager: ExtWorkspaceManagerV1 = bar.global();

    desk.talk(&mut bar);

    let active = |bar: &super::Program| -> Vec<Option<usize>> {
        bar.heard
            .groups
            .iter()
            .map(|group| {
                group.pages.iter().position(|raw| {
                    bar.heard
                        .pages
                        .iter()
                        .any(|page| page.raw == *raw && page.state == State::Active)
                })
            })
            .collect()
    };

    assert_eq!(active(&bar), [Some(0), Some(0)]);
    assert!(bar.heard.groups.iter().all(|group| group.outputs == 1));

    bar.heard.groups[1].pages[2].activate();
    manager.commit();
    desk.talk(&mut bar);

    assert_eq!(active(&bar), [Some(0), Some(2)]);

    desk.shell.has_desks(3, false);
    desk.talk(&mut bar);

    assert_eq!(active(&bar), [Some(0)]);
    assert_eq!(bar.heard.pages.len(), 3);
    assert_eq!(bar.heard.groups[0].outputs, 2);
}

#[test]
fn the_screen_the_pointer_is_on_goes_to_another_desktop_and_the_other_one_stays() {
    let mut desk = with_two_screens_apart();

    let mut program = desk.enter();
    let mut panel = watching(&mut desk);

    desk.point_at(500, 400);
    program.named(&mut desk, "First");
    desk.point_at(1500, 400);
    program.named(&mut desk, "Second");
    desk.shell.step_the_desk(false, false);
    desk.talk(&mut panel);

    let told = |panel: &super::Program, screen: &str| panel.heard.desks_of[screen];

    assert_eq!(told(&panel, "DP-1"), [3, 1, 0]);
    assert_eq!(told(&panel, "DP-2"), [3, 2, 0]);
    assert_eq!(desk.areas().len(), 1);
    assert_eq!(desk.focused(), "First");

    desk.shell.go_straight_to(2, true);
    desk.talk(&mut panel);

    assert_eq!(told(&panel, "DP-1"), [3, 3, 0]);
    assert_eq!(told(&panel, "DP-2"), [3, 2, 0]);
    assert_eq!(desk.focused(), "First");

    panel.heard.windows[1].raw().activate();
    desk.talk(&mut panel);

    assert_eq!(told(&panel, "DP-2"), [3, 1, 0]);
    assert_eq!(told(&panel, "DP-1"), [3, 3, 0]);
    assert_eq!(desk.areas().len(), 2);
}

#[test]
fn a_window_dragged_to_a_screen_with_another_desktop_stays_seen_all_the_way() {
    let mut desk = with_two_screens_apart();

    let mut program = desk.enter();

    desk.point_at(500, 400);

    let pane = program.opened(&mut desk, 300, 200);

    desk.shell.go_to_the_desk(2, "DP-2");
    desk.press(LEFT);
    desk.talk(&mut program);
    pane.toplevel._move(&program.global(), 0);
    desk.talk(&mut program);

    for x in [700, 900, 1100, 1300, 1500] {
        desk.point_at(x, 400);

        assert_eq!(desk.areas().len(), 1, "{x}");
    }

    desk.release(LEFT);

    let window = desk.shell.desktop.latest_first()[0].0;

    assert_eq!(desk.shell.desktop.desk_of(window), Some(2));

    desk.shell.step_the_desk(true, false);

    assert!(desk.areas().is_empty());
}
