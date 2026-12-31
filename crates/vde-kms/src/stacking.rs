use drm::control::PlaneType;

use crate::pairing::paired;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Height {
    pub now: u64,
    pub reaches: Option<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stacked {
    pub kind: PlaneType,
    pub height: Option<Height>,
    pub lies_on: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rises {
    pub plane: usize,
    pub to: u64,
}

impl Height {
    pub const fn told(self) -> Option<u64> {
        match self.reaches {
            Some(_) => Some(self.now),
            None => None,
        }
    }

    fn between(self, beneath: u64, above: Option<u64>) -> Option<u64> {
        let is_between =
            |height: &u64| *height > beneath && above.is_none_or(|above| *height < above);

        Some(self.now).filter(is_between).or_else(|| {
            let (least, most) = self.reaches?;

            Some(least.max(beneath.checked_add(1)?))
                .filter(|height| *height <= most)
                .filter(is_between)
        })
    }
}

pub(crate) fn raised_for_each(crtcs: usize, planes: &[Stacked]) -> Vec<Option<Rises>> {
    let possible: Vec<Vec<Rises>> = (0..crtcs).map(|crtc| rising_on(crtc, planes)).collect();
    let places: Vec<Vec<usize>> = possible
        .iter()
        .map(|possible| possible.iter().map(|rises| rises.plane).collect())
        .collect();

    paired(&places)
        .into_iter()
        .zip(&possible)
        .map(|(plane, possible)| {
            possible
                .iter()
                .find(|rises| Some(rises.plane) == plane)
                .copied()
        })
        .collect()
}

fn rising_on(crtc: usize, planes: &[Stacked]) -> Vec<Rises> {
    let heights_of = |kind| -> Option<Vec<u64>> {
        planes
            .iter()
            .filter(|plane| plane.kind == kind && plane.lies_on.contains(&crtc))
            .map(|plane| Some(plane.height?.now))
            .collect()
    };

    let beneath = heights_of(PlaneType::Primary).and_then(|heights| heights.into_iter().max());
    let (Some(beneath), Some(pointers)) = (beneath, heights_of(PlaneType::Cursor)) else {
        return Vec::new();
    };
    let above = pointers.into_iter().min();

    let mut rising: Vec<Rises> = planes
        .iter()
        .enumerate()
        .filter(|(_, plane)| plane.kind == PlaneType::Overlay && plane.lies_on.contains(&crtc))
        .filter_map(|(at, plane)| {
            Some(Rises {
                plane: at,
                to: plane.height?.between(beneath, above)?,
            })
        })
        .collect();

    rising.sort_by_key(|rises| planes[rises.plane].lies_on.len());
    rising
}

#[cfg(test)]
mod tests {
    use drm::control::PlaneType::{self, Cursor, Overlay, Primary};

    use super::{Height, Rises, Stacked, raised_for_each};

    fn plane(kind: PlaneType, height: Option<Height>, lies_on: &[usize]) -> Stacked {
        Stacked {
            kind,
            height,
            lies_on: lies_on.to_vec(),
        }
    }

    const fn fixed(now: u64) -> Option<Height> {
        Some(Height { now, reaches: None })
    }

    const fn free(now: u64, least: u64, most: u64) -> Option<Height> {
        Some(Height {
            now,
            reaches: Some((least, most)),
        })
    }

    const fn rises(plane: usize, to: u64) -> Option<Rises> {
        Some(Rises { plane, to })
    }

    fn on_one(beneath: Option<Height>, overlay: Option<Height>, pointer: Option<Height>) -> bool {
        let planes = [
            plane(Primary, beneath, &[0]),
            plane(Overlay, overlay, &[0]),
            plane(Cursor, pointer, &[0]),
        ];

        raised_for_each(1, &planes)[0].is_some()
    }

    #[test]
    fn a_plane_is_used_only_where_it_truly_lies_between_the_primary_and_the_pointer() {
        assert!(on_one(fixed(0), fixed(1), fixed(2)));

        assert!(!on_one(fixed(1), fixed(0), fixed(2)));
        assert!(!on_one(fixed(1), fixed(1), fixed(2)));
        assert!(!on_one(fixed(0), fixed(2), fixed(2)));
        assert!(!on_one(fixed(0), fixed(3), fixed(2)));
    }

    #[test]
    fn a_plane_is_not_used_where_nobody_says_how_high_the_planes_lie() {
        assert!(!on_one(None, fixed(1), fixed(2)));
        assert!(!on_one(fixed(0), None, fixed(2)));
        assert!(!on_one(fixed(0), fixed(1), None));
    }

    #[test]
    fn a_screen_without_a_plane_for_the_pointer_needs_only_one_above_the_primary() {
        let planes = [
            plane(Primary, fixed(0), &[0]),
            plane(Overlay, fixed(1), &[0]),
        ];

        assert_eq!(raised_for_each(1, &planes), [rises(1, 1)]);
        assert_eq!(raised_for_each(1, &planes[1..]), [None]);
    }

    #[test]
    fn a_plane_left_too_low_is_raised_where_its_height_can_be_chosen() {
        let planes = |overlay, pointer| {
            [
                plane(Primary, free(3, 0, 254), &[0]),
                plane(Overlay, overlay, &[0]),
                plane(Cursor, pointer, &[0]),
            ]
        };

        let raised = |overlay, pointer| raised_for_each(1, &planes(overlay, pointer))[0];

        assert_eq!(raised(free(1, 0, 254), fixed(255)), rises(1, 4));
        assert_eq!(raised(free(7, 0, 254), fixed(255)), rises(1, 7));
        assert_eq!(raised(free(1, 6, 254), fixed(255)), rises(1, 6));
        assert_eq!(raised(free(1, 0, 3), fixed(255)), None);
        assert_eq!(raised(free(1, 0, 254), fixed(4)), None);
    }

    #[test]
    fn a_plane_that_fits_several_screens_belongs_to_one_and_each_has_one_at_most() {
        let shared = [
            plane(Primary, fixed(0), &[0]),
            plane(Primary, fixed(0), &[1]),
            plane(Overlay, fixed(1), &[0, 1]),
            plane(Cursor, fixed(9), &[0]),
            plane(Cursor, fixed(9), &[1]),
        ];

        assert_eq!(raised_for_each(2, &shared), [rises(2, 1), None]);

        let mut with_one_of_its_own = shared.to_vec();

        with_one_of_its_own.push(plane(Overlay, fixed(2), &[0]));

        assert_eq!(
            raised_for_each(2, &with_one_of_its_own),
            [rises(5, 2), rises(2, 1)]
        );

        let mut with_many = shared.to_vec();

        with_many.extend([3, 4, 5].map(|height| plane(Overlay, fixed(height), &[1])));

        assert_eq!(raised_for_each(2, &with_many), [rises(2, 1), rises(5, 3)]);
    }

    #[test]
    fn neither_a_primary_nor_a_pointers_plane_is_ever_taken() {
        let planes = [
            plane(Primary, fixed(0), &[0, 1]),
            plane(Primary, fixed(1), &[0, 1]),
            plane(Cursor, fixed(2), &[0, 1]),
            plane(Cursor, fixed(3), &[0, 1]),
        ];

        assert_eq!(raised_for_each(2, &planes), [None, None]);
    }

    #[test]
    fn only_a_height_that_can_be_chosen_is_told() {
        assert_eq!(free(3, 0, 9).and_then(Height::told), Some(3));
        assert_eq!(fixed(3).and_then(Height::told), None);
    }
}
