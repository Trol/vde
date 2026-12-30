use std::{fmt, str::FromStr};

use vde_core::Rect;
use vde_protocol::client::{
    vde_shell_v1::VdeShellV1,
    vde_windows_seen_v1::{self, VdeWindowsSeenV1},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::GlobalListContents,
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{Error, Result, summons::Reached};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenWindow {
    pub screen: String,
    pub area: Rect,
    pub is_active: bool,
}

#[derive(Debug, Default)]
struct Told {
    windows: Vec<SeenWindow>,
    is_all: bool,
}

impl fmt::Display for SeenWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Rect { origin, size } = self.area;

        write!(
            formatter,
            "{} {} {} {} {} {}",
            origin.x, origin.y, size.width, size.height, self.is_active, self.screen
        )
    }
}

impl FromStr for SeenWindow {
    type Err = ();

    fn from_str(text: &str) -> std::result::Result<Self, ()> {
        let mut parts = text.splitn(6, ' ');
        let mut length = || parts.next()?.parse::<i32>().ok();
        let area = [length(), length(), length(), length()];
        let [Some(x), Some(y), Some(width), Some(height)] = area else {
            return Err(());
        };

        Ok(Self {
            area: Rect::new(x, y, width, height),
            is_active: parts.next() == Some("true"),
            screen: parts.next().ok_or(())?.to_owned(),
        })
    }
}

pub fn windows_seen() -> Result<Vec<SeenWindow>> {
    let Reached {
        mut queue, shell, ..
    } = Reached::new()?;
    let mut told = Told::default();
    let seen = shell.get_windows_seen(&queue.handle(), ());

    while !told.is_all {
        queue
            .blocking_dispatch(&mut told)
            .map_err(|source| Error::NotUnderstood {
                source: Box::new(source),
            })?;
    }

    seen.destroy();
    shell.destroy();
    Ok(told.windows)
}

impl Dispatch<WlRegistry, GlobalListContents> for Told {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Told: VdeShellV1);

impl Dispatch<VdeWindowsSeenV1, ()> for Told {
    fn event(
        told: &mut Self,
        _: &VdeWindowsSeenV1,
        event: vde_windows_seen_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            vde_windows_seen_v1::Event::Window {
                screen,
                x,
                y,
                width,
                height,
                is_active,
            } => told.windows.push(SeenWindow {
                screen,
                area: Rect::new(x, y, width, height),
                is_active: is_active != 0,
            }),

            vde_windows_seen_v1::Event::Done => told.is_all = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use vde_core::Rect;

    use super::SeenWindow;

    #[test]
    fn a_window_that_is_seen_can_be_told_in_a_line() {
        let window = SeenWindow {
            screen: "A screen".to_owned(),
            area: Rect::new(-10, 20, 300, 200),
            is_active: true,
        };

        assert_eq!(window.to_string().parse(), Ok(window));
        assert!("1 2 3".parse::<SeenWindow>().is_err());
    }
}
