use vde_color::{Chromaticity, Display};
use vde_core::{Scale, Size};
use vde_edid::{Edid, HdrLight};
use vde_kms::{Connector, Mode};
use vde_pace::Refresh;

pub struct Screen {
    pub model: Option<String>,
    pub mode: Mode,
    pub refresh: Refresh,
    pub colours: Colours,
    pub hdr: Option<HdrLight>,
    pub scale: Scale,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colours {
    Told(Display),
    Assumed(Assumption),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assumption {
    NoEdid,
    BrokenEdid,
    ImplausibleColours,
}

impl Colours {
    pub const fn display(self) -> Display {
        match self {
            Self::Told(display) => display,
            Self::Assumed(_) => Display::SRGB,
        }
    }

    fn of(edid: Option<&vde_edid::Result<Edid>>) -> Self {
        let edid = match edid {
            Some(Ok(edid)) => edid,
            Some(Err(_)) => return Self::Assumed(Assumption::BrokenEdid),
            None => return Self::Assumed(Assumption::NoEdid),
        };
        let corners = edid
            .red_green_blue_white
            .map(|(x, y)| Chromaticity { x, y });

        Display::told(corners, edid.gamma)
            .map_or(Self::Assumed(Assumption::ImplausibleColours), Self::Told)
    }
}

impl Screen {
    pub fn on(connector: &Connector) -> Option<Self> {
        let mode = *connector.modes.first()?;
        let edid = connector.edid.as_deref().map(Edid::parsed);
        let colours = Colours::of(edid.as_ref());
        let edid = edid.and_then(Result::ok);

        let variable = edid
            .as_ref()
            .and_then(|edid| edid.refreshes)
            .filter(|_| connector.has_variable_refresh)
            .and_then(|range| {
                Refresh::variable(range.least.into(), u32::from(range.most).min(mode.hertz))
            });

        Some(Self {
            mode,
            refresh: variable.or_else(|| Refresh::fixed(mode.period))?,
            colours,
            hdr: edid.as_ref().and_then(|edid| edid.hdr),
            model: edid.and_then(|edid| edid.name),
            scale: Scale::fitting(
                Size {
                    width: mode.width.into(),
                    height: mode.height.into(),
                },
                connector.millimetres,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vde_color::Display;
    use vde_core::{Scale, Size};
    use vde_kms::{Connector, Mode};
    use vde_pace::Refresh;

    use super::{Assumption, Colours, Screen};

    const PERIOD: Duration = Duration::from_nanos(16_683_350);

    fn connector(edid: Option<Vec<u8>>) -> Connector {
        Connector {
            name: "DP-1".to_owned(),
            is_connected: true,
            modes: vec![Mode {
                width: 1920,
                height: 1080,
                hertz: 60,
                period: PERIOD,
            }],
            edid,
            millimetres: Size {
                width: 160,
                height: 90,
            },
            has_variable_refresh: true,
        }
    }

    #[test]
    fn a_screen_that_says_nothing_sound_is_taken_for_srgb_at_a_fixed_refresh() {
        let ways = [
            (None, Assumption::NoEdid),
            (Some(vec![0; 128]), Assumption::BrokenEdid),
        ];

        for (edid, assumption) in ways {
            let screen = Screen::on(&connector(edid)).unwrap();

            assert_eq!(screen.colours, Colours::Assumed(assumption));
            assert_eq!(screen.colours.display(), Display::SRGB);
            assert_eq!(screen.scale, Scale::ONE);
            assert_eq!(Some(screen.refresh), Refresh::fixed(PERIOD));
        }
    }
}
