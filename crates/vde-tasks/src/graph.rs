use std::{rc::Rc, time::Duration};

use vde_core::{Picture, Rgb};
use vde_load::Moment;
use vde_toolkit::{
    Drawn, Element,
    widgets::{Ink, Rect, Sketch},
};

use crate::{naming::Resource, parts::View};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    points: Vec<(f32, f32)>,
}

#[derive(Clone, Debug)]
pub struct User {
    pub name: String,
    pub picture: Option<Picture>,
    pub curve: Curve,
}

#[derive(Clone)]
pub struct Told {
    pub resource: Resource,
    pub used: &'static str,
    pub users: Rc<[User]>,
    pub pointed: Option<(f32, f32)>,
    pub time_at: Rc<dyn Fn(f32) -> String>,
}

impl Curve {
    pub fn of(past: &[(Duration, Moment)], resource: Resource, long: Duration) -> Self {
        let long = long.as_secs_f32().max(1.0);

        Self {
            points: past
                .iter()
                .map(|(ago, moment)| (1.0 - ago.as_secs_f32() / long, resource.of(moment)))
                .collect(),
        }
    }

    pub fn highest(&self) -> f32 {
        self.points
            .iter()
            .map(|(_, value)| *value)
            .fold(0.0, f32::max)
    }

    pub fn at(&self, across: f32) -> Option<f32> {
        const HOLDS_FOR: f32 = 0.05;

        let next = self.points.partition_point(|(at, _)| *at < across);
        let after = self.points.get(next);
        let before = next.checked_sub(1).and_then(|at| self.points.get(at));

        match (before, after) {
            (Some((from, low)), Some((to, high))) => {
                let share = (across - from) / (to - from).max(f32::EPSILON);

                Some(low + (high - low) * share)
            }

            (Some((from, last)), None) => (across - from < HOLDS_FOR).then_some(*last),
            _ => None,
        }
    }
}

pub fn most_of(resource: Resource, curve: &Curve, whole: f32) -> f32 {
    const ROOM_ABOVE: f32 = 1.15;
    const LEAST: f32 = 1_000_000.0;

    match resource {
        Resource::Processor | Resource::Graphics => 1.0,
        Resource::Memory => whole.max(1.0),

        Resource::Disk | Resource::Network => rounded_up((curve.highest() * ROOM_ABOVE).max(LEAST)),
    }
}

fn rounded_up(amount: f32) -> f32 {
    const STEPS: [f32; 6] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0];

    let ten = 10_f32.powf(amount.max(1.0).log10().floor());

    STEPS
        .into_iter()
        .map(|step| step * ten)
        .find(|step| *step >= amount)
        .unwrap_or(ten * 10.0)
}

pub fn small(curve: Curve, most: f32, tall: f32, is_ruled: bool) -> View {
    Element::Drawn(Drawn {
        wide: None,
        tall,
        draw: Rc::new(move |rect, on| {
            if is_ruled {
                let (line, thin) = (on.wear.line, on.thin());
                let middle = (rect.y + rect.height / 2.0).round();

                on.fill(Rect::new(rect.x, middle, rect.width, thin), line, 0.0);
            }

            draw(&curve, most, rect, on);
        }),
    })
}

pub fn large(curve: Curve, most: f32, told: Told) -> View {
    const TALL: f32 = 216.0;
    const LINES: u8 = 4;
    const BESIDE: f32 = 64.0;

    Element::Drawn(Drawn {
        wide: None,
        tall: TALL,
        draw: Rc::new(move |rect, on| {
            let (line, faint, behind, thin) =
                (on.wear.line, on.wear.faint, on.wear.raised, on.thin());
            let beside = on.of(BESIDE);
            let half = on.of(8.0);

            let within = Rect::new(
                rect.x + beside,
                rect.y + half,
                rect.width - beside,
                rect.height - 2.0 * half,
            );

            for at in 0..=LINES {
                let share = f32::from(at) / f32::from(LINES);
                let y = (within.bottom() - within.height * share).round();
                let words = Rect::new(rect.x, y - half, beside - on.of(8.0), 2.0 * half);

                on.fill(Rect::new(within.x, y, within.width, thin), line, 0.0);
                on.left(
                    words,
                    &told.resource.told(most * share),
                    Ink::of(faint, behind).small(),
                );
            }

            draw(&curve, most, within, on);
            draw_the_moment(&curve, most, &told, within, on);
        }),
    })
}

fn draw(curve: &Curve, most: f32, rect: Rect, on: &mut Sketch<'_>) {
    const THICK: f32 = 1.5;
    const BELOW: f32 = 0.05;
    const ALIKE: f32 = 0.05;

    let (accent, thick) = (on.wear.accent, on.of(THICK).max(1.0));
    let columns = rect.width.floor() as usize;
    let height_at = |column: usize| {
        let share = curve.at(column as f32 / rect.width.max(1.0))? / most.max(f32::EPSILON);

        Some(rect.bottom() - thick - (rect.height - thick) * share.clamp(0.0, 1.0))
    };
    let mut begun: Option<(usize, f32)> = None;

    for column in 0..=columns {
        let here = height_at(column).filter(|_| column < columns);
        let goes_on = matches!((begun, here), (Some((_, y)), Some(now)) if (y - now).abs() < ALIKE);

        if goes_on {
            continue;
        }

        if let Some((from, y)) = begun {
            let wide = (column - from) as f32;
            let next = here.unwrap_or(y);
            let (top, bottom) = (y.min(next), y.max(next) + thick);
            let left = rect.x + from as f32;

            on.faded(
                Rect::new(left, y + thick, wide, (rect.bottom() - y - thick).max(0.0)),
                accent,
                BELOW,
                0.0,
            );

            if wide > 1.0 {
                on.fill(Rect::new(left, y, wide - 1.0, thick), accent, 0.0);
            }

            on.fill(
                Rect::new(left + wide - 1.0, top, 1.0, bottom - top),
                accent,
                0.0,
            );
        }

        begun = here.map(|y| (column, y));
    }
}

fn draw_the_moment(curve: &Curve, most: f32, told: &Told, within: Rect, on: &mut Sketch<'_>) {
    const SHOWN: usize = 3;
    const WIDE: f32 = 196.0;
    const ROW: f32 = 22.0;
    const AWAY: f32 = 12.0;
    const DOT: f32 = 7.0;

    let Some((x, y)) = told.pointed.filter(|(x, y)| {
        (within.x..within.right()).contains(x) && (within.y..within.bottom()).contains(y)
    }) else {
        return;
    };
    let across = (x - within.x) / within.width.max(1.0);
    let Some(value) = curve.at(across) else {
        return;
    };

    let mut users: Vec<(&User, f32)> = told
        .users
        .iter()
        .filter_map(|user| Some((user, user.curve.at(across)?)))
        .filter(|(_, used)| !told.resource.told_if_any(*used).is_empty())
        .collect();

    users.sort_by(|(_, one), (_, other)| other.total_cmp(one));
    users.truncate(SHOWN);

    let (faint, text, accent, card, thin) = (
        on.wear.faint,
        on.wear.text,
        on.wear.accent,
        on.wear.raised,
        on.thin(),
    );
    let height = within.bottom() - (within.height * (value / most).clamp(0.0, 1.0));

    on.fill(
        Rect::new(x.round(), within.y, thin, within.height),
        faint,
        0.0,
    );
    on.dot(Rect::new(x.round(), height, thin, 0.0), DOT, accent);

    let row = on.of(ROW);
    let (wide, away) = (on.of(WIDE), on.of(AWAY));
    let tall = row * (users.len() + 2) as f32 + on.of(12.0);

    let fits_after = x + away + wide <= within.right();
    let left = if fits_after {
        x + away
    } else {
        x - away - wide
    };
    let top = (y - tall / 2.0).clamp(within.y, (within.bottom() - tall).max(within.y));

    let place = Rect::new(left.round(), top.round(), wide, tall);

    on.card(place, card, on.of(9.0));

    let line_at = |line: usize| {
        Rect::new(
            place.x + away,
            place.y + on.of(6.0) + row * line as f32,
            wide - 2.0 * away,
            row,
        )
    };
    let (first, second) = (line_at(0), line_at(1));
    let lines: Vec<Rect> = (0..users.len()).map(|at| line_at(at + 2)).collect();

    on.left(first, &(told.time_at)(across), Ink::of(faint, card).small());
    told_in_a_line(
        second,
        (told.used, None),
        &told.resource.told(value),
        text,
        card,
        on,
    );

    for ((user, used), line) in users.into_iter().zip(lines) {
        told_in_a_line(
            line,
            (&user.name, user.picture.as_ref()),
            &told.resource.told(used),
            text,
            card,
            on,
        );
    }
}

fn told_in_a_line(
    line: Rect,
    (name, picture): (&str, Option<&Picture>),
    value: &str,
    ink: Rgb,
    behind: Rgb,
    on: &mut Sketch<'_>,
) {
    let wide = on.right(line, value, Ink::of(ink, behind).small().bold());
    let side = on.of(14.0);
    let before = picture.map_or(0.0, |picture| {
        on.picture_amid(
            Rect {
                width: side,
                ..line
            },
            side,
            picture,
        );
        side + on.of(7.0)
    });

    on.left(
        Rect {
            x: line.x + before,
            width: (line.width - before - wide - on.of(8.0)).max(0.0),
            ..line
        },
        name,
        Ink::of(ink, behind).small(),
    );
}
