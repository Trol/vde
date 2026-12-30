use std::{
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
};

use evdev::{AbsoluteAxisCode, EventSummary, KeyCode, RelativeAxisCode, SynchronizationCode};

use crate::{
    Kind, Traits,
    error::{Error, Result},
};

const A_NOTCH: i32 = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Key { code: u16, is_pressed: bool },
    Button { code: u16, is_pressed: bool },
    Moved { right: f64, down: f64 },
    PointedAt { across: f64, down: f64 },
    Scrolled { right: i32, down: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Axis {
    least: i32,
    most: i32,
    at: i32,
}

impl Axis {
    fn share(self) -> f64 {
        let length = f64::from(self.most) - f64::from(self.least);

        if length <= 0.0 {
            return 0.0;
        }

        ((f64::from(self.at) - f64::from(self.least)) / length).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Gathered {
    moved: (i32, i32),
    scrolled: (i32, i32),
    has_pointed: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Reading {
    places: Option<(Axis, Axis)>,
    scrolls_finely: bool,
    gathered: Gathered,
}

impl Reading {
    fn heard(&mut self, event: EventSummary, inputs: &mut Vec<Input>) {
        const BUTTONS: std::ops::Range<u16> = 0x110..0x120;
        const KEYS: std::ops::Range<u16> = 0..0x100;
        const MORE_KEYS: std::ops::Range<u16> = 0x160..0x2c0;
        const REPEATED: i32 = 2;

        let gathered = &mut self.gathered;

        match event {
            EventSummary::Key(_, KeyCode(code), value) if value != REPEATED => {
                let is_pressed = value != 0;

                if BUTTONS.contains(&code) {
                    self.finish(inputs);
                    inputs.push(Input::Button { code, is_pressed });
                } else if KEYS.contains(&code) || MORE_KEYS.contains(&code) {
                    inputs.push(Input::Key { code, is_pressed });
                }
            }

            EventSummary::RelativeAxis(_, axis, value) => match axis {
                RelativeAxisCode::REL_X => gathered.moved.0 += value,
                RelativeAxisCode::REL_Y => gathered.moved.1 += value,
                RelativeAxisCode::REL_WHEEL_HI_RES => gathered.scrolled.1 -= value,
                RelativeAxisCode::REL_HWHEEL_HI_RES => gathered.scrolled.0 += value,
                RelativeAxisCode::REL_WHEEL if !self.scrolls_finely => {
                    gathered.scrolled.1 -= value * A_NOTCH;
                }
                RelativeAxisCode::REL_HWHEEL if !self.scrolls_finely => {
                    gathered.scrolled.0 += value * A_NOTCH;
                }
                _ => {}
            },

            EventSummary::AbsoluteAxis(_, axis, value) => {
                if let Some((across, down)) = &mut self.places {
                    match axis {
                        AbsoluteAxisCode::ABS_X => across.at = value,
                        AbsoluteAxisCode::ABS_Y => down.at = value,
                        _ => return,
                    }

                    gathered.has_pointed = true;
                }
            }

            EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _) => {
                self.finish(inputs);
            }

            _ => {}
        }
    }

    fn finish(&mut self, inputs: &mut Vec<Input>) {
        let Gathered {
            moved,
            scrolled,
            has_pointed,
        } = std::mem::take(&mut self.gathered);

        if moved != (0, 0) {
            inputs.push(Input::Moved {
                right: moved.0.into(),
                down: moved.1.into(),
            });
        }

        if let Some((across, down)) = self.places.filter(|_| has_pointed) {
            inputs.push(Input::PointedAt {
                across: across.share(),
                down: down.share(),
            });
        }

        if scrolled != (0, 0) {
            inputs.push(Input::Scrolled {
                right: scrolled.0,
                down: scrolled.1,
            });
        }
    }
}

pub struct Device {
    raw: evdev::Device,
    reading: Reading,
}

impl AsFd for Device {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.raw.as_fd()
    }
}

impl Device {
    pub fn over(fd: OwnedFd) -> Result<Option<Self>> {
        let unknown = |source| Error::Unknown { source };
        let raw = evdev::Device::from_fd(fd).map_err(unknown)?;
        let kind = Traits::of(&raw).kind();

        if !matches!(kind, Kind::Keyboard | Kind::Mouse | Kind::Pointer) {
            return Ok(None);
        }

        raw.set_nonblocking(true).map_err(unknown)?;

        let mut across = None;
        let mut down = None;

        if kind == Kind::Pointer {
            for (code, told) in raw.get_absinfo().map_err(unknown)? {
                let axis = Axis {
                    least: told.minimum(),
                    most: told.maximum(),
                    at: told.value(),
                };

                match code {
                    AbsoluteAxisCode::ABS_X => across = Some(axis),
                    AbsoluteAxisCode::ABS_Y => down = Some(axis),
                    _ => {}
                }
            }
        }

        Ok(Some(Self {
            reading: Reading {
                places: across.zip(down),
                scrolls_finely: raw
                    .supported_relative_axes()
                    .is_some_and(|axes| axes.contains(RelativeAxisCode::REL_WHEEL_HI_RES)),
                gathered: Gathered::default(),
            },
            raw,
        }))
    }

    pub fn name(&self) -> &str {
        self.raw.name().unwrap_or_default()
    }

    pub fn inputs(&mut self) -> Result<Vec<Input>> {
        let mut inputs = Vec::new();

        match self.raw.fetch_events() {
            Ok(events) => {
                for event in events {
                    self.reading.heard(event.destructure(), &mut inputs);
                }
            }

            Err(source) if source.kind() == io::ErrorKind::WouldBlock => {}
            Err(source) => return Err(Error::Reading { source }),
        }

        Ok(inputs)
    }
}

#[cfg(test)]
mod tests {
    use evdev::{EventType, InputEvent};

    use super::{Axis, Input, Reading};

    const KEY: u16 = EventType::KEY.0;
    const REL: u16 = EventType::RELATIVE.0;
    const ABS: u16 = EventType::ABSOLUTE.0;
    const DONE: (u16, u16, i32) = (0, 0, 0);

    fn read(mut reading: Reading, events: &[(u16, u16, i32)]) -> Vec<Input> {
        let mut inputs = Vec::new();

        for (kind, code, value) in events {
            reading.heard(
                InputEvent::new(*kind, *code, *value).destructure(),
                &mut inputs,
            );
        }

        inputs
    }

    #[test]
    fn what_a_mouse_says_at_once_is_one_movement_and_comes_before_its_button() {
        assert_eq!(
            read(
                Reading::default(),
                &[
                    (REL, 0, 3),
                    (REL, 1, -2),
                    (KEY, 0x110, 1),
                    DONE,
                    (REL, 0, 1),
                    DONE,
                    DONE
                ]
            ),
            [
                Input::Moved {
                    right: 3.0,
                    down: -2.0
                },
                Input::Button {
                    code: 0x110,
                    is_pressed: true
                },
                Input::Moved {
                    right: 1.0,
                    down: 0.0
                },
            ]
        );
    }

    #[test]
    fn a_wheel_that_turns_finely_is_not_counted_twice() {
        let turned = [(REL, 8, 1), (REL, 11, 120), DONE];
        let fine = Reading {
            scrolls_finely: true,
            ..Reading::default()
        };

        assert_eq!(
            read(fine, &turned),
            [Input::Scrolled {
                right: 0,
                down: -120
            }]
        );
        assert_eq!(read(Reading::default(), &turned[..1]), []);
        assert_eq!(
            read(Reading::default(), &[(REL, 8, -2), DONE]),
            [Input::Scrolled {
                right: 0,
                down: 240
            }]
        );
    }

    #[test]
    fn a_place_is_told_as_a_share_of_the_whole() {
        let axis = Axis {
            least: 0,
            most: 100,
            at: 0,
        };
        let reading = Reading {
            places: Some((axis, axis)),
            ..Reading::default()
        };

        assert_eq!(
            read(reading, &[(ABS, 0, 25), (ABS, 1, 400), DONE]),
            [Input::PointedAt {
                across: 0.25,
                down: 1.0
            }]
        );
    }

    #[test]
    fn a_key_held_down_is_pressed_once() {
        assert_eq!(
            read(
                Reading::default(),
                &[(KEY, 30, 1), DONE, (KEY, 30, 2), DONE, (KEY, 30, 0), DONE]
            ),
            [
                Input::Key {
                    code: 30,
                    is_pressed: true
                },
                Input::Key {
                    code: 30,
                    is_pressed: false
                }
            ]
        );
    }
}
