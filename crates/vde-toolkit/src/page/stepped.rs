use vde_widgets::{Glider, Icon, Ink, Measure, Rect, mixed, named};

use super::{Deed, Pen, RADIUS};
use crate::{element::Stepper, heard::Label};

const SIGN: f32 = 28.0;
const BESIDE_THE_VALUE: f32 = 8.0;

impl<M: Clone> Pen<'_, '_, M> {
    pub(super) fn draw_the_stepper(&mut self, stepper: &Stepper<M>, rect: Rect, who: u64) {
        let wear = *self.on.wear;
        let radius = self.on.of(RADIUS);
        let side = self.on.of(SIGN).min(rect.width / 3.0);

        let earlier = Rect {
            width: side,
            ..rect
        };
        let later = Rect {
            x: rect.right() - side,
            ..earlier
        };

        let value = Rect {
            x: earlier.right(),
            width: (later.x - earlier.right()).max(0.0),
            ..rect
        };
        let island = self.on.island_within(rect);

        self.on.fill(rect, wear.lifted, radius);
        self.draw_a_step(stepper, earlier, (who, 1));
        self.draw_the_value(stepper, value, who);
        self.draw_a_step(stepper, later, (who, -1));

        if self.look.is_led_by_keys && self.look.focused == Some(who) {
            self.on.ring(Glider::Ring, rect, radius);
        }

        self.on.island_to(island);
    }

    fn draw_a_step(&mut self, stepper: &Stepper<M>, at: Rect, (of, notches): (u64, i32)) {
        const DIPS_BY: f32 = 2.0;
        const SIDE: f32 = 12.0;

        let wear = *self.on.wear;
        let radius = self.on.of(RADIUS);
        let who = named((of, "step", notches));
        let lit = lit_on_a_control(self.on.wear);

        let is_pointed = self.is_pointed(at);
        let is_held = is_pointed && self.look.held == Some(who);

        let behind = if is_pointed { lit } else { wear.lifted };
        let ink = if is_pointed { wear.text } else { wear.faint };
        let side = if is_held { SIDE - DIPS_BY } else { SIDE };
        let icon = if notches > 0 { Icon::Minus } else { Icon::Plus };

        self.on.glow(("step", who), at, lit, radius, is_pointed);
        self.press(who, at, lit, radius, is_held);
        self.on.icon_within(at, side, icon, ink, behind);

        self.call(who, || Label::default().untold_unless(false));
        self.target(who, at, Deed::Repeat((stepper.wheeled)(notches)), None);

        if let Some(target) = self.targets.last_mut() {
            target.is_passed_by_keys = true;
        }
    }

    fn draw_the_value(&mut self, stepper: &Stepper<M>, at: Rect, who: u64) {
        let wear = *self.on.wear;
        let radius = self.on.of(RADIUS);
        let lit = lit_on_a_control(self.on.wear);

        let is_open = self.look.raised == Some(stepper.leaf);
        let is_pointed = self.is_pointed(at);

        let behind = if is_pointed { lit } else { wear.lifted };
        let ink = if is_open { wear.accent_ink } else { wear.text };

        self.on.glow(("value", who), at, lit, radius, is_pointed);
        self.on
            .middle(at, &stepper.text, Ink::of(ink, behind).bold_if(is_open));

        self.call(who, || {
            Label::named(stepper.name.as_str()).about(stepper.text.as_str())
        });
        self.target(
            who,
            at,
            Deed::Spin {
                leaf: stepper.leaf,
                wheeled: stepper.wheeled.clone(),
            },
            None,
        );

        if let Some(target) = self.targets.last_mut() {
            target.wheeled = Some(stepper.wheeled.clone());
        }
    }
}

pub fn wide_of_a_stepper<M>(stepper: &Stepper<M>, measure: &Measure) -> f32 {
    const VALUE: f32 = 52.0;
    const WITH_HALVES: f32 = 72.0;

    let least = if stepper.text.chars().any(char::is_alphabetic) {
        WITH_HALVES
    } else {
        VALUE
    };
    let written = measure.width_of(&stepper.text).ceil() + 2.0 * measure.of(BESIDE_THE_VALUE);

    2.0 * measure.of(SIGN) + measure.of(least).max(written)
}

fn lit_on_a_control(wear: &vde_theme::Wear) -> vde_core::Rgb {
    const POINTED: f32 = 0.07;

    mixed(wear.lifted, wear.text, POINTED)
}
