use std::{fmt, ops::Range};

use vde_core::{Key, KeyEvent, Modifiers, Secret, Stroke};

const HIDDEN: char = '•';

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextField {
    pub text: String,
    cursor: usize,
    anchor: Option<usize>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SecretField {
    text: Secret,
    cursor: usize,
    anchor: Option<usize>,
}

impl fmt::Debug for SecretField {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretField")
    }
}

impl TextField {
    pub fn with(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            cursor: text.len(),
            anchor: None,
        }
    }

    pub(crate) const fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn break_the_line(&mut self) {
        self.delete_selected();
        self.text.insert(self.cursor, '\n');
        self.cursor += 1;
    }

    pub fn before_the_cursor(&self) -> &str {
        &self.text[..self.cursor]
    }

    #[must_use]
    pub fn hidden(&self) -> Self {
        hidden_of(&self.text, self.cursor, self.anchor)
    }

    pub fn place_of_the_hidden(&self, place: usize) -> usize {
        place_of_hidden(&self.text, place)
    }

    pub fn select_all(&mut self) {
        self.cursor = self.text.len();
        self.anchor = (!self.text.is_empty()).then_some(0);
    }

    pub fn selected(&self) -> Option<Range<usize>> {
        selected_range(self.cursor, self.anchor)
    }

    pub fn selected_text(&self) -> Option<&str> {
        self.selected().map(|range| &self.text[range])
    }

    pub fn put_the_cursor(&mut self, cursor: usize, keeps_the_other_end: bool) {
        let cursor = clamped_cursor(&self.text, cursor);

        self.anchor = keeps_the_other_end.then(|| self.anchor.unwrap_or(self.cursor));
        self.cursor = cursor;
    }

    pub fn delete_selected(&mut self) -> bool {
        let Some(range) = self.selected() else {
            self.anchor = None;
            return false;
        };

        self.text.replace_range(range.clone(), "");
        self.cursor = range.start;
        self.anchor = None;
        true
    }

    pub fn insert(&mut self, text: &str) {
        let shown: String = text.chars().filter(|letter| !letter.is_control()).collect();

        if shown.is_empty() {
            return;
        }

        self.delete_selected();
        self.text.insert_str(self.cursor, &shown);
        self.cursor += shown.len();
    }

    pub fn typed(&mut self, event: &KeyEvent) -> bool {
        if event.stroke == Stroke::Release {
            return false;
        }

        let held = event.modifiers.without_locks();
        let by_word = held == Modifiers::CONTROL;

        if held.has(Modifiers::SHIFT)
            && let Some(cursor) = led_to(
                &self.text,
                self.cursor,
                event.key,
                held.has(Modifiers::CONTROL),
            )
        {
            self.put_the_cursor(cursor, true);
            return true;
        }

        match event.key {
            Key::Letter('a') if held == Modifiers::CONTROL => self.select_all(),

            Key::Backspace => {
                if !self.delete_selected() {
                    let start = left_of(&self.text, self.cursor, by_word);

                    self.text.replace_range(start..self.cursor, "");
                    self.cursor = start;
                }
            }

            Key::Delete => {
                if !self.delete_selected() {
                    let end = right_of(&self.text, self.cursor, by_word);

                    self.text.replace_range(self.cursor..end, "");
                }
            }

            Key::Left => {
                self.cursor = match self.selected() {
                    Some(range) if !by_word => range.start,
                    _ => left_of(&self.text, self.cursor, by_word),
                };
                self.anchor = None;
            }

            Key::Right => {
                self.cursor = match self.selected() {
                    Some(range) if !by_word => range.end,
                    _ => right_of(&self.text, self.cursor, by_word),
                };
                self.anchor = None;
            }

            Key::Home => {
                self.cursor = 0;
                self.anchor = None;
            }

            Key::End => {
                self.cursor = self.text.len();
                self.anchor = None;
            }

            _ if (held & !Modifiers::SHIFT).is_empty() && !event.text.is_empty() => {
                self.insert(&event.text);
            }

            _ => return false,
        }

        true
    }
}

impl SecretField {
    pub fn with(text: &Secret) -> Self {
        Self {
            cursor: text.len(),
            text: text.clone(),
            anchor: None,
        }
    }

    pub const fn text(&self) -> &Secret {
        &self.text
    }

    pub(crate) const fn cursor(&self) -> usize {
        self.cursor
    }

    #[must_use]
    pub fn hidden(&self) -> TextField {
        hidden_of(self.text.reveal(), self.cursor, self.anchor)
    }

    pub fn place_of_the_hidden(&self, place: usize) -> usize {
        place_of_hidden(self.text.reveal(), place)
    }

    pub fn select_all(&mut self) {
        self.cursor = self.text.len();
        self.anchor = (!self.text.is_empty()).then_some(0);
    }

    pub fn selected(&self) -> Option<Range<usize>> {
        selected_range(self.cursor, self.anchor)
    }

    pub fn put_the_cursor(&mut self, cursor: usize, keeps_the_other_end: bool) {
        let cursor = clamped_cursor(self.text.reveal(), cursor);

        self.anchor = keeps_the_other_end.then(|| self.anchor.unwrap_or(self.cursor));
        self.cursor = cursor;
    }

    pub fn delete_selected(&mut self) -> bool {
        let Some(range) = self.selected() else {
            self.anchor = None;
            return false;
        };

        self.text.remove_range(range.clone());
        self.cursor = range.start;
        self.anchor = None;
        true
    }

    pub fn insert(&mut self, text: &str) {
        if !text.chars().any(|letter| !letter.is_control()) {
            return;
        }

        self.delete_selected();

        if text.chars().all(|letter| !letter.is_control()) {
            self.text.insert_str(self.cursor, text);
            self.cursor += text.len();
        } else {
            let mut shown = Secret::with_capacity(text.len());

            for letter in text.chars().filter(|letter| !letter.is_control()) {
                shown.push(letter);
            }

            self.text.insert_str(self.cursor, shown.reveal());
            self.cursor += shown.len();
        }
    }

    pub fn typed(&mut self, event: &KeyEvent) -> bool {
        if event.stroke == Stroke::Release {
            return false;
        }

        let held = event.modifiers.without_locks();
        let by_word = held == Modifiers::CONTROL;

        if held.has(Modifiers::SHIFT)
            && let Some(cursor) = led_to(
                self.text.reveal(),
                self.cursor,
                event.key,
                held.has(Modifiers::CONTROL),
            )
        {
            self.put_the_cursor(cursor, true);
            return true;
        }

        match event.key {
            Key::Letter('a') if held == Modifiers::CONTROL => self.select_all(),

            Key::Backspace => {
                if !self.delete_selected() {
                    let start = left_of(self.text.reveal(), self.cursor, by_word);

                    self.text.remove_range(start..self.cursor);
                    self.cursor = start;
                }
            }

            Key::Delete => {
                if !self.delete_selected() {
                    let end = right_of(self.text.reveal(), self.cursor, by_word);

                    self.text.remove_range(self.cursor..end);
                }
            }

            Key::Left => {
                self.cursor = match self.selected() {
                    Some(range) if !by_word => range.start,
                    _ => left_of(self.text.reveal(), self.cursor, by_word),
                };
                self.anchor = None;
            }

            Key::Right => {
                self.cursor = match self.selected() {
                    Some(range) if !by_word => range.end,
                    _ => right_of(self.text.reveal(), self.cursor, by_word),
                };
                self.anchor = None;
            }

            Key::Home => {
                self.cursor = 0;
                self.anchor = None;
            }

            Key::End => {
                self.cursor = self.text.len();
                self.anchor = None;
            }

            _ if (held & !Modifiers::SHIFT).is_empty() && !event.text.is_empty() => {
                self.insert(&event.text);
            }

            _ => return false,
        }

        true
    }
}

fn hidden_of(text: &str, cursor: usize, anchor: Option<usize>) -> TextField {
    let place = |place: usize| text[..place].chars().count() * HIDDEN.len_utf8();

    TextField {
        text: text.chars().map(|_| HIDDEN).collect(),
        cursor: place(cursor),
        anchor: anchor.map(place),
    }
}

fn place_of_hidden(text: &str, place: usize) -> usize {
    text.char_indices()
        .nth(place / HIDDEN.len_utf8())
        .map_or(text.len(), |(place, _)| place)
}

fn selected_range(cursor: usize, anchor: Option<usize>) -> Option<Range<usize>> {
    let anchor = anchor?;

    (anchor != cursor).then(|| anchor.min(cursor)..anchor.max(cursor))
}

fn clamped_cursor(text: &str, cursor: usize) -> usize {
    let end = cursor.min(text.len());

    (0..=end)
        .rev()
        .find(|place| text.is_char_boundary(*place))
        .unwrap_or(0)
}

fn led_to(text: &str, cursor: usize, key: Key, by_word: bool) -> Option<usize> {
    match key {
        Key::Left => Some(left_of(text, cursor, by_word)),
        Key::Right => Some(right_of(text, cursor, by_word)),
        Key::Home => Some(0),
        Key::End => Some(text.len()),
        _ => None,
    }
}

fn left_of(text: &str, cursor: usize, by_word: bool) -> usize {
    let before = &text[..cursor];

    if by_word {
        return before
            .trim_end()
            .char_indices()
            .rfind(|(_, letter)| letter.is_whitespace())
            .map_or(0, |(place, space)| place + space.len_utf8());
    }

    before
        .char_indices()
        .next_back()
        .map_or(0, |(place, _)| place)
}

fn right_of(text: &str, cursor: usize, by_word: bool) -> usize {
    let after = &text[cursor..];

    if by_word {
        let word = after.trim_start();
        let skipped = after.len() - word.len();

        return cursor + skipped + word.find(char::is_whitespace).unwrap_or(word.len());
    }

    after
        .chars()
        .next()
        .map_or(cursor, |letter| cursor + letter.len_utf8())
}

#[cfg(test)]
mod tests {
    use vde_core::{Key, KeyEvent, Modifiers, Secret};

    use super::{SecretField, TextField};

    fn press(field: &mut TextField, key: Key, held: Modifiers) {
        assert!(field.typed(&KeyEvent::pressed(key, held)));
    }

    #[test]
    fn a_field_is_edited_by_letter_and_by_word() {
        let mut field = TextField::with("one twö three");

        press(&mut field, Key::Backspace, Modifiers::CONTROL);

        assert_eq!(field.text, "one twö ");

        press(&mut field, Key::Left, Modifiers::NONE);
        press(&mut field, Key::Backspace, Modifiers::NONE);

        assert_eq!(field.text, "one tw ");

        press(&mut field, Key::Home, Modifiers::NONE);
        press(&mut field, Key::Right, Modifiers::CONTROL);
        press(&mut field, Key::Delete, Modifiers::NONE);

        assert_eq!(field.text, "onetw ");
        assert_eq!(field.before_the_cursor(), "one");

        field.insert("a\nb\x1b");

        assert_eq!(field.text, "oneabtw ");
    }

    #[test]
    fn shift_stretches_what_is_selected_and_a_letter_takes_its_place() {
        let mut field = TextField::with("one twö");

        press(&mut field, Key::Left, Modifiers::SHIFT);
        press(&mut field, Key::Left, Modifiers::SHIFT);

        assert_eq!(field.selected_text(), Some("wö"));

        press(&mut field, Key::Right, Modifiers::SHIFT);

        assert_eq!(field.selected_text(), Some("ö"));

        press(&mut field, Key::Home, Modifiers::SHIFT);

        assert_eq!(field.selected_text(), Some("one twö"));

        field.insert("xö");

        assert_eq!(field.text, "xö");

        field.put_the_cursor(2, false);

        assert_eq!(field.before_the_cursor(), "x");
        assert_eq!(field.selected(), None);
    }

    #[test]
    fn a_space_of_any_length_parts_two_words() {
        let mut field = TextField::with("a\u{3000}b");

        press(&mut field, Key::Left, Modifiers::CONTROL);

        assert_eq!(field.before_the_cursor(), "a\u{3000}");

        press(&mut field, Key::Backspace, Modifiers::CONTROL);

        assert_eq!(field.text, "b");
    }

    #[test]
    fn a_key_with_a_modifier_is_left_to_others() {
        let mut field = TextField::default();
        let event = KeyEvent {
            text: "c".to_owned(),
            ..KeyEvent::pressed(Key::Letter('c'), Modifiers::CONTROL)
        };

        assert!(!field.typed(&event));
        assert_eq!(field.text, "");
    }

    #[test]
    fn selecting_all_replaces_or_clears_the_whole_field() {
        let mut field = TextField::with("initial");

        field.select_all();

        assert_eq!(field.selected(), Some(0..7));

        field.insert("new");

        assert_eq!(field.text, "new");
        assert_eq!(field.selected(), None);

        press(&mut field, Key::Letter('a'), Modifiers::CONTROL);

        assert_eq!(field.selected(), Some(0..3));

        press(&mut field, Key::Backspace, Modifiers::NONE);

        assert_eq!(field.text, "");
        assert_eq!(field.selected(), None);
    }

    #[test]
    fn a_hidden_text_is_as_long_and_its_cursor_is_where_it_was() {
        let mut field = TextField::with("pässword");

        field.put_the_cursor(3, false);

        let hidden = field.hidden();

        assert_eq!(hidden.text, "••••••••");
        assert_eq!(hidden.before_the_cursor(), "••");
        assert_eq!(field.place_of_the_hidden(6), 3);
        assert_eq!(field.place_of_the_hidden(24), field.text.len());
    }

    #[test]
    fn a_secret_field_grows_edits_and_never_tells_its_text_in_debug() {
        let mut field = SecretField::default();
        let long = "p".repeat(120);

        for letter in long.chars() {
            let event = KeyEvent {
                text: letter.to_string(),
                ..KeyEvent::pressed(Key::Letter(letter), Modifiers::NONE)
            };

            assert!(field.typed(&event));
        }

        assert_eq!(field.text().reveal(), long);
        assert_eq!(format!("{field:?}"), "SecretField");
        assert!(!format!("{field:?}").contains('p'));

        field.insert("x\ny");

        assert_eq!(field.text().reveal(), format!("{long}xy"));
        assert!(field.typed(&KeyEvent::pressed(Key::Letter('a'), Modifiers::CONTROL)));
        assert!(field.typed(&KeyEvent::pressed(Key::Backspace, Modifiers::NONE)));
        assert!(field.text().is_empty());

        let mut field = SecretField::with(&Secret::of("pässword"));

        field.put_the_cursor(3, false);

        let hidden = field.hidden();

        assert_eq!(hidden.text, "••••••••");
        assert_eq!(hidden.before_the_cursor(), "••");
        assert_eq!(field.place_of_the_hidden(6), 3);
    }
}
