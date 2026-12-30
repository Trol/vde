use vde_connections::{head, heading};
use vde_status::{Battery, PowerProfiles};
use vde_toolkit::{Element, End, Leaf, Plate, Tone, widgets::Icon};

use crate::{Message, status::told_of_the_battery};

pub const NAME: &str = "power";

pub fn leaf(
    battery: Option<Battery>,
    profiles: Option<&PowerProfiles>,
    settings: Message,
) -> Leaf<Message> {
    const WIDE: f32 = 320.0;
    const TALLEST: f32 = 420.0;

    let mut parts = vec![head(
        "Power",
        Some(Element::link("Power settings", settings)),
    )];

    if let Some(battery) = battery {
        parts.push(Element::toned(told_of_the_battery(battery), Tone::Faint));
    }

    if let Some(profiles) = profiles.filter(|profiles| !profiles.offered.is_empty()) {
        parts.push(heading("Power profile"));
        parts.extend(profiles.offered.iter().map(|profile| {
            let is_chosen = *profile == profiles.active;

            Element::Plate(Plate {
                end: if is_chosen {
                    End::Icon(Icon::Check)
                } else {
                    End::Nothing
                },
                is_chosen,
                means: Some(Message::ChooseProfile(profile.clone())),
                ..Plate::of(Icon::Power, PowerProfiles::label_of(profile))
            })
        }));
    }

    Leaf {
        view: Element::column(parts),
        wide: WIDE,
        tallest: TALLEST,
    }
}
