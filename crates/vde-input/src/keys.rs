use std::mem;

use kbvm::{
    Components, Keycode,
    state_machine::{Direction, Event, State, StateMachine},
    xkb::{Context, Keymap, diagnostic::Diagnostic, rmlvo::Group},
};

use crate::device::Lights;

const ENGLISH: Group<'static> = Group {
    layout: "us",
    variant: "",
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub pressed: u32,
    pub latched: u32,
    pub locked: u32,
    pub group: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Key { code: u32, is_pressed: bool },
    Modifiers,
}

pub struct Keys {
    machine: StateMachine,
    state: State,
    components: Components,
    held: Vec<u32>,
    keymap: String,
}

impl Keys {
    pub fn of(layout: Option<&str>, variant: &str, options: &[&str]) -> Self {
        let context = Context::default();
        let groups: Option<Vec<_>> =
            layout.map(|layout| Group::from_layouts_and_variants(layout, variant).collect());
        let options = (!options.is_empty()).then_some(options);
        let asked = made(&context, groups.as_deref(), options);
        let keymap = asked.unwrap_or_else(|| {
            context.keymap_from_names(Vec::new(), None, None, Some(&[ENGLISH]), None)
        });

        let machine = keymap.to_builder().build_state_machine();

        Self {
            state: machine.create_state(),
            machine,
            components: Components::default(),
            held: Vec::new(),
            keymap: keymap.format().to_string(),
        }
    }

    #[must_use]
    pub fn with_numbers(mut self) -> Self {
        const NUM_LOCK: u16 = 69;

        self.heard(NUM_LOCK, true);
        self.heard(NUM_LOCK, false);
        self
    }

    pub const fn lights(&self) -> Lights {
        const CAPITALS: u32 = 1 << 1;
        const NUMBERS: u32 = 1 << 4;

        let locked = self.components.mods_locked.0;

        Lights {
            capitals: locked & CAPITALS != 0,
            numbers: locked & NUMBERS != 0,
        }
    }

    pub fn keymap(&self) -> &str {
        &self.keymap
    }

    pub fn held(&self) -> &[u32] {
        &self.held
    }

    pub const fn modifiers(&self) -> Modifiers {
        Modifiers {
            pressed: self.components.mods_pressed.0,
            latched: self.components.mods_latched.0,
            locked: self.components.mods_locked.0,
            group: self.components.group.0,
        }
    }

    pub fn heard(&mut self, code: u16, is_pressed: bool) -> Vec<Change> {
        let before = self.modifiers();
        let direction = if is_pressed {
            Direction::Down
        } else {
            Direction::Up
        };
        let mut events = Vec::new();
        let mut changes = Vec::new();

        self.machine.handle_key(
            &mut self.state,
            &mut events,
            Keycode::from_evdev(code.into()),
            direction,
        );

        for event in events {
            match event {
                Event::KeyDown(key) => {
                    self.held.push(key.to_evdev());
                    changes.push(Change::Key {
                        code: key.to_evdev(),
                        is_pressed: true,
                    });
                }

                Event::KeyUp(key) => {
                    self.held.retain(|held| *held != key.to_evdev());
                    changes.push(Change::Key {
                        code: key.to_evdev(),
                        is_pressed: false,
                    });
                }

                other => {
                    self.components.apply_event(other);
                }
            }
        }

        if self.modifiers() != before {
            changes.push(Change::Modifiers);
        }

        changes
    }

    pub fn let_go(&mut self) -> Vec<Change> {
        mem::take(&mut self.held)
            .into_iter()
            .filter_map(|code| u16::try_from(code).ok())
            .flat_map(|code| self.heard(code, false))
            .collect()
    }
}

fn made(
    context: &Context,
    groups: Option<&[Group<'_>]>,
    options: Option<&[&str]>,
) -> Option<Keymap> {
    let mut faults: Vec<Diagnostic> = Vec::new();
    let keymap = context.keymap_from_names(&mut faults, None, None, groups, options);
    let lookup = keymap.to_builder().build_lookup_table();
    let types_something = (0..=u16::from(u8::MAX)).any(|code| {
        lookup
            .lookup(
                kbvm::GroupIndex::ZERO,
                kbvm::ModifierMask::default(),
                Keycode::from_evdev(code.into()),
            )
            .into_iter()
            .any(|symbol| symbol.char().is_some_and(char::is_alphabetic))
    });

    types_something.then_some(keymap)
}

#[cfg(test)]
mod tests {
    use super::{Change, Keys, Lights, Modifiers};

    const A: u16 = 30;
    const SHIFT: u16 = 42;
    const CAPS: u16 = 58;
    const ALT_GR: u16 = 100;

    fn keys(layout: &str) -> Keys {
        Keys::of(Some(layout), "", &[])
    }

    #[test]
    fn what_is_locked_is_lit() {
        let mut keys = keys("us").with_numbers();

        assert_eq!(
            keys.lights(),
            Lights {
                capitals: false,
                numbers: true
            }
        );

        keys.heard(CAPS, true);
        keys.heard(CAPS, false);
        assert!(keys.lights().capitals);
        assert!(keys.held().is_empty());
    }

    #[test]
    fn a_key_changes_what_the_others_type_as_its_layout_says() {
        let mut keys = keys("us");

        assert_eq!(
            keys.heard(A, true),
            [Change::Key {
                code: 30,
                is_pressed: true
            }]
        );
        assert_eq!(keys.heard(SHIFT, true).last(), Some(&Change::Modifiers));
        assert_eq!(
            keys.modifiers(),
            Modifiers {
                pressed: 1,
                ..Modifiers::default()
            }
        );

        keys.heard(SHIFT, false);
        keys.heard(CAPS, true);
        keys.heard(CAPS, false);

        assert_eq!(
            keys.modifiers(),
            Modifiers {
                locked: 2,
                ..Modifiers::default()
            }
        );
    }

    #[test]
    fn the_right_alt_key_is_another_modifier_where_the_layout_has_a_third_level() {
        let pressed = |layout| {
            let mut keys = keys(layout);

            keys.heard(ALT_GR, true);
            keys.modifiers().pressed
        };

        assert_eq!(pressed("us"), 1 << 3);
        assert_eq!(pressed("it"), 1 << 7);
    }

    #[test]
    fn a_layout_nobody_knows_types_as_an_english_one() {
        assert_eq!(keys("nowhere").keymap(), keys("us").keymap());
        assert_ne!(keys("it").keymap(), keys("us").keymap());
    }

    #[test]
    fn keys_let_go_of_leave_nothing_held() {
        let mut keys = keys("us");

        keys.heard(A, true);
        keys.heard(SHIFT, true);
        assert_eq!(keys.held(), [30, 42]);

        let changes = keys.let_go();

        assert!(changes.contains(&Change::Key {
            code: 30,
            is_pressed: false
        }));
        assert_eq!(keys.held(), []);
        assert_eq!(keys.modifiers(), Modifiers::default());
    }
}
