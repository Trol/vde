use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::administrator::Administrator;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Offered {
    #[default]
    Everybody,
    OutsideSandboxes,
    Nobody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Needed,
    Harmless,
    Power,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protocol {
    pub interface: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WithoutEffect {
    Unknown,
    Needed,
}

#[derive(Debug, Default)]
pub struct Permitted {
    pub person: BTreeMap<String, Offered>,
    pub administrator: Administrator,
}

const fn power(interface: &'static str, name: &'static str, about: &'static str) -> Protocol {
    Protocol {
        interface,
        name,
        about,
        kind: Kind::Power,
    }
}

const fn harmless(interface: &'static str, name: &'static str, about: &'static str) -> Protocol {
    Protocol {
        interface,
        name,
        about,
        kind: Kind::Harmless,
    }
}

const fn needed(interface: &'static str, name: &'static str, about: &'static str) -> Protocol {
    Protocol {
        interface,
        name,
        about,
        kind: Kind::Needed,
    }
}

pub const PROTOCOLS: [Protocol; 58] = [
    power(
        "ext_image_copy_capture_manager_v1",
        "Pictures of the screen",
        "Takes pictures and films of screens and windows.",
    ),
    power(
        "zwlr_screencopy_manager_v1",
        "Pictures of the screen, the older way",
        "Takes pictures of screens, as older tools do.",
    ),
    power(
        "ext_output_image_capture_source_manager_v1",
        "Screens to be captured",
        "Names a whole screen for pictures and films.",
    ),
    power(
        "ext_foreign_toplevel_image_capture_source_manager_v1",
        "Windows to be captured",
        "Names one window of another program for pictures and films.",
    ),
    power(
        "ext_foreign_toplevel_list_v1",
        "List of windows",
        "Reads which windows are open, with their titles and programs.",
    ),
    power(
        "ext_data_control_manager_v1",
        "Clipboard at any time",
        "Reads and replaces what was copied without being typed into.",
    ),
    power(
        "zwlr_data_control_manager_v1",
        "Clipboard at any time, the older way",
        "Reads and replaces what was copied, as older tools do.",
    ),
    power(
        "zwlr_foreign_toplevel_manager_v1",
        "Control of windows",
        "Lists the windows of other programs, raises, hides and closes them.",
    ),
    power(
        "zwlr_virtual_pointer_manager_v1",
        "Steering the pointer",
        "Moves the pointer and clicks in any program.",
    ),
    power(
        "zwlr_layer_shell_v1",
        "Lying over the desktop",
        "Puts panels, covers and overlays above or below all windows.",
    ),
    power(
        "ext_session_lock_manager_v1",
        "Locking the screen",
        "Locks the session and draws its lock screen.",
    ),
    power(
        "zwlr_output_manager_v1",
        "Arranging the screens",
        "Changes the size, place and scale of screens.",
    ),
    power(
        "zwlr_output_power_manager_v1",
        "Darkening the screens",
        "Turns screens dark and wakes them.",
    ),
    power(
        "zwp_input_method_manager_v2",
        "Input methods",
        "Writes into text fields and reads what is typed there, as for Chinese.",
    ),
    power(
        "zwp_virtual_keyboard_manager_v1",
        "Typing into programs",
        "Types into any program, as keyboards on the screen do.",
    ),
    power(
        "ext_workspace_manager_v1",
        "Desktops",
        "Lists the desktops and goes from one to another.",
    ),
    harmless(
        "zwp_primary_selection_device_manager_v1",
        "Paste by middle click",
        "Shares what is marked with the program that is typed into.",
    ),
    harmless(
        "zwp_keyboard_shortcuts_inhibit_manager_v1",
        "Keys of the desktop",
        "Gets all keys until Super+Escape, as virtual machines do.",
    ),
    harmless(
        "zwp_text_input_manager_v3",
        "Text fields for input methods",
        "Lets an input method write into its own text fields.",
    ),
    harmless(
        "zwp_pointer_constraints_v1",
        "Holding the pointer",
        "Keeps the pointer in a window, as games do.",
    ),
    harmless(
        "zwp_relative_pointer_manager_v1",
        "Movement of the mouse",
        "Hears how far the mouse moved, as games do.",
    ),
    harmless(
        "wp_pointer_warp_v1",
        "Moving the pointer",
        "Puts the pointer elsewhere within its own window.",
    ),
    harmless(
        "zwp_pointer_gestures_v1",
        "Gestures on the touchpad",
        "Hears pinches and swipes.",
    ),
    harmless(
        "zwp_idle_inhibit_manager_v1",
        "Keeping screens lit",
        "Keeps the screens from going dark while a window is seen.",
    ),
    harmless(
        "ext_idle_notifier_v1",
        "Knowing that nobody is here",
        "Is told once keys and pointer have rested for a while.",
    ),
    harmless(
        "xdg_activation_v1",
        "Coming to the front",
        "Asks for a window to be raised or marked.",
    ),
    harmless(
        "xdg_toplevel_icon_manager_v1",
        "Icons of windows",
        "Gives its own windows an icon.",
    ),
    harmless("xdg_system_bell_v1", "The bell", "Rings for attention."),
    harmless(
        "xdg_wm_dialog_v1",
        "Dialogs",
        "Says that a dialog has to be answered first.",
    ),
    harmless(
        "zxdg_exporter_v2",
        "Lending a window",
        "Lets another program lay its dialog over a window.",
    ),
    harmless(
        "zxdg_importer_v2",
        "Using a lent window",
        "Lays a dialog over a window of another program.",
    ),
    harmless(
        "xdg_toplevel_drag_manager_v1",
        "Tabs dragged into windows",
        "Moves a window along with what is dragged.",
    ),
    harmless(
        "zxdg_decoration_manager_v1",
        "Title bars by the desktop",
        "Leaves the title bar to be drawn by the desktop.",
    ),
    harmless(
        "zxdg_output_manager_v1",
        "Places of the screens",
        "Is told where each screen stands.",
    ),
    harmless(
        "wp_cursor_shape_manager_v1",
        "Shapes of the pointer",
        "Asks for one of the desktop's own pointers.",
    ),
    harmless(
        "wp_viewporter",
        "Scaled pictures",
        "Shows a picture cut or stretched.",
    ),
    harmless(
        "wp_fractional_scale_manager_v1",
        "Sharp text between sizes",
        "Is told of scales such as 125 %.",
    ),
    harmless(
        "wp_color_manager_v1",
        "Colours and HDR",
        "Says which colours a picture is in.",
    ),
    harmless(
        "wp_presentation",
        "When a picture was seen",
        "Is told when each picture reached the screen.",
    ),
    harmless(
        "wp_fifo_manager_v1",
        "Waiting for the screen",
        "Has each picture wait until the one before it was shown.",
    ),
    harmless(
        "wp_commit_timing_manager_v1",
        "Pictures at a time",
        "Has a picture shown no sooner than a named moment.",
    ),
    harmless(
        "wp_content_type_manager_v1",
        "What a window shows",
        "Says whether it is a film, a photo or a game.",
    ),
    harmless(
        "wp_alpha_modifier_v1",
        "Fading",
        "Shows a surface partly seen through.",
    ),
    harmless(
        "wp_tearing_control_manager_v1",
        "Tearing",
        "Has a game's pictures shown before the screen is ready.",
    ),
    harmless(
        "wp_single_pixel_buffer_manager_v1",
        "Areas of one colour",
        "Fills a surface without a picture of its size.",
    ),
    harmless(
        "wp_linux_drm_syncobj_manager_v1",
        "Explicit sync",
        "Says when the graphics card is done with a picture.",
    ),
    needed(
        "wl_compositor",
        "Surfaces",
        "What every window is drawn on.",
    ),
    needed(
        "wl_subcompositor",
        "Parts of surfaces",
        "Surfaces laid within a window, which browsers draw with.",
    ),
    needed(
        "wl_shm",
        "Pictures in memory",
        "How pictures reach the screen without the graphics card.",
    ),
    needed(
        "zwp_linux_dmabuf_v1",
        "Pictures of the graphics card",
        "How pictures drawn by the graphics card reach the screen.",
    ),
    needed("xdg_wm_base", "Windows", "What makes a surface a window."),
    needed(
        "wl_seat",
        "Keyboard and pointer",
        "What is typed and pointed at.",
    ),
    needed("wl_output", "Screens", "Which screens there are."),
    needed(
        "wl_data_device_manager",
        "Clipboard and drops",
        "Copy, paste and drag, for the program that is typed into.",
    ),
    needed(
        "wp_security_context_manager_v1",
        "Sandboxes",
        "Gives a sandbox a door of its own, without which it comes in with more rights.",
    ),
    needed(
        "vde_shell_v1",
        "VDE's own shell",
        "What the parts of the desktop speak, offered to them alone.",
    ),
    needed(
        "vde_x11_v1",
        "Windows of X11 programs",
        "What VDE's window manager for X11 speaks, offered to it alone.",
    ),
    needed(
        "xwayland_shell_v1",
        "Pictures of X11 programs",
        "How the X server says which picture is which window, offered to it alone.",
    ),
];

impl Protocol {
    pub fn named(interface: &str) -> Option<&'static Self> {
        PROTOCOLS
            .iter()
            .find(|protocol| protocol.interface == interface)
    }

    pub const fn usually_offered(&self) -> Offered {
        match self.kind {
            Kind::Power => Offered::OutsideSandboxes,
            Kind::Needed | Kind::Harmless => Offered::Everybody,
        }
    }

    pub const fn choices(&self) -> &'static [Offered] {
        match self.kind {
            Kind::Needed => &[],
            Kind::Harmless => &[
                Offered::Everybody,
                Offered::OutsideSandboxes,
                Offered::Nobody,
            ],
            Kind::Power => &[Offered::OutsideSandboxes, Offered::Nobody],
        }
    }
}

impl Permitted {
    pub fn offered(&self, protocol: &Protocol) -> Offered {
        let usual = protocol.usually_offered();

        if protocol.kind == Kind::Needed {
            return usual;
        }

        let wished = self
            .person
            .get(protocol.interface)
            .copied()
            .unwrap_or_default();

        usual.max(wished).max(self.administrator.offered(protocol))
    }
}

pub fn without_effect(
    rules: &BTreeMap<String, Offered>,
) -> impl Iterator<Item = (&str, WithoutEffect)> {
    rules.keys().filter_map(|interface| {
        let why = match Protocol::named(interface) {
            None => WithoutEffect::Unknown,
            Some(protocol) if protocol.kind == Kind::Needed => WithoutEffect::Needed,
            Some(_) => return None,
        };

        Some((interface.as_str(), why))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{Kind, Offered, PROTOCOLS, Permitted, Protocol, WithoutEffect, without_effect};
    use crate::administrator::Administrator;

    fn rules(named: &[(&str, Offered)]) -> BTreeMap<String, Offered> {
        named
            .iter()
            .map(|(interface, offered)| ((*interface).to_owned(), *offered))
            .collect()
    }

    fn known(interface: &str) -> &'static Protocol {
        Protocol::named(interface).unwrap()
    }

    #[test]
    fn every_protocol_is_named_once_and_said_in_a_sentence() {
        let interfaces: BTreeSet<&str> = PROTOCOLS.iter().map(|known| known.interface).collect();
        let names: BTreeSet<&str> = PROTOCOLS.iter().map(|known| known.name).collect();

        assert_eq!(interfaces.len(), PROTOCOLS.len());
        assert_eq!(names.len(), PROTOCOLS.len());
        assert!(PROTOCOLS.iter().all(|known| known.about.ends_with('.')));
    }

    #[test]
    fn nothing_said_is_as_it_always_was_and_no_word_gives_a_sandbox_a_power() {
        let said = Permitted {
            person: rules(&[("zwlr_layer_shell_v1", Offered::Everybody)]),
            administrator: Administrator::Ruled(rules(&[(
                "ext_data_control_manager_v1",
                Offered::Everybody,
            )])),
        };

        for protocol in PROTOCOLS {
            let usual = if protocol.kind == Kind::Power {
                Offered::OutsideSandboxes
            } else {
                Offered::Everybody
            };

            assert_eq!(Permitted::default().offered(&protocol), usual);
            assert_eq!(said.offered(&protocol), usual, "{}", protocol.interface);
        }
    }

    #[test]
    fn the_stricter_of_the_person_and_the_administrator_holds() {
        const FIFO: &str = "wp_fifo_manager_v1";

        let words = [
            Offered::Everybody,
            Offered::OutsideSandboxes,
            Offered::Nobody,
        ];

        for person in words {
            for administrator in words {
                let permitted = Permitted {
                    person: rules(&[(FIFO, person)]),
                    administrator: Administrator::Ruled(rules(&[(FIFO, administrator)])),
                };

                assert_eq!(
                    permitted.offered(known(FIFO)),
                    person.max(administrator),
                    "{person:?} and {administrator:?}"
                );
            }
        }
    }

    #[test]
    fn what_cannot_be_done_without_is_not_turned_off_and_said_to_be_named_for_nothing() {
        let named = rules(&[
            ("wl_compositor", Offered::Nobody),
            ("wp_security_context_manager_v1", Offered::Nobody),
            ("no_such_protocol_v1", Offered::Nobody),
            ("wp_fifo_manager_v1", Offered::Nobody),
        ]);
        let permitted = Permitted {
            person: named.clone(),
            administrator: Administrator::Ruled(named.clone()),
        };

        for interface in ["wl_compositor", "wp_security_context_manager_v1"] {
            assert_eq!(permitted.offered(known(interface)), Offered::Everybody);
            assert!(known(interface).choices().is_empty());
        }

        assert_eq!(
            without_effect(&named).collect::<Vec<_>>(),
            [
                ("no_such_protocol_v1", WithoutEffect::Unknown),
                ("wl_compositor", WithoutEffect::Needed),
                ("wp_security_context_manager_v1", WithoutEffect::Needed),
            ]
        );
    }
}
