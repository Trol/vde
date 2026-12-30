use vde_widgets::{Rect, mixed, named};

use super::{Deed, Pen, tall};
use crate::element::Railed;

const RAIL: f32 = 56.0;
const RISING: f32 = 176.0;
const AROUND_THE_RISING: f32 = 5.0;
const OVER_THE_RAIL: f32 = 6.0;
const ABOVE_THE_FOOT: f32 = 8.0;
const RADIUS_OF_THE_CARD: f32 = 12.0;
const RADIUS_OF_THE_RISING: f32 = 9.0;

impl<M: Clone> Pen<'_, '_, M> {
    pub(super) fn draw_the_railed(&mut self, railed: &Railed<M>, rect: Rect, who: u64) {
        let wide = self.on.of(RAIL).min(rect.width);
        let side = Rect {
            width: wide,
            ..rect
        };

        let body = Rect {
            x: side.right(),
            width: (rect.width - wide).max(1.0),
            ..rect
        };

        self.draw(&railed.body, body, named((who, "body")));
        self.draw_the_rail(railed, side, who);

        if let Some(rising) = &railed.rising {
            let around = self.on.of(AROUND_THE_RISING);
            let within = self.on.of(RISING);
            let high = tall(rising, within, self.on.measure);

            let card = Rect::new(
                side.right() - self.on.of(OVER_THE_RAIL),
                (rect.bottom() - self.on.of(ABOVE_THE_FOOT) - high - 2.0 * around)
                    .max(rect.y)
                    .round(),
                within + 2.0 * around,
                high + 2.0 * around,
            );
            let raised = self.on.wear.raised;
            let radius = self.on.of(RADIUS_OF_THE_RISING);
            let behind = std::mem::replace(&mut self.behind, raised);

            self.on.card(card, raised, radius);
            self.target(named((who, "rising ground")), card, Deed::Nothing, None);
            self.draw(rising, card.inset(around), named((who, "rising")));
            self.behind = behind;
        }
    }

    fn draw_the_rail(&mut self, railed: &Railed<M>, side: Rect, who: u64) {
        let wear = *self.on.wear;
        let thin = self.on.thin();
        let radius = self.on.of(RADIUS_OF_THE_CARD);
        let ground = mixed(wear.ground, wear.bar, 0.5);
        let within = Rect::new(
            side.x + thin,
            side.y + thin,
            (side.width - thin).max(1.0),
            (side.height - 2.0 * thin).max(1.0),
        );

        let squared = Rect {
            x: within.x + radius,
            width: (within.width - radius).max(0.0),
            ..within
        };
        let behind = std::mem::replace(&mut self.behind, ground);

        self.on.fill(within, ground, radius);
        self.on.fill(squared, ground, 0.0);
        self.on.fill(
            Rect {
                x: within.right() - thin,
                width: thin,
                ..within
            },
            wear.line,
            0.0,
        );
        self.draw(&railed.rail, side, named((who, "rail")));
        self.behind = behind;
    }
}
