use super::{Chrome, ChromeLook, Part, beside, draw_button, parts_from_the_right, window_parts};
use crate::{Ink, Measure, Rect, Sketch};

const BUTTON: f32 = 28.0;
const TALL: f32 = 26.0;
const GAP: f32 = 2.0;
const ASIDE: f32 = 14.0;

impl Chrome {
    pub fn titled(window: Rect, measure: &Measure, look: ChromeLook) -> Self {
        let height = beside::height(measure);
        let button = (
            measure.of(BUTTON),
            measure.of(TALL).max(measure.plain.height + measure.of(2.0)),
        );

        let (parts, right) = parts_from_the_right(
            window_parts(look),
            window.width - measure.of(6.0),
            ((height - button.1) / 2.0).round(),
            button,
            measure.of(GAP),
        );
        let left = measure.of(ASIDE);

        Self {
            whole: Rect { height, ..window },
            body: Rect {
                y: height,
                height: (window.height - height).max(1.0),
                ..window
            },
            strip: Rect::new(left, 0.0, (right - left).max(0.0), height),
            tabs: Vec::new(),
            parts,
            settings: None,
            held: None,
        }
    }

    pub fn draw_titled(
        &self,
        title: &str,
        pointed: Option<Part>,
        look: ChromeLook,
        on: &mut Sketch<'_>,
    ) {
        let wear = *on.wear;
        let ground = wear.bar;
        let colour = if look.is_active {
            wear.text
        } else {
            wear.faint
        };

        on.fill(self.whole, ground, 0.0);
        on.left(self.strip, title, Ink::of(colour, ground).bold());

        for (part, rect) in &self.parts {
            draw_button(
                *part,
                *rect,
                on.of(6.0),
                ground,
                (pointed, look.is_maximized),
                on,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Chrome, ChromeLook, Measure, Part, Rect};

    #[test]
    fn a_window_without_tabs_is_moved_by_its_title_and_closed_at_its_end() {
        let look = ChromeLook {
            can_maximize: true,
            ..ChromeLook::default()
        };
        let window = Rect::new(0.0, 0.0, 400.0, 300.0);
        let chrome = Chrome::titled(window, &Measure::like(1.0, 8.0, 17.0), look);

        assert_eq!(chrome.part_at(40.0, 10.0), Some(Part::Empty));
        assert_eq!(chrome.part_at(385.0, 15.0), Some(Part::Close));
        assert_eq!(chrome.part_at(355.0, 15.0), Some(Part::Maximize));
        assert_eq!(chrome.part_rect(Part::Minimize), None);
        assert_eq!(chrome.part_at(40.0, 60.0), None);
        assert_eq!(chrome.body.bottom(), 300.0);
    }
}
