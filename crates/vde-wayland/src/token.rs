use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{self, WlRegistry},
};
use wayland_protocols::xdg::activation::v1::client::{
    xdg_activation_token_v1::{self, XdgActivationTokenV1},
    xdg_activation_v1::XdgActivationV1,
};

#[derive(Debug, Default)]
struct Given(Option<String>);

pub fn token_to_come_to_the_front() -> Option<String> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<Given>(&connection).ok()?;
    let handle = queue.handle();
    let activation: XdgActivationV1 = globals.bind(&handle, 1..=1, ()).ok()?;
    let mut given = Given::default();

    activation.get_activation_token(&handle, ()).commit();
    queue.roundtrip(&mut given).ok()?;
    given.0
}

impl Dispatch<WlRegistry, GlobalListContents> for Given {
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

impl Dispatch<XdgActivationTokenV1, ()> for Given {
    fn event(
        given: &mut Self,
        _: &XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = event {
            given.0 = Some(token);
        }
    }
}

delegate_noop!(Given: XdgActivationV1);
