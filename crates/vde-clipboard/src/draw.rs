use std::{ops::Range, sync::Arc, time::SystemTime};

use vde_core::Rgb;
use vde_toolkit::{
    syntax::{Kind, Language, State, scan},
    theme::{CodeColours, Wear, contrast, mixed},
    widgets::{
        Along, Coming, Entrance, Glider, Icon, Ink, Moving, Rect, Size, Sketch, Tint, draw_field,
        named,
    },
};
use vde_words::common;

use crate::{
    history::{Deed, History, Part},
    kept::Kept,
    kind::{Sort, What, Written},
    layout::{Bar, Body, Layout, PREVIEW_AROUND, PREVIEW_LINE, Preview, Row},
    words,
};

#[derive(Clone, Copy, Debug)]
pub struct Colours {
    pub card: Rgb,
    pub raised: Rgb,
    pub field: Rgb,
    pub press: Rgb,
    pub chosen: Rgb,
    pub lifted: Rgb,
    pub edge: Rgb,
    pub ink: Rgb,
    pub soft: Rgb,
    pub mute: Rgb,
    pub mark: Rgb,
}

impl Colours {
    pub fn of(wear: &Wear) -> Self {
        const WHITE: Rgb = Rgb::new(255, 255, 255);

        let is_dark = contrast(WHITE, wear.ground) > contrast(Rgb::new(0, 0, 0), wear.ground);
        let card = if is_dark { wear.bar } else { wear.ground };

        Self {
            card,
            raised: if is_dark { wear.raised } else { WHITE },
            field: if is_dark { wear.ground } else { WHITE },
            press: mixed(card, wear.text, 0.12),
            chosen: mixed(card, wear.accent, if is_dark { 0.18 } else { 0.14 }),
            lifted: wear.lifted,
            edge: wear.line,
            ink: wear.text,
            soft: mixed(wear.faint, wear.text, 0.6),
            mute: wear.faint,
            mark: mixed(card, wear.accent, if is_dark { 0.4 } else { 0.28 }),
        }
    }
}

impl History {
    pub fn draw(&self, whole: Rect, on: &mut Sketch<'_>) {
        let laid = self.laid(whole, on.measure);
        let colours = Colours::of(on.wear);
        let radius = on.of(12.0);
        let thin = on.thin();
        let reach = on.of(30.0);

        on.come(Coming {
            is_there: true,
            ..Coming::from(Entrance::Palette, (0.0, 0.0))
        });
        on.moving(Moving::Card {
            who: Glider::Palette,
            along: Along::Down,
            rect: laid.card,
            tint: Tint::solid(colours.card),
            edge: colours.edge,
            radius,
            width: thin,
            reach,
        });
        on.moving(Moving::ClipTo(Glider::Palette));

        if self.is_empty_handed() {
            draw_nothing_copied(laid.card, colours, on);
        } else {
            self.draw_the_head(&laid, colours, on);
            self.draw_the_rows(&laid, colours, on);
            self.draw_the_foot(&laid, colours, on);
        }

        on.entered();

        if let Some(preview) = &laid.preview {
            let is_edited = matches!(preview.content, Body::Editor);

            lay_beside(preview.card, colours.card, radius, is_edited, colours, on);
            on.moving(Moving::ClipTo(Glider::Of(who_lies_beside())));
            self.draw_the_preview(preview, colours, on);
            on.entered();
        } else if let Some(bar) = &laid.bar {
            lay_beside(bar.rect, colours.raised, on.of(9.0), false, colours, on);
            self.draw_the_bar(bar, whole, colours, on);
            on.entered();
        }
    }

    fn draw_the_head(&self, laid: &Layout, colours: Colours, on: &mut Sketch<'_>) {
        let accent = on.wear.accent;

        if let Some(field) = laid.field {
            let radius = on.of(8.0);
            let thin = on.thin();

            on.fill(field, colours.field, radius);
            on.border(field, accent, radius, thin);

            let sign = Rect::new(field.x + on.of(9.0), field.y, on.of(15.0), field.height);
            let typed = Rect {
                x: field.x + on.of(34.0),
                width: field.width - on.of(34.0 + 9.0),
                ..field
            };

            on.icon_within(sign, 15.0, Icon::Search, colours.mute, colours.field);
            draw_field(
                &self.field,
                typed,
                words::type_to_search(),
                true,
                colours.field,
                on,
            );
        }

        if let Some(sweep) = laid.sweep {
            let is_pointed = self.pointed == Some(Part::Sweep);
            let ground = if is_pointed {
                colours.press
            } else {
                colours.lifted
            };
            let ink = if is_pointed {
                colours.ink
            } else {
                colours.soft
            };
            let radius = on.of(6.0);
            let sign = Rect::new(sweep.x + on.of(9.0), sweep.y, on.of(13.0), sweep.height);
            let name = Rect {
                x: sign.right() + on.of(6.0),
                width: sweep.right() - sign.right() - on.of(6.0),
                ..sweep
            };

            on.fill(sweep, ground, radius);
            on.icon_within(sign, 13.0, Icon::Broom, ink, ground);
            on.left(name, words::clear_all(), Ink::of(ink, ground).small());
        }
    }

    fn draw_the_rows(&self, laid: &Layout, colours: Colours, on: &mut Sketch<'_>) {
        if let Some(rule) = laid.rule {
            on.fill(rule, colours.edge, 0.0);
        }

        if self.count() == 0 && self.is_searching() {
            let top = Rect {
                y: laid.recent_view.y + on.of(8.0),
                height: on.of(40.0),
                ..laid.card
            };

            on.middle(
                top,
                words::nothing_found(),
                Ink::of(colours.mute, colours.card),
            );
            return;
        }

        for (view, is_pinned) in [(laid.recent_view, false), (laid.pinned_view, true)] {
            let outer = on.clip_within(view);

            for row in &laid.rows {
                if (row.row >= self.recent.len()) == is_pinned {
                    self.draw_a_row(*row, colours, on);
                }
            }

            on.clip_to(outer);
        }

        for (name, view, at) in [
            ("copied", laid.recent_view, (laid.scrolled, laid.most)),
            (
                "pinned",
                laid.pinned_view,
                (laid.pinned_scrolled, laid.pinned_most),
            ),
        ] {
            let at = (on.of(at.0), on.of(at.1));

            on.scrolled(name, view, at, false);
        }
    }

    fn draw_a_row(&self, Row { row, rect }: Row, colours: Colours, on: &mut Sketch<'_>) {
        let Some(kept) = self.at(row) else {
            return;
        };

        let is_chosen = row == self.chosen;
        let is_pressed = self.pressed == Some(Part::Row(row));
        let radius = on.of(7.0);
        let accent = on.wear.accent;

        let behind = if is_pressed {
            colours.press
        } else if is_chosen {
            colours.chosen
        } else {
            colours.card
        };

        let which = Arc::as_ptr(&kept.copied).addr();

        on.glow(("chosen", which), rect, colours.chosen, radius, is_chosen);
        on.glow(("pressed", which), rect, colours.press, radius, is_pressed);

        if is_chosen && self.is_ringed && self.bar.flatten().is_none() {
            let wide = on.of(2.0);

            on.border(rect, accent, radius, wide);
        }

        let number = Rect::new(rect.x + on.of(4.0), rect.y, on.of(14.0), rect.height);

        if row < self.recent.len().min(9) {
            on.middle(
                number,
                &(row + 1).to_string(),
                Ink::of(colours.mute, behind).sized(Size::Code),
            );
        }

        let glyph = Rect::new(
            number.right() + on.of(8.0),
            rect.y,
            on.of(18.0),
            rect.height,
        );
        let left = if let Some(seen) = kept.what.seen() {
            let (wide, tall) = if rect.height > on.of(56.0) {
                (96.0, 48.0)
            } else {
                (84.0, 42.0)
            };

            let (wide, tall) = (on.of(wide).round(), on.of(tall).round());

            let thumbnail = Rect::new(
                glyph.x,
                (rect.y + (rect.height - tall) / 2.0).round(),
                wide,
                tall,
            );

            on.picture(thumbnail, &seen.small);
            thumbnail.right() + on.of(8.0)
        } else {
            self.draw_the_sign(kept, glyph, colours.mute, behind, on);
            glyph.right() + on.of(8.0)
        };

        let mut right = rect.right() - on.of(8.0);

        if kept.is_pinned() {
            let side = on.of(14.0).round();
            let pin = Rect::new(right - side, rect.y, side, rect.height);
            let ink = on.wear.accent_ink;

            on.icon_within(pin, 13.0, Icon::Pin, ink, behind);
            right -= side + on.of(8.0);
        } else if let Some(icon) = self
            .signs
            .program(kept)
            .and_then(|program| program.icon.as_ref())
        {
            let side = on.of(14.0).round();
            let place = Rect::new(right - side, rect.y, side, rect.height).centered(side, side);

            on.picture(place, icon);
            right -= side + on.of(8.0);
        }

        if is_chosen
            && !kept.is_pinned()
            && let Some(age) = kept.copied_at.map(age_of)
        {
            let wide = on.measure.width_in(Size::Small, &age).ceil();
            let place = Rect::new(right - wide, rect.y, wide, rect.height);

            on.left(place, &age, Ink::of(colours.mute, behind).small());
            right -= wide + on.of(8.0);
        }

        let text = Rect::new(left, rect.y, (right - left).max(0.0), rect.height);

        self.draw_the_line(kept, text, behind, colours, on);
    }

    fn draw_the_sign(
        &self,
        kept: &Kept,
        place: Rect,
        colour: Rgb,
        behind: Rgb,
        on: &mut Sketch<'_>,
    ) {
        if let What::Text(Written {
            sort: Sort::Colour(shown),
            ..
        }) = *kept.what
        {
            let side = on.of(16.0).round();
            let swatch = place.centered(side, side);
            let radius = on.of(6.0);
            let (thin, edge) = (on.thin(), mixed(shown, on.wear.faint, 0.35));

            on.fill(swatch, shown, radius);
            on.border(swatch, edge, radius, thin);
            return;
        }

        if let Some(file) = self.signs.file(&kept.what) {
            let side = on.of(17.0).round();

            on.picture_amid(place, side, file);
            return;
        }

        let icon = match &*kept.what {
            What::Text(written) => match written.sort {
                Sort::Short | Sort::Colour(_) => Icon::Letters,
                Sort::Long => Icon::Paragraph,
                Sort::Link => Icon::Link,
                Sort::Code(_) => Icon::Code,
            },
            What::Files { .. } | What::Other { .. } => Icon::File,
            What::Picture { .. } => Icon::Image,
        };

        on.icon_within(place, 15.0, icon, colour, behind);
    }

    fn draw_the_line(
        &self,
        kept: &Kept,
        place: Rect,
        behind: Rgb,
        colours: Colours,
        on: &mut Sketch<'_>,
    ) {
        let is_found_by_its_kind = kept.what.is_called(&self.query().trim().to_lowercase());
        let words = if is_found_by_its_kind {
            Vec::new()
        } else {
            self.words()
        };

        let (size, language) = match &*kept.what {
            What::Text(written) => match written.sort {
                Sort::Code(language) => (Size::Code, Some(language)),
                Sort::Colour(_) => (Size::Code, None),
                Sort::Short | Sort::Long | Sort::Link => (Size::Plain, None),
            },
            _ => (Size::Plain, None),
        };
        let line = match &*kept.what {
            What::Text(written) => line_with(written, &words),
            what => what.name(),
        };

        let shown = on.measure.fitted_in(size, &line, place.width);
        let top = on.measure.letters(size).top_within(place.y, place.height);

        for found in found_in(&shown, &words) {
            let before = on.measure.width_in(size, &shown[..found.start]);
            let wide = on.measure.width_in(size, &shown[found]);
            let tall = on.measure.letters(size).height;
            let radius = on.of(3.0);
            let aside = on.of(1.0);

            on.fill(
                Rect::new(
                    (place.x + before - aside).round(),
                    top,
                    (wide + 2.0 * aside).round(),
                    tall,
                ),
                colours.mark,
                radius,
            );
        }

        let ink = Ink::of(colours.ink, behind).sized(size);

        match language {
            Some(language) => draw_code(language, &shown, (place.x, top), ink, on),
            None => on.write(place.x, top, &shown, ink),
        }
    }

    fn draw_the_foot(&self, laid: &Layout, colours: Colours, on: &mut Sketch<'_>) {
        if let Some(foot) = laid.foot {
            let line = Rect {
                height: on.thin(),
                ..foot
            };
            let within = Rect {
                x: foot.x + on.of(9.0),
                width: foot.width - on.of(18.0),
                ..foot
            };

            on.fill(line, colours.edge, 0.0);

            if let Some(note) = self.note {
                on.left(within, note, Ink::of(colours.soft, colours.card).small());
                return;
            }

            let mut left = within.x;

            let pastes = (!self.recent.is_empty()).then(|| ("1–9", common::paste()));
            let looks = (words::key_space(), words::look());

            for (key, does) in pastes.into_iter().chain([looks]) {
                left = draw_a_key(key, (left, within), colours, on) + on.of(5.0);

                let wide = on.left(
                    Rect {
                        x: left,
                        width: within.right() - left,
                        ..within
                    },
                    does,
                    Ink::of(colours.mute, colours.card).small(),
                );

                left += wide + on.of(10.0);
            }

            let pinned = self.pinned.len().min(9);

            if pinned > 0 {
                let keys = if pinned == 1 {
                    "Alt 1".to_owned()
                } else {
                    format!("Alt 1–{pinned}")
                };
                let name = on.measure.width_in(Size::Small, words::pinned()).ceil();

                let start = within.right() - name - on.of(5.0) - key_wide(&keys, on);

                draw_a_key(&keys, (start, within), colours, on);
                on.right(
                    within,
                    words::pinned(),
                    Ink::of(colours.mute, colours.card).small(),
                );
            }
        }

        if let Some((strip, button)) = laid.undo {
            self.draw_the_undo(strip, button, colours, on);
        }
    }

    fn draw_the_undo(&self, strip: Rect, button: Rect, colours: Colours, on: &mut Sketch<'_>) {
        let Some(undo) = &self.cleared else {
            return;
        };

        let radius = on.of(9.0);
        let thin = on.thin();
        let accent = on.wear.accent;
        let ground = colours.raised;

        on.fill(strip, ground, radius);
        on.border(strip, colours.edge, radius, thin);

        let sign = Rect::new(strip.x + on.of(12.0), strip.y, on.of(15.0), strip.height);
        let told = Rect {
            x: sign.right() + on.of(10.0),
            width: (button.x - sign.right() - on.of(18.0)).max(0.0),
            ..strip
        };

        on.icon_within(sign, 15.0, Icon::Broom, colours.soft, ground);
        on.left(
            told,
            &words::cleared(undo.cleared.count()),
            Ink::of(colours.ink, ground),
        );

        let is_pointed = self.pointed == Some(Part::Undo);
        let behind = if is_pointed {
            colours.press
        } else {
            colours.lifted
        };
        let small = Ink::of(colours.soft, behind).small();
        let rounding = on.of(6.0);
        let arrow = Rect::new(button.x + on.of(9.0), button.y, on.of(13.0), button.height);

        on.fill(button, behind, rounding);
        on.icon_within(arrow, 13.0, Icon::Undo, colours.soft, behind);

        let name = Rect {
            x: arrow.right() + on.of(6.0),
            width: button.right() - arrow.right(),
            ..button
        };
        let wide = on.left(name, common::undo(), small);

        let key = Rect {
            x: name.x + wide + on.of(6.0),
            width: button.right() - name.x - wide - on.of(6.0),
            ..button
        };

        on.left(
            key,
            "Ctrl+Z",
            Ink::of(colours.mute, behind).sized(Size::Code),
        );
        on.moving(Moving::Drain {
            rect: Rect::new(
                strip.x + radius / 2.0,
                strip.bottom() - on.of(2.0),
                strip.width - radius,
                on.of(2.0).max(1.0),
            ),
            tint: Tint::solid(accent),
            from: undo.from,
            until: undo.until,
        });
    }

    fn draw_the_bar(&self, bar: &Bar, whole: Rect, colours: Colours, on: &mut Sketch<'_>) {
        let ground = colours.raised;
        let focused = self.bar.flatten();
        let pointed = match self.pointed {
            Some(Part::Bar(place)) => Some(place),
            _ => None,
        };
        let button_radius = on.of(8.0);

        for (place, (deed, button)) in bar.buttons.iter().enumerate() {
            let is_marked = focused == Some(place) || pointed == Some(place);
            let behind = if is_marked { colours.press } else { ground };
            let is_on = *deed == Deed::Pin && self.at(self.chosen).is_some_and(Kept::is_pinned);
            let colour = if is_on {
                on.wear.accent_ink
            } else {
                colours.soft
            };

            if is_marked {
                on.fill(*button, behind, button_radius);
            }

            if focused == Some(place) {
                let (accent, wide) = (on.wear.accent, on.of(2.0));

                on.border(*button, accent, button_radius, wide);
            }

            on.icon_within(*button, 16.0, deed.icon(), colour, behind);
        }

        let Some((deed, button)) = pointed.or(focused).and_then(|place| bar.buttons.get(place))
        else {
            return;
        };

        let is_pinned = self.at(self.chosen).is_some_and(Kept::is_pinned);
        let name = deed.name(is_pinned);
        let chord = deed.chord().replace('+', " ");
        let name_wide = on.measure.width_in(Size::Small, name).ceil();

        let wide = on.of(9.0 + 8.0 + 9.0) + name_wide + key_wide(&chord, on);
        let tall = on.of(28.0).round();
        let below = bar.rect.bottom() + on.of(2.0);

        let y = if below + tall <= whole.bottom() {
            below
        } else {
            bar.rect.y - on.of(2.0) - tall
        };
        let x = (button.x + button.width / 2.0 - wide / 2.0)
            .max(bar.rect.x)
            .min(whole.right() - wide - on.of(8.0))
            .round();

        let tip = Rect::new(x, y, wide, tall);
        let rounding = on.of(7.0);
        let start = tip.x + on.of(9.0);

        raise(tip, ground, colours.edge, rounding, on);
        on.left(
            Rect {
                x: start,
                width: name_wide,
                ..tip
            },
            name,
            Ink::of(colours.ink, ground).small(),
        );
        draw_a_key(&chord, (start + name_wide + on.of(8.0), tip), colours, on);
    }

    fn draw_the_preview(&self, preview: &Preview, colours: Colours, on: &mut Sketch<'_>) {
        let Some(kept) = self.at(self.chosen) else {
            return;
        };

        let ground = colours.card;
        let thin = on.thin();
        let is_edited = matches!(preview.content, Body::Editor);

        on.enter(
            Entrance::Of(named(("looked at", Arc::as_ptr(&kept.copied).addr()))),
            (0.0, 0.0),
        );

        let head = Rect {
            x: preview.head.x + on.of(12.0),
            width: preview.head.width - on.of(24.0),
            ..preview.head
        };
        let kind = if is_edited {
            words::edit()
        } else {
            kept.what.kind_in_words()
        };
        let lines = match &*kept.what {
            What::Text(written) if written.lines > 1 => Some(words::lines(written.lines)),
            What::Text(_) => Some(words::lines(1_usize)),
            What::Files { count, .. } if *count > 1 => Some(words::files_counted(*count)),
            What::Picture { size, .. } => Some(format!("{} × {}", size.width, size.height)),
            _ => None,
        };
        let about: Vec<String> = [
            lines,
            self.signs.program(kept).map(|program| program.name.clone()),
            kept.copied_at.map(age_of),
        ]
        .into_iter()
        .flatten()
        .collect();

        let kind_wide = on.left(head, kind, Ink::of(colours.mute, ground).small().bold());
        let rest = Rect {
            x: head.x + kind_wide + on.of(12.0),
            width: (head.width - kind_wide - on.of(12.0)).max(0.0),
            ..head
        };

        on.right(
            rest,
            &about.join(" · "),
            Ink::of(colours.mute, ground).small(),
        );

        let rule = |y: f32| Rect::new(preview.card.x, y, preview.card.width, thin);

        self.draw_what_is_looked_at(preview, kept, colours, on);
        on.entered();
        on.fill(rule(preview.head.bottom()), colours.edge, 0.0);
        on.come(Coming {
            is_held: is_edited,
            is_there_with_what_holds_it: true,
            ..Coming::from(Entrance::Of(named("the foot of a preview")), (0.0, 0.0))
                .at((0.0, preview.foot.y - preview.card.y))
        });
        on.fill(rule(preview.body.bottom()), colours.edge, 0.0);

        let first = if is_edited {
            common::save()
        } else {
            common::paste()
        };
        let accent = on.wear.accent;
        let on_accent = on.wear.on_accent;
        let rounding = on.of(8.0);
        let is_on_the_first = matches!(self.pointed, Some(Part::PreviewPaste | Part::Save));

        let main = if is_on_the_first {
            mixed(accent, colours.ink, 0.15)
        } else {
            accent
        };

        on.fill(preview.paste, main, rounding);
        on.middle(preview.paste, first, Ink::of(on_accent, main).bold());

        if let Some(plain) = preview.plain {
            let is_pointed = matches!(self.pointed, Some(Part::PreviewPlain | Part::Cancel));
            let behind = if is_pointed {
                colours.press
            } else {
                colours.lifted
            };

            on.fill(plain, behind, rounding);
            on.middle(
                plain,
                if is_edited {
                    common::cancel()
                } else {
                    words::plain_text()
                },
                Ink::of(colours.ink, behind),
            );
        }

        let hint = Ink::of(colours.mute, ground).small();

        if let Some(close) = preview.close {
            on.middle(close, words::left_closes(), hint);
        } else {
            let place = Rect {
                width: preview.foot.width - on.of(12.0),
                ..preview.foot
            };

            on.right(place, words::enter_saves(), hint);
        }

        on.entered();
    }

    fn draw_what_is_looked_at(
        &self,
        preview: &Preview,
        kept: &Kept,
        colours: Colours,
        on: &mut Sketch<'_>,
    ) {
        let ground = colours.card;
        let around = on.of(PREVIEW_AROUND);
        let line = on.of(PREVIEW_LINE);
        let within = Rect {
            x: preview.body.x + around,
            width: preview.body.width - 2.0 * around,
            ..preview.body
        };
        let top = preview.body.y + around - on.of(preview.scrolled);
        let outer = on.clip_within(preview.body);

        let rows = |count: usize| {
            (0..count)
                .map(move |place| {
                    let row = Rect {
                        y: top + line * place as f32,
                        height: line,
                        ..within
                    };

                    (place, row)
                })
                .filter(|(_, row)| row.bottom() > preview.body.y && row.y < preview.body.bottom())
        };

        match &preview.content {
            Body::Words(lines) | Body::Names(lines) => {
                for (place, row) in rows(lines.len()) {
                    on.left(row, &lines[place], Ink::of(colours.soft, ground));
                }
            }

            Body::Code(lines) => {
                let island = on.island_within(preview.body);
                let language = match &*kept.what {
                    What::Text(Written {
                        sort: Sort::Code(language),
                        ..
                    }) => *language,
                    _ => Language::Plain,
                };
                let ink = Ink::of(colours.ink, ground).sized(Size::Code);

                for (place, row) in rows(lines.len()) {
                    let shown = on.measure.fitted_in(
                        Size::Code,
                        &lines[place].replace('\t', "    "),
                        row.width,
                    );
                    let y = on.measure.letters(Size::Code).top_within(row.y, row.height);

                    draw_code(language, &shown, (row.x, y), ink, on);
                }

                on.island_to(island);
            }

            Body::Picture(picture) => {
                let inside = preview.body.inset(around);

                on.picture(inside, picture);
            }

            Body::Colour => {
                if let What::Text(written) = &*kept.what
                    && let Sort::Colour(shown) = written.sort
                {
                    let radius = on.of(8.0);
                    let swatch = Rect {
                        y: preview.body.y + around,
                        height: preview.body.height - 2.0 * around - line,
                        ..within
                    };
                    let name = Rect {
                        y: swatch.bottom(),
                        height: line,
                        ..within
                    };

                    on.fill(swatch, shown, radius);
                    on.middle(
                        name,
                        &written.line,
                        Ink::of(colours.soft, ground).sized(Size::Code),
                    );
                }
            }

            Body::Editor => {}
        }

        on.clip_to(outer);
    }
}

fn who_lies_beside() -> u64 {
    named("what lies beside")
}

fn lay_beside(
    rect: Rect,
    ground: Rgb,
    radius: f32,
    is_held: bool,
    colours: Colours,
    on: &mut Sketch<'_>,
) {
    let who = who_lies_beside();
    let (width, reach) = (on.thin(), on.of(24.0));

    on.come(Coming {
        is_held,
        ..Coming::from(Entrance::Of(who), (0.0, 0.0)).at((rect.x, rect.y))
    });
    on.moving(Moving::Card {
        who: Glider::Of(who),
        along: Along::Both,
        rect,
        tint: Tint::solid(ground),
        edge: colours.edge,
        radius,
        width,
        reach,
    });
}

fn raise(rect: Rect, ground: Rgb, edge: Rgb, radius: f32, on: &mut Sketch<'_>) {
    let reach = on.of(24.0);
    let thin = on.thin();

    on.shade(rect, reach, 0.45);
    on.fill(rect, ground, radius);
    on.border(rect, edge, radius, thin);
}

fn draw_nothing_copied(card: Rect, colours: Colours, on: &mut Sketch<'_>) {
    let ground = colours.card;
    let mute = Ink::of(colours.mute, ground).small();
    let line = on.of(17.0).round();
    let top = card.y + (card.height - on.of(26.0 + 8.0 + 20.0 + 8.0) - 2.0 * line) / 2.0;

    let sign = Rect::new(card.x, top.round(), card.width, on.of(26.0).round());
    let title = Rect {
        y: sign.bottom() + on.of(8.0),
        height: on.of(20.0).round(),
        ..sign
    };

    let first = Rect {
        y: title.bottom() + on.of(8.0),
        height: line,
        ..sign
    };
    let second = Rect {
        y: first.bottom(),
        ..first
    };

    on.icon_within(sign, 26.0, Icon::Paste, colours.mute, ground);
    on.middle(
        title,
        words::nothing_copied(),
        Ink::of(colours.ink, ground).bold(),
    );
    on.middle(first, words::what_you_copy(), mute);
    on.middle(second, words::passwords_never_kept(), mute);
}

pub fn key_wide(key: &str, on: &Sketch<'_>) -> f32 {
    (on.measure.width_in(Size::Code, key).ceil() + on.of(8.0)).max(on.of(18.0).round())
}

pub fn draw_a_key(
    key: &str,
    (x, within): (f32, Rect),
    colours: Colours,
    on: &mut Sketch<'_>,
) -> f32 {
    let wide = key_wide(key, on);
    let tall = on.of(18.0).round();

    let cap = Rect::new(
        x.round(),
        (within.y + (within.height - tall) / 2.0).round(),
        wide,
        tall,
    );
    let radius = on.of(5.0);

    on.fill(cap, colours.lifted, radius);
    on.middle(
        cap,
        key,
        Ink::of(colours.mute, colours.lifted).sized(Size::Code),
    );
    cap.right()
}

fn draw_code(language: Language, line: &str, (x, y): (f32, f32), ink: Ink, on: &mut Sketch<'_>) {
    let colours = CodeColours::of(on.wear);
    let mut spans = Vec::new();

    scan(language, &mut State::default(), line, Some(&mut spans));

    let colour_of = |kind: Kind| match kind {
        Kind::Comment => colours.comment,
        Kind::String => colours.string,
        Kind::Escape => colours.escape,
        Kind::Number => colours.number,
        Kind::Keyword => colours.keyword,
        Kind::Type => colours.kind,
        Kind::Constant => colours.constant,
        Kind::Function => colours.function,
        Kind::Attribute => colours.attribute,
        Kind::Key => colours.key,
        Kind::Operator => colours.operator,
        Kind::Heading => colours.heading,
        Kind::Emphasis => colours.emphasis,
        Kind::Link => colours.link,
        Kind::Added => colours.added,
        Kind::Removed => colours.removed,
    };
    let written = |part: Range<usize>, colour: Rgb, on: &mut Sketch<'_>| {
        if let Some(text) = line.get(part.clone()).filter(|text| !text.is_empty()) {
            let before = on.measure.width_in(ink.size, &line[..part.start]);

            on.write(x + before, y, text, Ink { colour, ..ink });
        }
    };
    let mut done = 0;

    for span in spans {
        if span.start < done || span.end > line.len() {
            continue;
        }

        written(done..span.start, ink.colour, on);
        written(span.start..span.end, colour_of(span.kind), on);
        done = span.end;
    }

    written(done..line.len(), ink.colour, on);
}

fn line_with(written: &Written, words: &[String]) -> String {
    let holds = |line: &str| {
        let line = line.to_lowercase();

        words.iter().any(|word| line.contains(word))
    };

    if words.is_empty() || holds(&written.line) {
        return written.line.clone();
    }

    written.whole.lines().find(|line| holds(line)).map_or_else(
        || written.line.clone(),
        |line| around_the_found(line, words),
    )
}

fn around_the_found(line: &str, words: &[String]) -> String {
    const BEFORE: usize = 20;
    const LONGEST: usize = 200;

    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let found = found_in(&line, words)
        .first()
        .map_or(0, |found| line[..found.start].chars().count());
    let skipped = if found > 2 * BEFORE {
        found - BEFORE
    } else {
        0
    };

    let shown: String = line.chars().skip(skipped).take(LONGEST).collect();

    if skipped > 0 {
        format!("…{shown}")
    } else {
        shown
    }
}

fn found_in(shown: &str, words: &[String]) -> Vec<Range<usize>> {
    let end_of = |start: usize, word: &str| {
        let mut wanted = word.chars().peekable();

        for (at, letter) in shown[start..].char_indices() {
            for lowered in letter.to_lowercase() {
                if wanted.next() != Some(lowered) {
                    return None;
                }
            }

            if wanted.peek().is_none() {
                return Some(start + at + letter.len_utf8());
            }
        }

        None
    };
    let mut found: Vec<Range<usize>> = Vec::new();

    for (start, _) in shown.char_indices() {
        let Some(end) = words.iter().filter_map(|word| end_of(start, word)).max() else {
            continue;
        };

        match found.last_mut() {
            Some(before) if before.end >= start => before.end = before.end.max(end),
            _ => found.push(start..end),
        }
    }

    found
}

pub fn age_of(since: SystemTime) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;

    let gone = since.elapsed().unwrap_or_default().as_secs();

    match gone {
        0..MINUTE => words::age_now().to_owned(),
        MINUTE..HOUR => words::age_minutes(gone / MINUTE),
        HOUR..DAY => words::age_hours(gone / HOUR),
        _ => words::age_days(gone / DAY),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::{age_of, around_the_found, found_in};

    #[test]
    fn what_was_sought_is_found_wherever_it_stands_and_whatever_its_case() {
        let words = ["ferry".to_owned(), "éte".to_owned()];

        assert_eq!(found_in("Ferry to the ferry", &words), [0..5, 13..18]);
        assert_eq!(found_in("ÉTE", &words).first(), Some(&(0..4)));
        assert!(found_in("boat", &words).is_empty());
    }

    #[test]
    fn what_is_found_far_into_a_line_is_brought_into_sight() {
        let line = format!("{} ferry {}", "a".repeat(400), "b".repeat(400));

        let shown = around_the_found(&line, &["ferry".to_owned()]);

        assert!(shown.starts_with('…'));
        assert!(shown.chars().position(|letter| letter == 'f').unwrap() <= 21);
        assert_eq!(shown.chars().count(), 201);
    }

    #[test]
    fn how_long_ago_is_said_in_few_letters() {
        let ago = |seconds| age_of(SystemTime::now() - Duration::from_secs(seconds));

        assert_eq!(
            [ago(5), ago(130), ago(3700), ago(200_000)],
            ["now", "2 min", "1 h", "2 d"]
        );
    }
}
