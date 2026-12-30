use vde_status::Leaving;
use vde_toolkit::widgets::Icon;
use vde_words::common;

use crate::{sought::begins_a_word, words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    LogOut,
    Machine(Leaving),
}

impl Ending {
    pub const fn icon(self) -> Icon {
        match self {
            Self::LogOut => Icon::Open,
            Self::Machine(Leaving::Sleep) => Icon::Moon,
            Self::Machine(Leaving::Restart) => Icon::Restart,
            Self::Machine(Leaving::TurnOff) => Icon::Power,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::LogOut => common::log_out(),
            Self::Machine(Leaving::Sleep) => common::sleep(),
            Self::Machine(Leaving::Restart) => common::restart(),
            Self::Machine(Leaving::TurnOff) => common::turn_off(),
        }
    }

    pub fn question(self) -> &'static str {
        match self {
            Self::LogOut => words::close_and_log_out(),
            Self::Machine(Leaving::Sleep) => words::put_to_sleep(),
            Self::Machine(Leaving::Restart) => words::close_and_restart(),
            Self::Machine(Leaving::TurnOff) => words::close_and_turn_off(),
        }
    }

    pub(crate) fn also_called(self) -> &'static str {
        match self {
            Self::LogOut => words::log_out_also(),
            Self::Machine(Leaving::Sleep) => words::sleep_also(),
            Self::Machine(Leaving::Restart) => words::restart_also(),
            Self::Machine(Leaving::TurnOff) => words::turn_off_also(),
        }
    }
}

pub(crate) fn is_called(names: [&str; 2], sought: &[String]) -> bool {
    const SHORTEST: usize = 3;

    let letters: usize = sought.iter().map(|word| word.chars().count()).sum();
    let names = names.map(str::to_lowercase);

    letters >= SHORTEST
        && names.iter().any(|name| {
            name.split(", ")
                .any(|name| sought.iter().all(|word| begins_a_word(name, word)))
        })
}
