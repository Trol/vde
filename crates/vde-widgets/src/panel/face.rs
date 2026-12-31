use vde_words::numbers;

use super::{
    Around, Doing, Hit, Panel, Shown,
    controls::{Style, draw_a_card, draw_control, draw_ring, draw_undo},
    fields::{Cards, Control, Field, Ticks},
    list::{Choices, Sought as Words, draw_choices, draw_search},
    page::{Item, Page},
    ticks::draw_a_tick,
};
use crate::{
    Along, Coming, Entrance, Glider, Icon, Ink, Rect, Size, Sketch, draw_field, named, words,
};

const BEFORE_A_NAME: f32 = 35.0;

pub struct Face<'a> {
    pub panel: &'a Panel,
    pub fields: &'a [Field],
    pub page: &'a Page,
    pub around: &'a Around<'a>,
    pub style: Style,
}

struct Place {
    rect: Rect,
    icon: Icon,
    name: &'static str,
    count: Option<usize>,
    is_shown: bool,
    is_pointed: bool,
}

impl Face<'_> {
    pub fn draw(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;

        on.come(Coming {
            fades: false,
            ..Coming::from(Entrance::Settings, (on.of(26.0), 0.0))
        });
        self.draw_the_nav(on);
        on.left(
            page.title,
            self.panel.shown().name(&self.around.book.sections()),
            Ink::of(wear.text, wear.ground).sized(Size::Large).bold(),
        );
        self.draw_the_head(on);

        on.clip_to(Some(page.view));
        self.come_to_the_page(on);
        self.draw_nothing_found(on);

        for (place, heading) in page.headings.iter().enumerate() {
            if self.is_seen(heading.rect) {
                let colour = if self.is_over(Hit::Heading(place)) {
                    wear.text
                } else {
                    wear.faint
                };

                on.left(
                    heading.rect,
                    &heading.text,
                    Ink::of(colour, wear.ground).small().bold(),
                );
            }
        }

        for (place, field, item) in self.seen() {
            self.draw_a_row(place, field, item, on);
        }

        on.entered();
        self.draw_what_is_beside(on);
        on.scrolled(
            "page",
            page.view,
            (page.scrolled, page.most),
            self.panel.is_scrolled_by_hand,
        );
        on.clip_to(None);
        on.entered();
    }

    fn is_focused(&self, place: usize) -> bool {
        self.panel.is_led_by_keys && self.panel.focused == Some(place)
    }

    fn hover(&self, place: usize) -> Option<Hit> {
        self.panel.hover.filter(|hit| hit.place() == Some(place))
    }

    fn is_over(&self, wanted: Hit) -> bool {
        self.panel.hover == Some(wanted)
    }

    fn is_seen(&self, rect: Rect) -> bool {
        let view = self.page.view;
        let beyond = self.reach();

        rect.bottom() > view.y - beyond && rect.y < view.bottom() + beyond
    }

    fn reach(&self) -> f32 {
        self.page.view.height / 2.0
    }

    fn come_to_the_page(&self, on: &mut Sketch<'_>) {
        let shown = named(self.panel.shown());

        on.come(Coming {
            reach: self.reach(),
            fades: false,
            is_held: self.panel.is_scrolled_by_hand,
            ..Coming::from(Entrance::Page(shown), (0.0, on.of(14.0))).at((0.0, -self.page.scrolled))
        });
    }

    fn seen(&self) -> impl Iterator<Item = (usize, &Field, &Item)> {
        self.fields
            .iter()
            .zip(&self.page.items)
            .enumerate()
            .map(|(place, (field, item))| (place, field, item))
            .filter(|(place, ..)| self.page.beside.is_none_or(|beside| beside.place != *place))
            .filter(|(.., item)| {
                let cards = Rect {
                    height: item.cards.tall(),
                    ..item.cards.at
                };

                self.is_seen(item.row) || item.cards.count > 0 && self.is_seen(cards)
            })
    }

    fn draw_the_nav(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let nav = &self.page.nav;
        let shown = self.panel.shown();
        let is_seeking = shown == Shown::Found;

        on.fill(
            Rect {
                x: nav.whole.right() - on.thin(),
                width: on.thin(),
                ..nav.whole
            },
            wear.line,
            0.0,
        );
        self.draw_seek(on.of(8.0), on);

        let sections = self.around.book.sections();

        for (place, (section, rect)) in sections.iter().zip(&nav.sections).enumerate() {
            let found = self
                .fields
                .iter()
                .filter(|field| field.section == place)
                .count();

            self.draw_a_place(
                &Place {
                    rect: *rect,
                    icon: section.icon,
                    name: section.name,
                    count: is_seeking.then_some(found),
                    is_shown: shown == Shown::Section(place),
                    is_pointed: self.is_over(Hit::Nav(place)),
                },
                on,
            );
        }

        for (place, (name, rect)) in nav.groups.iter().enumerate() {
            let is_shown = self.page.active == place;
            let is_pointed = self.is_over(Hit::Group(place));

            let behind = if is_pointed { wear.raised } else { wear.ground };
            let colour = if is_shown {
                wear.accent_ink
            } else if is_pointed {
                wear.text
            } else {
                wear.faint
            };
            let left = rect.x + on.of(BEFORE_A_NAME);

            on.glow(("group", place), *rect, wear.raised, on.of(6.0), is_pointed);
            on.left(
                Rect {
                    x: left,
                    width: (rect.right() - left).max(0.0),
                    ..*rect
                },
                name,
                Ink::of(colour, behind).small(),
            );
        }

        let changed = nav.changed;

        on.fill(
            Rect {
                y: changed.y - on.of(7.0),
                height: on.thin(),
                ..changed
            },
            wear.line,
            0.0,
        );
        self.draw_a_place(
            &Place {
                rect: changed,
                icon: Icon::Pencil,
                name: Shown::Changed.name(&sections),
                count: Some(
                    self.around
                        .book
                        .fields()
                        .iter()
                        .filter(|field| field.is_said && field.is_a_change)
                        .count(),
                ),
                is_shown: shown == Shown::Changed,
                is_pointed: self.is_over(Hit::Changed),
            },
            on,
        );
    }

    fn draw_a_place(&self, place: &Place, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let radius = on.of(8.0);
        let rect = place.rect;
        let is_lit = place.is_shown || place.is_pointed;

        let behind = if place.is_shown {
            wear.lifted
        } else if place.is_pointed {
            wear.raised
        } else {
            wear.ground
        };
        let colour = if is_lit { wear.text } else { wear.faint };
        let icon = Rect {
            x: rect.x + on.of(10.0),
            width: on.of(16.0),
            ..rect
        };
        let left = rect.x + on.of(BEFORE_A_NAME);

        on.glow(
            ("nav", place.name),
            rect,
            wear.raised,
            radius,
            place.is_pointed && !place.is_shown,
        );

        if place.is_shown {
            on.gliding(Glider::Section, Along::Down, rect, behind, radius);
        }

        on.icon_within(
            icon,
            15.0,
            place.icon,
            if place.is_shown {
                wear.accent_ink
            } else {
                colour
            },
            behind,
        );

        let within = Rect {
            x: left,
            width: (rect.right() - on.of(10.0) - left).max(0.0),
            ..rect
        };
        let taken = place.count.filter(|count| *count > 0).map_or(0.0, |count| {
            on.right(
                within,
                &numbers().whole(count as u64),
                Ink::of(wear.accent_ink, behind).small(),
            ) + on.of(6.0)
        });

        on.left(
            Rect {
                width: (within.width - taken).max(0.0),
                ..within
            },
            place.name,
            Ink::of(colour, behind),
        );
    }

    fn draw_seek(&self, radius: f32, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let seek = self.page.nav.seek;
        let has_the_keys = self.panel.focused.is_none();

        let is_sought = has_the_keys && self.panel.is_seeking();
        let edge = if is_sought {
            wear.accent_ink
        } else {
            wear.line
        };

        on.fill(seek, wear.raised, radius);
        on.border(seek, edge, radius, on.thin());

        let aside = on.of(10.0);
        let icon = Rect::new(seek.x + aside, seek.y, on.of(14.0), seek.height);
        let left = icon.right() + on.of(8.0);

        let within = Rect {
            x: left,
            width: (seek.right() - aside - left).max(0.0),
            ..seek
        };

        on.icon_within(icon, 14.0, Icon::Search, wear.faint, wear.raised);

        if let Some(struck) = self.panel.struck {
            on.left(within, &struck.to_string(), Ink::of(wear.text, wear.raised));
            return;
        }

        draw_field(
            &self.panel.seek,
            within,
            words::find_a_setting(),
            has_the_keys && self.panel.doing.is_none(),
            wear.raised,
            on,
        );
    }

    fn draw_the_head(&self, on: &mut Sketch<'_>) {
        let book = self.around.book;
        let trying = self.panel.trying(self.fields, self.page, book);

        if let (Some(head), Some(trying)) = (self.page.head, trying) {
            book.draw_the_head(&trying, head, on);
        }
    }

    fn draw_a_row(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let row = item.row;

        if let Control::Cards(cards) = &field.control {
            self.two_lines(row, field, on);
            self.draw_cards(place, cards, item, on);
            return;
        }

        let text = Rect {
            width: (item.undo.x - row.x - on.of(4.0)).max(0.0),
            ..row
        };

        if let Control::Chords(_) = field.control {
            on.left(text, field.label, Ink::of(wear.text, wear.ground));
        } else {
            self.two_lines(text, field, on);
        }

        if let Control::Ticks(ticks) = &field.control {
            self.draw_ticks(place, field, ticks, item, on);
        }

        draw_control(
            field,
            item,
            self.panel.doing.as_ref(),
            self.hover(place),
            &self.style,
            on,
        );

        if field.is_said {
            draw_undo(
                &field.key,
                item.undo,
                self.style.ground,
                self.is_over(Hit::Undo(place)),
                on,
            );
        }

        self.draw_ring(place, field, item, on);
    }

    fn two_lines(&self, within: Rect, field: &Field, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let first = on.measure.plain.height;
        let second = on.measure.small.height;

        let top = (within.y + (within.height - first - second) / 2.0).round();
        let colour = if field.needs.is_some() {
            wear.faint
        } else {
            wear.text
        };

        on.left(
            Rect {
                y: top,
                height: first,
                ..within
            },
            field.label,
            Ink::of(colour, wear.ground),
        );
        on.left(
            Rect {
                y: top + first,
                height: second,
                ..within
            },
            field.needs.unwrap_or(field.about),
            Ink::of(wear.faint, wear.ground).small(),
        );
    }

    fn draw_ring(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        let is_under_it =
            self.panel.is_among_the_cards && matches!(field.control, Control::Ticks(_));

        if !self.is_focused(place) || item.control.width == 0.0 || is_under_it {
            return;
        }

        let radius = match &field.control {
            Control::Switch { .. } => item.control.height / 2.0,
            _ => self.style.radius,
        };

        draw_ring(item.control, radius, on);
    }

    fn draw_ticks(
        &self,
        place: usize,
        field: &Field,
        ticks: &Ticks,
        item: &Item,
        on: &mut Sketch<'_>,
    ) {
        let is_led_here = self.is_focused(place) && self.panel.is_among_the_cards;

        for ((card, row), tick) in item.cards.all().zip(&ticks.ticks) {
            if self.is_seen(row) {
                let is_focused = is_led_here && self.panel.card == card;
                let is_pointed = self.is_over(Hit::Card(place, card));

                draw_a_tick(tick, row, (is_focused, is_pointed), on);
            }
        }

        let pointed = match self.panel.hover {
            Some(Hit::Chip(chip)) => Some(chip),
            _ => None,
        };

        if let Some(preview) = self.panel.preview(field, item, self.page, on.measure) {
            preview.draw(self.panel.chip, pointed, on);
        }
    }

    fn draw_cards(&self, place: usize, cards: &Cards, item: &Item, on: &mut Sketch<'_>) {
        for ((card, rect), shown) in item.cards.all().zip(&cards.cards) {
            if !self.is_seen(rect) {
                continue;
            }

            let is_focused = self.is_focused(place) && self.panel.card == card;
            let is_pointed = matches!(
                self.panel.hover,
                Some(Hit::Card(field, over) | Hit::Copy(field, over))
                    if field == place && over == card
            );

            draw_a_card(
                shown,
                cards.can_be_copied,
                rect,
                (is_focused, is_pointed),
                on,
            );
        }
    }

    fn draw_what_is_beside(&self, on: &mut Sketch<'_>) {
        let Some(beside) = self.page.beside else {
            return;
        };
        let field = &self.fields[beside.place];
        let Control::Pick(pick) = &field.control else {
            return;
        };
        let wear = *on.wear;
        let options: Vec<&String> = pick.options.iter().collect();

        let is_sought =
            matches!(&self.panel.doing, Some(Doing::Beside { key }) if *key == field.key);
        let is_led_here = self.is_focused(beside.place) || is_sought;
        let pointed = match self.panel.hover {
            Some(Hit::Beside(place, row)) if place == beside.place => Some(row),
            _ => None,
        };

        if let Some(search) = self.page.search {
            draw_search(
                search,
                &Words {
                    typed: &self.panel.sought_beside,
                    unless_typed: pick.sought,
                    count: options.len(),
                    has_the_keys: is_sought,
                },
                wear,
                on,
            );
        }

        draw_choices(
            &beside,
            &Choices {
                options: &options,
                pick,
                at: is_led_here.then_some(self.panel.card),
                pointed,
            },
            wear,
            on,
        );
        on.scrolled(
            "beside",
            beside.within,
            (beside.scrolled, beside.most),
            self.panel.is_scrolled_by_hand,
        );
    }

    fn draw_nothing_found(&self, on: &mut Sketch<'_>) {
        if !self.fields.is_empty() || self.panel.shown().section().is_some() {
            return;
        }

        let page = self.page;
        let sought = match self.panel.struck {
            Some(struck) => words::nothing_is_bound_to(crate::keys_in_words(&struck.to_string())),
            None => words::no_setting_has(self.panel.seek.text.trim()),
        };

        on.left(
            Rect {
                y: page.view.y,
                height: on.of(30.0),
                ..page.title
            },
            &sought,
            Ink::of(on.wear.faint, self.style.ground),
        );
    }
}
