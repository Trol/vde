use vde_core::{Rect, Size};

pub const MOST_AREAS: usize = 16;
pub const BYTES_OF_AN_AREA: usize = 16;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Damage {
    areas: Vec<Rect>,
}

impl Damage {
    pub fn whole(size: Size) -> Self {
        let mut damage = Self::default();

        damage.add(&[Rect::new(0, 0, size.width, size.height)], size);
        damage
    }

    pub fn add(&mut self, areas: &[Rect], size: Size) {
        let picture = Rect::new(0, 0, size.width, size.height);

        self.areas
            .extend(areas.iter().filter_map(|area| area.shared_with(&picture)));

        if self.areas.len() > MOST_AREAS {
            self.areas = vec![around(&self.areas)];
        }
    }

    pub fn add_in_yuv(&mut self, areas: &[Rect], size: Size) {
        let picture = Rect::new(0, 0, size.width, size.height);
        let reached: Vec<Rect> = areas
            .iter()
            .filter_map(|area| area.shared_with(&picture))
            .map(|area| reached_in_yuv(&area))
            .collect();

        self.add(&reached, size);
    }

    pub fn join(&mut self, other: &Self, size: Size) {
        self.add(&other.areas, size);
    }

    pub fn written(&self, room: usize) -> Vec<u8> {
        let around_all = [around(&self.areas)];
        let told: &[Rect] = if self.areas.len() > room {
            &around_all
        } else {
            &self.areas
        };
        let end = (told.len() < room).then_some(Rect::default());

        told.iter()
            .copied()
            .chain(end)
            .take(room)
            .flat_map(|Rect { origin, size }| [origin.x, origin.y, size.width, size.height])
            .flat_map(i32::to_ne_bytes)
            .collect()
    }
}

fn reached_in_yuv(area: &Rect) -> Rect {
    let (left, top) = (area.origin.x & !1, area.origin.y & !1);
    let right = (area.right() + 2) & !1;
    let bottom = (area.bottom() + 1) & !1;

    Rect::new(left, top, right - left, bottom - top)
}

fn around(areas: &[Rect]) -> Rect {
    let Some((first, rest)) = areas.split_first() else {
        return Rect::default();
    };

    let (left, top, right, bottom) = rest.iter().fold(
        (
            first.origin.x,
            first.origin.y,
            first.right(),
            first.bottom(),
        ),
        |(left, top, right, bottom), area| {
            (
                left.min(area.origin.x),
                top.min(area.origin.y),
                right.max(area.right()),
                bottom.max(area.bottom()),
            )
        },
    );

    Rect::new(left, top, right - left, bottom - top)
}

#[cfg(test)]
mod tests;
