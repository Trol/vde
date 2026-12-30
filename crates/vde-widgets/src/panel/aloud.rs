use vde_words::common;

use super::{Around, Doing, Field, Panel, Shown, fields::Control, matching, options_of, pick_of};
use crate::{Aloud, Kind, words};

impl Panel {
    pub fn aloud(&self, around: &Around<'_>) -> Aloud {
        let fields = self.fields(around);
        let settings = common::settings();
        let label = |wanted: &str| {
            fields
                .iter()
                .find(|field| field.key == wanted)
                .map_or("", |field| field.label)
        };

        match &self.doing {
            Some(Doing::Text { key, field }) => {
                return Aloud::of(Kind::Entry, settings, label(key)).holding(field.text.as_str());
            }

            Some(Doing::Chord { key }) => {
                return Aloud::of(Kind::Item, settings, label(key))
                    .about(words::press_the_new_keys());
            }

            Some(Doing::List { key, typed, at, .. }) => {
                let options = matching(options_of(&fields, key), &typed.text);
                let name = options.get(*at).map_or(words::nothing_found(), |name| name);

                return Aloud::of(Kind::Item, label(key), name);
            }

            Some(Doing::Number { key, typed, .. }) => {
                return Aloud::of(Kind::Entry, settings, label(key)).holding(typed.text.as_str());
            }

            Some(Doing::Beside { key }) if !self.is_among_the_cards => {
                let sought = pick_of(&fields, key).map_or("", |pick| pick.sought);

                return Aloud::of(Kind::Entry, settings, sought)
                    .holding(self.sought_beside.text.as_str());
            }

            Some(Doing::Beside { .. }) | None => {}
        }

        if let Some(field) = self.focused.and_then(|place| fields.get(place)) {
            return self.field_aloud(field, around);
        }

        let seeks = Aloud::of(Kind::Entry, settings, words::find_a_setting());

        match self.shown() {
            Shown::Found => seeks
                .holding(self.seek.text.as_str())
                .about(words::settings_found(fields.len() as u64)),
            shown => seeks.about(shown.name(&around.book.sections())),
        }
    }

    fn field_aloud(&self, field: &Field, around: &Around<'_>) -> Aloud {
        let within = around
            .book
            .sections()
            .get(field.section)
            .map_or("", |section| section.name);
        let card = match &field.control {
            Control::Switch { is_on, .. } => {
                return Aloud::of(Kind::Switch { is_on: *is_on }, within, field.label)
                    .about(field.needs.unwrap_or(field.about));
            }

            Control::Ticks(ticks) if self.is_among_the_cards => {
                if let Some(tick) = ticks.ticks.get(self.card) {
                    return Aloud::of(Kind::Switch { is_on: tick.is_on }, field.label, tick.name)
                        .about(tick.about);
                }

                None
            }

            Control::Button(name) => {
                return Aloud::of(Kind::Button, field.label, *name)
                    .about(field.needs.unwrap_or(field.about));
            }

            Control::Cards(cards) if self.is_among_the_cards => {
                cards.cards.get(self.card).map(|card| card.name.as_str())
            }

            Control::Pick(pick) if self.is_among_the_cards => {
                pick.options.get(self.card).map(String::as_str)
            }

            _ => None,
        };

        match card {
            Some(card) => Aloud::of(Kind::Item, field.label, card),
            None => Aloud::of(
                Kind::Item,
                within,
                words::named_and_shown(field.label, field.control.shown()),
            )
            .about(field.needs.unwrap_or(field.about)),
        }
    }
}
