use vde_core::{Rect, Size};

use super::{Damage, MOST_AREAS};

const SIZE: Size = Size {
    width: 64,
    height: 32,
};

fn of(areas: &[Rect]) -> Damage {
    let mut damage = Damage::default();

    damage.add(areas, SIZE);
    damage
}

fn read(bytes: &[u8]) -> Vec<[i32; 4]> {
    bytes
        .as_chunks::<16>()
        .0
        .iter()
        .map(|area| {
            let (numbers, _) = area.as_chunks::<4>();

            [0, 1, 2, 3].map(|at| i32::from_ne_bytes(numbers[at]))
        })
        .collect()
}

fn dots(count: usize) -> Vec<Rect> {
    (0..count as i32)
        .map(|at| Rect::new(at * 2, at, 1, 1))
        .collect()
}

#[test]
fn an_area_is_clipped_to_the_picture_and_what_is_outside_or_empty_is_left_out() {
    let damage = of(&[
        Rect::new(-4, -4, 8, 8),
        Rect::new(60, 30, 100, 100),
        Rect::new(64, 0, 4, 4),
        Rect::new(10, 10, 0, 5),
    ]);

    assert_eq!(
        read(&damage.written(MOST_AREAS)),
        [[0, 0, 4, 4], [60, 30, 4, 2], [0, 0, 0, 0]]
    );
}

#[test]
fn a_list_ends_with_an_empty_area_unless_it_fills_all_the_room_there_is() {
    assert_eq!(read(&of(&[]).written(MOST_AREAS)), [[0; 4]]);
    assert_eq!(of(&dots(15)).written(MOST_AREAS).len(), 16 * 16);
    assert_eq!(of(&dots(16)).written(MOST_AREAS).len(), 16 * 16);
    assert_eq!(read(&of(&dots(15)).written(MOST_AREAS))[15], [0; 4]);
    assert_eq!(read(&of(&dots(16)).written(MOST_AREAS))[15], [30, 15, 1, 1]);
    assert!(of(&dots(3)).written(0).is_empty());
}

#[test]
fn past_sixteen_areas_become_the_one_around_them() {
    assert_eq!(
        read(&of(&dots(17)).written(MOST_AREAS)),
        [[0, 0, 33, 17], [0; 4]]
    );
}

#[test]
fn a_reader_with_less_room_than_there_are_areas_is_told_the_one_around_them() {
    let damage = of(&[Rect::new(1, 1, 2, 2), Rect::new(10, 20, 5, 5)]);

    assert_eq!(read(&damage.written(1)), [[1, 1, 14, 24]]);
    assert_eq!(read(&damage.written(2)).len(), 2);
}

#[test]
fn what_was_never_seen_is_joined_to_what_changed_since() {
    let mut told = of(&[Rect::new(8, 8, 4, 4)]);

    told.join(&of(&[Rect::new(0, 0, 2, 2)]), SIZE);

    assert_eq!(
        read(&told.written(MOST_AREAS)),
        [[8, 8, 4, 4], [0, 0, 2, 2], [0; 4]]
    );

    for _ in 0..MOST_AREAS {
        told.join(&of(&[Rect::new(20, 0, 2, 2)]), SIZE);
    }

    assert!(read(&told.written(MOST_AREAS)).len() < MOST_AREAS);
}

#[test]
fn the_whole_picture_is_one_area_of_its_size() {
    assert_eq!(
        read(&Damage::whole(SIZE).written(MOST_AREAS)),
        [[0, 0, 64, 32], [0; 4]]
    );
}

#[test]
fn what_changed_in_yuv_is_told_as_far_as_the_colour_of_its_points_reaches() {
    const ODD: Size = Size {
        width: 101,
        height: 51,
    };

    for (area, reached) in [
        (Rect::new(4, 6, 1, 1), Rect::new(4, 6, 2, 2)),
        (Rect::new(5, 7, 1, 1), Rect::new(4, 6, 4, 2)),
        (Rect::new(4, 6, 2, 2), Rect::new(4, 6, 4, 2)),
        (Rect::new(3, 3, 4, 4), Rect::new(2, 2, 6, 6)),
        (Rect::new(-7, -7, 8, 8), Rect::new(0, 0, 2, 2)),
        (Rect::new(90, 40, 50, 50), Rect::new(90, 40, 10, 10)),
    ] {
        let mut damage = Damage::default();

        damage.add_in_yuv(&[area], ODD.even());

        assert_eq!(damage.areas, [reached], "{area:?}");
    }
}
