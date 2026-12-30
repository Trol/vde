use vde_widgets::{Rect, named};

use super::{Deed, Pen, tall, wide};
use crate::element::Afloat;

const AROUND: f32 = 6.0;
const RADIUS: f32 = 11.0;

impl<M: Clone> Pen<'_, '_, M> {
    pub(super) fn draw_what_is_afloat(&mut self, afloat: &Afloat<M>, over: Rect, who: u64) {
        let around = self.on.of(AROUND);
        let widest = (over.width - 2.0 * around).max(1.0);
        let within = wide(&afloat.inner, self.on.measure).min(widest).ceil();
        let high = tall(&afloat.inner, within, self.on.measure).ceil();
        let size = (within + 2.0 * around, high + 2.0 * around);

        let (x, y) = (afloat.place)(over, size, self.on.measure);
        let card = Rect::new(
            x.clamp(over.x, (over.right() - size.0).max(over.x)).round(),
            y.clamp(over.y, (over.bottom() - size.1).max(over.y))
                .round(),
            size.0,
            size.1,
        );
        let ground = self.on.wear.ground;
        let radius = self.on.of(RADIUS);
        let behind = std::mem::replace(&mut self.behind, ground);

        self.on.card(card, ground, radius);
        self.target(named((who, "ground")), card, Deed::Nothing, None);
        self.draw(&afloat.inner, card.inset(around), who);
        self.behind = behind;
    }
}
