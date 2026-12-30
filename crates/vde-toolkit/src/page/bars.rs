use vde_widgets::{Rect, Sketch, mixed};

use super::{Element, Look, Page};

pub const LANE: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarOf {
    Page,
    Region(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bar {
    pub lane: Rect,
    pub thumb: Rect,
    most: f32,
}

impl Bar {
    pub fn drawn(
        of: BarOf,
        view: Rect,
        lane: Rect,
        (scrolled, most): (f32, f32),
        look: &Look<'_>,
        on: &mut Sketch<'_>,
    ) -> Option<Self> {
        const SHORTEST: f32 = 28.0;
        const THIN: f32 = 4.0;
        const WIDE: f32 = 7.0;
        const FAINT: f32 = 0.24;
        const CLEAR: f32 = 0.42;

        const FROM_THE_ENDS: f32 = 3.0;

        if most <= 0.0 {
            return None;
        }

        let away = on.of(FROM_THE_ENDS);
        let lane = Rect {
            y: lane.y + away,
            height: (lane.height - 2.0 * away).max(1.0),
            ..lane
        };

        let height = (lane.height * view.height / (view.height + most))
            .max(on.of(SHORTEST))
            .min(lane.height)
            .round();
        let thumb = Rect {
            y: (lane.y + (lane.height - height) * scrolled / most).round(),
            height,
            ..lane
        };

        let is_held = look.bar_held == Some(of);
        let is_in = |rect: Rect| look.pointed.is_some_and(|(x, y)| rect.holds(x, y));

        let is_wide = is_held || look.bar_held.is_none() && is_in(lane);
        let width = on.of(if is_wide { WIDE } else { THIN });
        let share = if is_wide { CLEAR } else { FAINT };

        on.glow(
            ("scrolled", format!("{of:?}")),
            Rect {
                x: (lane.x + (lane.width - width) / 2.0).round(),
                width,
                ..thumb
            },
            mixed(on.wear.ground, on.wear.text, share),
            width / 2.0,
            is_wide || look.bar_held.is_none() && is_in(view),
        );

        Some(Self { lane, thumb, most })
    }

    pub fn scrolled_to(&self, top: f32) -> f32 {
        let room = (self.lane.height - self.thumb.height).max(1.0);

        ((top - self.lane.y) / room).clamp(0.0, 1.0) * self.most
    }
}

impl<M> Page<M> {
    pub fn bar(&self, of: BarOf) -> Option<Bar> {
        match of {
            BarOf::Page => self.bar,
            BarOf::Region(place) => self.regions.get(place)?.bar,
        }
    }

    pub fn bar_at(&self, x: f32, y: f32) -> Option<BarOf> {
        (0..self.regions.len())
            .rev()
            .map(BarOf::Region)
            .chain([BarOf::Page])
            .find(|of| self.bar(*of).is_some_and(|bar| bar.lane.holds(x, y)))
    }
}

pub fn leaves_room_for_a_bar<M>(inner: &Element<M>) -> bool {
    matches!(inner.bare(), Element::Around((across, _), _) if *across >= LANE)
}
