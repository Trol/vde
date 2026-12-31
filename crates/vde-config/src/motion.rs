use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Movement {
    #[default]
    Depth,
    Flow,
    Hinge,
    Calm,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Comes {
    #[default]
    Growing,
    Rising,
    Fading,
    AtOnce,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Crosses {
    #[default]
    Sliding,
    Fading,
    AtOnce,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Motion {
    #[serde(rename = "on")]
    pub is_on: bool,
    pub speed: f64,
    pub style: Movement,
    pub windows: Comes,
    pub windows_last: u32,
    #[serde(rename = "sizes")]
    pub sizes_move: bool,
    pub sizes_last: u32,
    pub desktops: Crosses,
    pub desktops_last: u32,
    pub menus: Comes,
    pub menus_last: u32,
    pub notices: Crosses,
    pub notices_last: u32,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            is_on: true,
            speed: 1.0,
            style: Movement::Depth,
            windows: Comes::Growing,
            windows_last: 200,
            sizes_move: true,
            sizes_last: 220,
            desktops: Crosses::Sliding,
            desktops_last: 260,
            menus: Comes::Growing,
            menus_last: 130,
            notices: Crosses::Sliding,
            notices_last: 220,
        }
    }
}

impl Motion {
    pub const SLOWEST: f64 = 0.25;
    pub const FASTEST: f64 = 4.0;
    pub const LONGEST: u32 = 1000;

    pub const fn pace(&self) -> f64 {
        if self.speed.is_nan() {
            1.0
        } else {
            self.speed.clamp(Self::SLOWEST, Self::FASTEST)
        }
    }

    pub fn only_fades(&self) -> bool {
        self.style == Movement::Calm
    }

    pub fn is_reduced(&self) -> bool {
        !self.is_on || self.only_fades()
    }

    pub fn pace_inside(&self) -> f64 {
        self.pace()
            * match self.style {
                Movement::Flow => 1.15,
                Movement::Hinge => 1.5,
                Movement::Depth => 1.2,
                Movement::Calm | Movement::Custom => 1.0,
            }
    }

    pub const fn cards_come_from(&self) -> f32 {
        match self.style {
            Movement::Flow => 110.0,
            Movement::Hinge => 368.0,
            Movement::Depth => 28.0,
            Movement::Calm => 0.0,
            Movement::Custom => 24.0,
        }
    }

    pub const fn pages_come_from(&self) -> f32 {
        match self.style {
            Movement::Flow => 56.0,
            Movement::Hinge => 96.0,
            Movement::Depth | Movement::Custom => 24.0,
            Movement::Calm => 0.0,
        }
    }

    pub fn lasts(&self, millis: u32) -> Duration {
        if self.is_on {
            Duration::from_millis(millis.min(Self::LONGEST).into()).div_f64(self.pace())
        } else {
            Duration::ZERO
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Motion;

    #[test]
    fn everything_moves_as_fast_as_it_is_wished_and_not_at_all_once_it_is_off() {
        let lasts = |is_on, speed, millis| {
            Motion {
                is_on,
                speed,
                ..Motion::default()
            }
            .lasts(millis)
        };

        assert_eq!(lasts(true, 1.0, 200), Duration::from_millis(200));
        assert_eq!(lasts(true, 2.0, 200), Duration::from_millis(100));
        assert_eq!(lasts(true, 0.0, 200), Duration::from_millis(800));
        assert_eq!(lasts(true, f64::NAN, 200), Duration::from_millis(200));
        assert_eq!(lasts(true, f64::INFINITY, 200), Duration::from_millis(50));
        assert_eq!(lasts(true, 1.0, u32::MAX), Duration::from_secs(1));
        assert_eq!(lasts(false, 1.0, 200), Duration::ZERO);
    }
}
