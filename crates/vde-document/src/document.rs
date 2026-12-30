use std::{collections::VecDeque, ops::Range};

use unicode_segmentation::UnicodeSegmentation;

use crate::{format::Ending, rope::Rope, span::TAB};

const STEPS_KEPT: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Select { selection: Selection, follows: bool },
    SelectAll,
    Type(String),
    Paste(String),
    Newline,
    Erase { by_word: bool },
    Delete { by_word: bool },
    Indent,
    Outdent,
    Cut,
    Undo,
    Redo,
}

#[derive(Clone, Debug)]
struct Step {
    text: Rope,
    selection: Selection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Join {
    Typed { at: usize, is_blank: bool },
    Erased { at: usize },
    Deleted { at: usize },
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub text: Rope,
    pub selection: Selection,
    pub followed: u64,
}

#[derive(Clone, Debug)]
pub struct Document {
    text: Rope,
    selection: Selection,
    ending: Ending,
    saved: Rope,
    done: VecDeque<Step>,
    undone: Vec<Step>,
    joins: Option<Join>,
    followed: u64,
}

impl Selection {
    pub const fn at(place: usize) -> Self {
        Self {
            anchor: place,
            head: place,
        }
    }

    pub const fn over(range: &Range<usize>) -> Self {
        Self {
            anchor: range.start,
            head: range.end,
        }
    }

    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub const fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

impl Snapshot {
    pub fn selected(&self) -> String {
        self.text.slice(self.selection.range())
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::of(Rope::default(), Ending::default())
    }
}

impl Document {
    pub fn of(text: Rope, ending: Ending) -> Self {
        Self {
            saved: text.clone(),
            text,
            ending,
            selection: Selection::default(),
            done: VecDeque::new(),
            undone: Vec::new(),
            joins: None,
            followed: 0,
        }
    }

    pub const fn text(&self) -> &Rope {
        &self.text
    }

    pub const fn selection(&self) -> Selection {
        self.selection
    }

    pub const fn ending(&self) -> Ending {
        self.ending
    }

    pub fn ends_lines_with(&mut self, ending: Ending) {
        self.ending = ending;
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            selection: self.selection,
            followed: self.followed,
        }
    }

    pub fn is_modified(&self) -> bool {
        !self.text.is_the_same_as(&self.saved)
    }

    pub fn is_saved_as(&mut self, saved: &Rope) {
        self.saved = saved.clone();
        self.joins = None;
    }

    pub fn is_unsaved(&mut self) {
        self.saved = Rope::default();
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn apply(&mut self, action: Action) {
        match action {
            Action::Select { selection, follows } => {
                self.select(selection);
                self.followed += u64::from(follows);
            }

            Action::SelectAll => self.select(Selection::over(&(0..self.text.len()))),
            Action::Type(typed) => self.type_in(&typed),
            Action::Paste(pasted) => self.paste(&pasted),
            Action::Newline => self.start_a_line(),
            Action::Erase { by_word } => self.erase(by_word),
            Action::Delete { by_word } => self.delete(by_word),
            Action::Indent => self.indent(),
            Action::Outdent => self.outdent(),
            Action::Cut => self.replace(self.selection.range(), ""),
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
        }
    }

    pub fn select(&mut self, selection: Selection) {
        let place = |at| self.text.floor_to_a_shown_letter(at);

        self.selection = Selection {
            anchor: place(selection.anchor),
            head: place(selection.head),
        };
        self.joins = None;
    }

    pub fn show(&mut self, range: &Range<usize>) {
        self.select(Selection::over(range));
        self.followed += 1;
    }

    pub fn go_to(&mut self, line: usize, column: usize) {
        let line = line.clamp(1, self.text.lines()) - 1;
        let start = self.text.line_start(line);
        let end = self.text.line_end(line);
        let mut at = start;

        for _ in 1..column {
            if at >= end {
                break;
            }

            at = self.text.next_letter(at);
        }

        self.select(Selection::at(at));
        self.followed += 1;
    }

    pub fn replace(&mut self, range: Range<usize>, with: &str) {
        if range.is_empty() && with.is_empty() {
            return;
        }

        self.keep_a_step();
        self.joins = None;
        self.put(range, with);
    }

    pub fn replace_all_by(&mut self, text: Rope) {
        self.keep_a_step();
        self.joins = None;

        let head = text.floor_to_a_shown_letter(self.selection.head);

        self.text = text;
        self.selection = Selection::at(head);
        self.followed += 1;
    }

    fn put(&mut self, range: Range<usize>, with: &str) {
        let end = range.start + with.len();

        self.text = self.text.replaced(range, with);
        self.selection = Selection::at(end);
        self.followed += 1;
    }

    fn keep_a_step(&mut self) {
        self.undone.clear();

        if self.done.len() >= STEPS_KEPT {
            self.done.pop_front();
        }

        self.done.push_back(Step {
            text: self.text.clone(),
            selection: self.selection,
        });
    }

    fn type_in(&mut self, typed: &str) {
        if typed.is_empty() {
            return;
        }

        let range = self.selection.range();
        let is_one = typed.graphemes(true).count() == 1;
        let is_blank = typed.chars().all(char::is_whitespace);
        let goes_on = is_one
            && range.is_empty()
            && matches!(
                self.joins,
                Some(Join::Typed { at, is_blank: after_blank })
                    if at == range.start && (is_blank || !after_blank)
            );

        if goes_on {
            self.undone.clear();
        } else {
            self.keep_a_step();
        }

        self.put(range, typed);
        self.joins = is_one.then_some(Join::Typed {
            at: self.selection.head,
            is_blank,
        });
    }

    fn paste(&mut self, pasted: &str) {
        let mut plain = pasted.replace("\r\n", "\n").replace('\r', "\n");

        plain.retain(|letter| letter != '\0');

        if self.ending == Ending::CrLf {
            plain = plain.replace('\n', "\r\n");
        }

        self.replace(self.selection.range(), &plain);
    }

    fn start_a_line(&mut self) {
        let chosen = self.selection.range();
        let line = self.text.line_of(chosen.start);
        let indented = self.text.start_of_the_text_in(line).min(chosen.start);
        let indent = self.text.slice(self.text.line_start(line)..indented);

        self.paste(&format!("\n{indent}"));
    }

    fn erase(&mut self, by_word: bool) {
        let mut range = self.selection.range();
        let is_alone = range.is_empty();

        if is_alone {
            range.start = if by_word {
                self.text.previous_word(range.end)
            } else {
                self.text.previous_letter(range.end)
            };
        }

        if range.is_empty() {
            return;
        }

        let goes_on = is_alone && !by_word && self.joins == Some(Join::Erased { at: range.end });

        if goes_on {
            self.undone.clear();
        } else {
            self.keep_a_step();
        }

        self.joins = (is_alone && !by_word).then_some(Join::Erased { at: range.start });
        self.put(range, "");
    }

    fn delete(&mut self, by_word: bool) {
        let mut range = self.selection.range();
        let is_alone = range.is_empty();

        if is_alone {
            range.end = if by_word {
                self.text.next_word(range.start)
            } else {
                self.text.next_letter(range.start)
            };
        }

        if range.is_empty() {
            return;
        }

        let goes_on = is_alone && !by_word && self.joins == Some(Join::Deleted { at: range.start });

        if goes_on {
            self.undone.clear();
        } else {
            self.keep_a_step();
        }

        self.joins = (is_alone && !by_word).then_some(Join::Deleted { at: range.start });
        self.put(range, "");
    }

    fn lines_chosen(&self) -> Range<usize> {
        let chosen = self.selection.range();
        let first = self.text.line_of(chosen.start);
        let mut last = self.text.line_of(chosen.end);

        if last > first && self.text.line_start(last) == chosen.end {
            last -= 1;
        }

        self.text.line_start(first)..self.text.line_end(last)
    }

    fn indent(&mut self) {
        let chosen = self.selection.range();

        if self.text.line_of(chosen.start) == self.text.line_of(chosen.end) {
            self.type_in("\t");
            return;
        }

        self.each_line_chosen(|line| {
            let blank = if line.trim_end_matches('\r').is_empty() {
                ""
            } else {
                "\t"
            };

            format!("{blank}{line}")
        });
    }

    fn outdent(&mut self) {
        self.each_line_chosen(|line| {
            let spaces = line.len() - line.trim_start_matches(' ').len();
            let taken = if line.starts_with('\t') {
                1
            } else {
                spaces.min(TAB)
            };

            line[taken..].to_owned()
        });
    }

    fn each_line_chosen(&mut self, changed: impl Fn(&str) -> String) {
        let block = self.lines_chosen();
        let before = self.text.slice(block.clone());
        let after: Vec<String> = before.split('\n').map(changed).collect();
        let after = after.join("\n");

        if after == before {
            return;
        }

        let was_alone = self.selection.is_empty();
        let from_the_end = block.end - self.selection.head.min(block.end);

        self.keep_a_step();
        self.joins = None;
        self.text = self.text.replaced(block.clone(), &after);

        let end = block.start + after.len();

        self.selection = if was_alone {
            let head = end.saturating_sub(from_the_end).max(block.start);

            Selection::at(self.text.floor_to_a_shown_letter(head))
        } else {
            Selection::over(&(block.start..end))
        };
        self.followed += 1;
    }

    fn undo(&mut self) {
        let Some(step) = self.done.pop_back() else {
            return;
        };

        self.undone.push(Step {
            text: std::mem::replace(&mut self.text, step.text),
            selection: std::mem::replace(&mut self.selection, step.selection),
        });
        self.joins = None;
        self.followed += 1;
    }

    fn redo(&mut self) {
        let Some(step) = self.undone.pop() else {
            return;
        };

        self.done.push_back(Step {
            text: std::mem::replace(&mut self.text, step.text),
            selection: std::mem::replace(&mut self.selection, step.selection),
        });
        self.joins = None;
        self.followed += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Document, Selection};
    use crate::{format::Ending, rope::Rope};

    fn document(text: &str) -> Document {
        Document::of(Rope::from(text), Ending::Lf)
    }

    fn held(document: &Document) -> String {
        document.text().slice(0..document.text().len())
    }

    fn typed(document: &mut Document, text: &str) {
        for letter in text.chars() {
            document.apply(Action::Type(letter.to_string()));
        }
    }

    fn selected(document: &mut Document, anchor: usize, head: usize) {
        document.apply(Action::Select {
            selection: Selection { anchor, head },
            follows: true,
        });
    }

    #[test]
    fn what_is_typed_together_is_undone_a_word_at_a_time() {
        let mut document = document("");

        typed(&mut document, "one two");

        let steps: Vec<String> = std::iter::from_fn(|| {
            document.can_undo().then(|| {
                document.apply(Action::Undo);
                held(&document)
            })
        })
        .collect();

        assert_eq!(steps, ["one ", ""]);
        assert!(!document.is_modified());

        document.apply(Action::Redo);
        document.apply(Action::Redo);

        assert_eq!(held(&document), "one two");
        assert!(!document.can_redo());
    }

    #[test]
    fn a_move_in_between_ends_what_is_typed_together_and_typing_forgets_what_was_undone() {
        let mut document = document("");

        typed(&mut document, "ab");
        selected(&mut document, 0, 0);
        typed(&mut document, "c");
        selected(&mut document, 3, 3);
        typed(&mut document, "d");
        document.apply(Action::Undo);

        assert_eq!(held(&document), "cab");

        document.apply(Action::Undo);

        assert_eq!(held(&document), "ab");
        assert_eq!(document.selection(), Selection::at(0));

        typed(&mut document, "x");

        assert!(!document.can_redo());
    }

    #[test]
    fn what_is_erased_one_after_the_other_comes_back_together() {
        let mut document = document("one 👨\u{200d}👩 e\u{301}");

        let end = document.text().len();

        selected(&mut document, end, end);
        document.apply(Action::Erase { by_word: false });
        document.apply(Action::Erase { by_word: false });
        document.apply(Action::Erase { by_word: false });

        assert_eq!(held(&document), "one ");

        document.apply(Action::Erase { by_word: true });

        assert_eq!(held(&document), "");

        document.apply(Action::Undo);
        document.apply(Action::Undo);

        assert_eq!(held(&document), "one 👨\u{200d}👩 e\u{301}");

        selected(&mut document, 0, 0);
        document.apply(Action::Delete { by_word: false });
        document.apply(Action::Delete { by_word: false });
        document.apply(Action::Delete { by_word: true });

        assert_eq!(held(&document), " 👨\u{200d}👩 e\u{301}");
    }

    #[test]
    fn a_new_line_stands_as_far_in_as_the_one_it_comes_from() {
        let mut document = document("if so\n\t  then");

        selected(&mut document, 14, 14);
        document.apply(Action::Newline);

        assert_eq!(held(&document), "if so\n\t  then\n\t  ");

        document.apply(Action::Undo);
        selected(&mut document, 7, 7);
        document.apply(Action::Newline);

        assert_eq!(held(&document), "if so\n\t\n\t  then");
    }

    #[test]
    fn what_is_typed_or_pasted_takes_the_place_of_what_is_selected() {
        let mut document = Document::of(Rope::from("one\r\ntwo"), Ending::CrLf);

        selected(&mut document, 0, 3);
        document.apply(Action::Type("1".to_owned()));
        document.apply(Action::Newline);
        document.apply(Action::Paste("a\nb\r\nc\0".to_owned()));

        assert_eq!(held(&document), "1\r\na\r\nb\r\nc\r\ntwo");
        assert_eq!(document.selection(), Selection::at(10));
        assert!(document.is_modified());

        let saved = document.text().clone();

        document.is_saved_as(&saved);

        assert!(!document.is_modified());

        document.apply(Action::Undo);

        assert!(document.is_modified());

        document.apply(Action::Redo);

        assert!(!document.is_modified());

        document.is_unsaved();

        assert!(document.is_modified());
    }

    #[test]
    fn several_lines_are_moved_in_and_out_together_and_one_takes_a_tab() {
        let mut document = document("one\n\n  two\nthree");

        selected(&mut document, 1, 11);
        document.apply(Action::Indent);

        assert_eq!(held(&document), "\tone\n\n\t  two\nthree");
        assert_eq!(document.selection().range(), 0..12);

        document.apply(Action::Outdent);
        document.apply(Action::Outdent);

        assert_eq!(held(&document), "one\n\ntwo\nthree");

        selected(&mut document, 1, 1);
        document.apply(Action::Indent);

        assert_eq!(held(&document), "o\tne\n\ntwo\nthree");
    }

    #[test]
    fn a_line_and_a_column_are_gone_to_and_never_past_the_end() {
        let mut document = document("ab\ne\u{301}é\nz");

        document.go_to(2, 2);

        assert_eq!(document.selection(), Selection::at(6));

        document.go_to(2, 90);

        assert_eq!(document.selection(), Selection::at(8));

        document.go_to(90, 1);

        assert_eq!(document.selection(), Selection::at(9));

        document.go_to(0, 0);

        assert_eq!(document.selection(), Selection::at(0));
    }

    #[test]
    fn a_place_within_a_letter_is_taken_for_its_start_and_all_selected_is_not_followed() {
        let mut document = document("e\u{301}x");

        selected(&mut document, 1, 2);

        assert_eq!(document.selection(), Selection::at(0));

        let followed = document.snapshot().followed;

        document.apply(Action::SelectAll);

        assert_eq!(document.snapshot().followed, followed);
        assert_eq!(document.snapshot().selected(), "e\u{301}x");
    }
}
