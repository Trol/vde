use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{self, WlRegistry},
};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModeHere {
    pub width: i32,
    pub height: i32,
    pub millihertz: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenHere {
    pub name: String,
    pub model: String,
    pub modes: Vec<ModeHere>,
}

#[derive(Debug, Default)]
struct Told {
    heads: Vec<(ZwlrOutputHeadV1, ScreenHere)>,
    modes: Vec<(ZwlrOutputModeV1, ModeHere)>,
    of_heads: Vec<(ZwlrOutputHeadV1, ZwlrOutputModeV1)>,
}

pub fn screens_here() -> Result<Vec<ScreenHere>> {
    let connection =
        Connection::connect_to_env().map_err(|source| Error::NoCompositor { source })?;
    let (globals, mut queue) =
        registry_queue_init::<Told>(&connection).map_err(|source| Error::NoRegistry { source })?;
    let mut told = Told::default();
    let _manager: ZwlrOutputManagerV1 =
        globals
            .bind(&queue.handle(), 1..=4, ())
            .map_err(|_| Error::NotOffered {
                interface: ZwlrOutputManagerV1::interface().name,
            })?;

    queue
        .roundtrip(&mut told)
        .map_err(|source| Error::NotUnderstood {
            source: Box::new(source),
        })?;

    let Told {
        heads,
        modes,
        of_heads,
    } = told;

    Ok(heads
        .into_iter()
        .map(|(raw, screen)| ScreenHere {
            modes: of_heads
                .iter()
                .filter(|(head, _)| *head == raw)
                .filter_map(|(_, mode)| modes.iter().find(|(known, _)| known == mode))
                .map(|(_, mode)| *mode)
                .collect(),
            ..screen
        })
        .collect())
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

impl Dispatch<ZwlrOutputManagerV1, ()> for Told {
    fn event(
        told: &mut Self,
        _: &ZwlrOutputManagerV1,
        event: zwlr_output_manager_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_output_manager_v1::Event::Head { head } = event {
            told.heads.push((head, ScreenHere::default()));
        }
    }

    event_created_child!(Told, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for Told {
    fn event(
        told: &mut Self,
        raw: &ZwlrOutputHeadV1,
        event: zwlr_output_head_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some((_, screen)) = told.heads.iter_mut().find(|(known, _)| known == raw) else {
            return;
        };

        match event {
            zwlr_output_head_v1::Event::Name { name } => screen.name = name,
            zwlr_output_head_v1::Event::Model { model } => screen.model = model,

            zwlr_output_head_v1::Event::Mode { mode } => {
                told.of_heads.push((raw.clone(), mode.clone()));
                told.modes.push((mode, ModeHere::default()));
            }

            _ => {}
        }
    }

    event_created_child!(Told, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputModeV1, ()> for Told {
    fn event(
        told: &mut Self,
        raw: &ZwlrOutputModeV1,
        event: zwlr_output_mode_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some((_, mode)) = told.modes.iter_mut().find(|(known, _)| known == raw) else {
            return;
        };

        match event {
            zwlr_output_mode_v1::Event::Size { width, height } => {
                mode.width = width;
                mode.height = height;
            }

            zwlr_output_mode_v1::Event::Refresh { refresh } => mode.millihertz = refresh,
            _ => {}
        }
    }
}
