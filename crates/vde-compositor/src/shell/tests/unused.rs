use std::time::Duration;

use vde_wm::{Placement, WindowId};

use super::{Desk, Program};
use crate::shell::{Laid, Piece, Subject};

const AT_REST: Duration = Duration::from_secs(2);
const HALF_WAY: Duration = Duration::from_millis(90);

struct Two {
    desk: Desk,
    ids: [WindowId; 2],
    _programs: [Program; 2],
}

impl Two {
    fn with_the_unused_darker() -> Self {
        let mut desk = Desk::moving();

        desk.shell.darkens_the_unused(true);

        let mut programs = [desk.enter(), desk.enter()];

        for program in &mut programs {
            program.opened(&mut desk, 300, 200);
        }

        let ids: Vec<WindowId> = desk
            .shell
            .desktop
            .lowest_first()
            .map(|window| window.id)
            .collect();
        let mut two = Self {
            desk,
            ids: [ids[0], ids[1]],
            _programs: programs,
        };

        two.settles_after(Duration::ZERO);
        two
    }

    fn settles_after(&mut self, begun: Duration) {
        self.desk.at(begun);
        self.desk.at(begun + AT_REST);
    }

    fn darkness(&self) -> [f32; 2] {
        self.ids.map(|id| {
            let window = self.desk.shell.toplevels[&id].frame;

            self.desk
                .shell
                .laid(Subject::AllAsItMoves)
                .into_iter()
                .find_map(|laid| match laid {
                    Laid::Picture(placed)
                        if placed.piece == Piece::Shade && placed.surface == window =>
                    {
                        Some(placed.opacity)
                    }

                    _ => None,
                })
                .unwrap_or_default()
        })
    }

    fn uses(&mut self, place: usize, now: Duration) {
        self.desk.shell.desktop.raise(self.ids[place]);
        self.desk.shell.is_stale = true;
        self.desk.at(now);
    }
}

#[test]
fn the_window_that_is_used_is_clear_and_the_darkness_goes_over_to_the_other() {
    let mut two = Two::with_the_unused_darker();

    let [dark, clear] = two.darkness();

    assert!(dark > 0.0);
    assert_eq!(clear, 0.0);

    two.uses(0, AT_REST * 2);
    two.desk.at(AT_REST * 2 + HALF_WAY);

    let [clearing, darkening] = two.darkness();

    assert!(clearing > 0.0 && clearing < dark);
    assert!(darkening > 0.0 && darkening < dark);

    two.settles_after(AT_REST * 3);

    assert_eq!(two.darkness(), [0.0, dark]);
    assert!(!two.desk.shell.is_an_unused_one_fading());
}

#[test]
fn nothing_is_darker_once_it_is_turned_off_nor_in_the_picture_of_one_window() {
    let mut two = Two::with_the_unused_darker();

    let of_one_window = two.desk.shell.laid(Subject::Window(two.ids[0]));

    assert!(
        of_one_window
            .iter()
            .all(|laid| !matches!(laid, Laid::Picture(placed) if placed.piece == Piece::Shade))
    );

    two.desk.shell.darkens_the_unused(false);
    two.settles_after(AT_REST * 2);

    assert_eq!(two.darkness(), [0.0, 0.0]);
}

#[test]
fn a_window_that_fills_the_screen_is_never_darker_so_that_a_film_stays_as_it_is() {
    let mut two = Two::with_the_unused_darker();

    let [first, second] = two.ids;

    two.desk.shell.put(first, Placement::Fullscreen);
    two.desk.shell.desktop.raise(second);
    two.settles_after(AT_REST * 2);

    assert_eq!(two.darkness(), [0.0, 0.0]);
}
