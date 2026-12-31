use crate::{
    device::{Drives, Input},
    motion::{Manner, mouse_factor},
};

pub const MIDDLE: u16 = 0x112;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Held {
    #[default]
    Not,
    Rests {
        right: f64,
        down: f64,
    },
    Scrolls {
        across: bool,
        along: bool,
    },
}

impl Held {
    pub fn is_pressed(&mut self) {
        *self = Self::Rests {
            right: 0.0,
            down: 0.0,
        };
    }

    pub fn takes_the_motion(
        &mut self,
        (right, down): (f64, f64),
        haste: f64,
        manner: &Manner,
        inputs: &mut Vec<Input>,
    ) -> bool {
        match self {
            Self::Not => return false,

            Self::Rests {
                right: so_far_right,
                down: so_far_down,
            } => {
                *so_far_right += right;
                *so_far_down += down;
                *self = Self::begun(*so_far_right, *so_far_down);
            }

            Self::Scrolls { across, along } => {
                let factor = mouse_factor(manner, haste);
                let by = |goes: bool, by: f64| {
                    if goes {
                        manner.scrolled(by * factor)
                    } else {
                        0.0
                    }
                };
                let (right, down) = (by(*across, right), by(*along, down));

                if (right, down) != (0.0, 0.0) {
                    inputs.push(Input::Glided {
                        right,
                        down,
                        by: Drives::Button,
                        is_inverted: manner.scrolls_naturally,
                    });
                }
            }
        }

        true
    }

    pub fn is_released(&mut self, inputs: &mut Vec<Input>) -> bool {
        match std::mem::take(self) {
            Self::Not => return false,

            Self::Rests { .. } => {
                inputs.extend([true, false].map(|is_pressed| Input::Button {
                    code: MIDDLE,
                    is_pressed,
                }));
            }

            Self::Scrolls { .. } => inputs.push(Input::GlideEnds(Drives::Button)),
        }

        true
    }

    fn begun(right: f64, down: f64) -> Self {
        const SLIPS_AT_MOST: f64 = 5.0;
        const STRAIGHT: f64 = 2.0;

        if right.hypot(down) <= SLIPS_AT_MOST {
            return Self::Rests { right, down };
        }

        Self::Scrolls {
            across: right.abs() * STRAIGHT > down.abs(),
            along: down.abs() * STRAIGHT > right.abs(),
        }
    }
}
