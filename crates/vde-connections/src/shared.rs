use vde_toolkit::{
    Element, Setting, Text, Tone,
    widgets::{Icon, Size},
};

pub fn heading<M>(name: &str) -> Element<M> {
    const ABOVE: f32 = 2.0;
    const BESIDE: f32 = 2.0;

    Element::around(
        BESIDE,
        ABOVE,
        Element::Text(Text {
            text: name.to_owned(),
            size: Size::Small,
            tone: Tone::Faint,
            is_bold: true,
        }),
    )
}

pub fn head<M>(name: &str, end: Option<Element<M>>) -> Element<M> {
    let title = Element::Text(Text {
        text: name.to_owned(),
        is_bold: true,
        ..Text::default()
    });

    Element::row([title, Element::Spread].into_iter().chain(end).collect())
}

pub fn turned<M>(is_on: bool, means: M) -> Element<M> {
    Element::setting(
        "",
        "",
        Setting::Switch {
            is_on,
            turned: means,
        },
        None,
    )
}

pub fn fixed<M>(wide: f32, inner: Element<M>) -> Element<M> {
    Element::at_most(wide, Element::row(vec![inner, Element::Spread]))
}

pub fn icon_of_a_device(name: &str) -> Icon {
    const KNOWN: [(&[&str], Icon); 3] = [
        (&["head", "ear", "buds"], Icon::Headphones),
        (&["hdmi", "displayport", "display", "monitor"], Icon::Screen),
        (&["phone"], Icon::Phone),
    ];

    let name = name.to_lowercase();

    KNOWN
        .iter()
        .find(|(words, _)| words.iter().any(|word| name.contains(word)))
        .map_or(Icon::Speaker, |(_, icon)| *icon)
}

#[cfg(test)]
mod tests {
    use vde_toolkit::widgets::Icon;

    use super::icon_of_a_device;

    #[test]
    fn a_device_has_the_sign_of_what_it_is_called() {
        for (name, icon) in [
            ("Wireless Headset Analog Stereo", Icon::Headphones),
            ("Navi 31 HDMI/DP Audio Digital Stereo (HDMI)", Icon::Screen),
            ("Built-in Audio Analog Stereo", Icon::Speaker),
        ] {
            assert_eq!(icon_of_a_device(name), icon, "{name}");
        }
    }
}
