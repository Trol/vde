use std::{collections::VecDeque, ops::Range};

use unicode_segmentation::UnicodeSegmentation;

use crate::{
    format::Ending,
    manners::{Indentation, Manners},
    rope::Rope,
};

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
    Comment,
    Double,
    MoveLines { is_up: bool },
    Drop(Dropped),
    Cut,
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dropped {
    pub from: Range<usize>,
    pub at: usize,
    pub is_a_copy: bool,
}

#[derive(Clone, Debug)]
struct Step {
    text: Rope,
    selection: Selection,
    ending: Ending,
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
    saved_ending: Ending,
    indentation: Indentation,
    manners: Manners,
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
            saved_ending: ending,
            indentation: Indentation {
                stop: text.tab_stop(),
                uses_spaces: false,
            },
            manners: Manners::default(),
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

    pub const fn indentation(&self) -> Indentation {
        self.indentation
    }

    pub fn indents_by(&mut self, indentation: Indentation) {
        self.indentation = indentation;
        self.text = self.text.clone().with_tab_stop(indentation.stop);
        self.joins = None;
    }

    pub fn follows_the_manners_of(&mut self, manners: Manners) {
        self.manners = manners;
    }

    pub fn ends_lines_anew(&mut self, text: Rope, ending: Ending) {
        let place = |at: usize| {
            let line = self.text.line_of(at);
            let along = at.saturating_sub(self.text.line_start(line));

            text.floor_to_a_shown_letter((text.line_start(line) + along).min(text.line_end(line)))
        };
        let selection = Selection {
            anchor: place(self.selection.anchor),
            head: place(self.selection.head),
        };

        self.keep_a_step();
        self.joins = None;
        self.text = text.with_tab_stop(self.indentation.stop);
        self.ending = ending;
        self.selection = selection;
        self.followed += 1;
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            selection: self.selection,
            followed: self.followed,
        }
    }

    pub fn is_modified(&self) -> bool {
        !self.text.is_the_same_as(&self.saved) || self.ending != self.saved_ending
    }

    pub fn is_saved_as(&mut self, saved: &Rope, ending: Ending) {
        self.saved = saved.clone();
        self.saved_ending = ending;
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
            Action::Comment => self.comment(),
            Action::Double => self.double(),
            Action::MoveLines { is_up } => self.move_lines(is_up),
            Action::Drop(dropped) => self.drop_what_was_carried(dropped),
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

        self.text = text.with_tab_stop(self.indentation.stop);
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
            ending: self.ending,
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
        let start = self.text.line_start(line);

        let indented = self.text.start_of_the_text_in(line).min(chosen.start);
        let indent = self.text.slice(start..indented);
        let opened = self
            .last_letter_before(start..chosen.start)
            .filter(|letter| self.manners.goes_in_after.contains(letter));

        let Some(opened) = opened else {
            self.paste(&format!("\n{indent}"));
            return;
        };

        let step = self.indentation.step();
        let closes = closer_of(opened)
            .is_some_and(|closer| self.text.byte(chosen.end).map(char::from) == Some(closer));

        if closes {
            let after = self.ending.text().len() + indent.len();

            self.paste(&format!("\n{indent}{step}\n{indent}"));
            self.selection = Selection::at(self.selection.head - after);
        } else {
            self.paste(&format!("\n{indent}{step}"));
        }
    }

    fn last_letter_before(&self, within: Range<usize>) -> Option<char> {
        let mut at = within.end;

        while at > within.start {
            let before = self.text.previous_letter(at);
            let letter = self.text.slice(before..at);

            if !letter.trim().is_empty() {
                return letter.chars().next();
            }

            at = before;
        }

        None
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
        let step = self.indentation.step();

        if self.text.line_of(chosen.start) == self.text.line_of(chosen.end) {
            let wide = self.indentation.stop.columns();
            let typed = if self.indentation.uses_spaces {
                " ".repeat(wide - self.text.column_of(chosen.start) % wide)
            } else {
                step
            };

            self.type_in(&typed);
            return;
        }

        self.each_line_chosen(|line| {
            let blank = if line.trim_end_matches('\r').is_empty() {
                ""
            } else {
                &step
            };

            format!("{blank}{line}")
        });
    }

    fn outdent(&mut self) {
        let wide = self.indentation.stop.columns();

        self.each_line_chosen(|line| {
            let spaces = line.len() - line.trim_start_matches(' ').len();
            let taken = if line.starts_with('\t') {
                1
            } else {
                spaces.min(wide)
            };

            line[taken..].to_owned()
        });
    }

    fn comment(&mut self) {
        match (self.manners.line_comment, self.manners.block_comment) {
            (Some(marker), _) => self.comment_line_by_line(marker),
            (None, Some((open, close))) => self.comment_around(open, close),
            (None, None) => {}
        }
    }

    fn comment_line_by_line(&mut self, marker: &str) {
        let block = self.text.slice(self.lines_chosen());
        let written = || block.split('\n').filter(|line| !line.trim().is_empty());
        let are_commented = written().next().is_some()
            && written().all(|line| line.trim_start().starts_with(marker));

        if are_commented {
            self.each_line_chosen(|line| {
                let (indent, rest) = line.split_at(indent_of(line));

                match rest.strip_prefix(marker) {
                    Some(rest) => format!("{indent}{}", rest.strip_prefix(' ').unwrap_or(rest)),
                    None => line.to_owned(),
                }
            });
            return;
        }

        let least = written().map(indent_of).min();
        let is_one_blank_line = least.is_none() && !block.contains('\n');

        self.each_line_chosen(|line| {
            if line.trim().is_empty() && !is_one_blank_line {
                return line.to_owned();
            }

            let (indent, rest) = line.split_at(least.unwrap_or_else(|| indent_of(line)));

            format!("{indent}{marker} {rest}")
        });
    }

    fn comment_around(&mut self, open: &str, close: &str) {
        let lines = self.lines_chosen();
        let block = self.text.slice(lines.clone());
        let (indent, rest) = block.split_at(block.len() - block.trim_start().len());
        let written = rest.trim_end();

        let after = &rest[written.len()..];
        let inside = written
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close));

        let changed = match inside {
            Some(inside) => {
                let inside = inside.strip_prefix(' ').unwrap_or(inside);
                let inside = inside.strip_suffix(' ').unwrap_or(inside);

                format!("{indent}{inside}{after}")
            }

            None => format!("{indent}{open} {written} {close}{after}"),
        };

        self.change_lines(lines, &changed);
    }

    fn double(&mut self) {
        let block = self.lines_chosen();
        let copy = [self.ending.text(), &self.text.slice(block.clone())].concat();

        self.keep_a_step();
        self.joins = None;
        self.text = self.text.replaced(block.end..block.end, &copy);
        self.selection = Selection {
            anchor: self.selection.anchor + copy.len(),
            head: self.selection.head + copy.len(),
        };
        self.select(self.selection);
        self.followed += 1;
    }

    fn move_lines(&mut self, is_up: bool) {
        let block = self.lines_chosen();
        let (first, last) = (self.text.line_of(block.start), self.text.line_of(block.end));

        let is_at_the_end = if is_up {
            first == 0
        } else {
            last + 1 >= self.text.lines() || self.text.line_start(last + 1) == self.text.len()
        };

        if is_at_the_end {
            return;
        }

        let (upper, lower) = if is_up {
            let above = self.text.line_start(first - 1)..self.text.line_end(first - 1);

            (above, block)
        } else {
            let below = self.text.line_start(last + 1)..self.text.line_end(last + 1);

            (block, below)
        };

        let between = self.text.slice(upper.end..lower.start);
        let (above, below) = (
            self.text.slice(upper.clone()),
            self.text.slice(lower.clone()),
        );

        let moved = |at: usize| {
            if is_up {
                at.saturating_sub(above.len() + between.len())
            } else {
                at + below.len() + between.len()
            }
        };
        let selection = Selection {
            anchor: moved(self.selection.anchor),
            head: moved(self.selection.head),
        };
        let changed = [below.as_str(), &between, &above].concat();

        self.keep_a_step();
        self.joins = None;
        self.text = self.text.replaced(upper.start..lower.end, &changed);
        self.select(selection);
        self.followed += 1;
    }

    fn drop_what_was_carried(&mut self, dropped: Dropped) {
        let Dropped {
            from,
            at,
            is_a_copy,
        } = dropped;
        let at = self.text.floor_to_a_shown_letter(at);

        let lies_within = if is_a_copy {
            from.start < at && at < from.end
        } else {
            from.start <= at && at <= from.end
        };

        if lies_within || from.is_empty() || from.end > self.text.len() {
            self.select(Selection::at(at));
            return;
        }

        let carried = self.text.slice(from.clone());

        let (changed, with, start) = if is_a_copy {
            (at..at, carried.clone(), at)
        } else if at < from.start {
            let between = self.text.slice(at..from.start);

            (at..from.end, [carried.as_str(), &between].concat(), at)
        } else {
            let between = self.text.slice(from.end..at);
            let start = from.start + between.len();

            (from.start..at, [&between, carried.as_str()].concat(), start)
        };

        self.keep_a_step();
        self.joins = None;
        self.text = self.text.replaced(changed, &with);
        self.selection = Selection::over(&(start..start + carried.len()));
        self.followed += 1;
    }

    fn each_line_chosen(&mut self, changed: impl Fn(&str) -> String) {
        let block = self.lines_chosen();
        let before = self.text.slice(block.clone());
        let after: Vec<String> = before.split('\n').map(changed).collect();

        self.change_lines(block, &after.join("\n"));
    }

    fn change_lines(&mut self, block: Range<usize>, after: &str) {
        if after == self.text.slice(block.clone()) {
            return;
        }

        let was_alone = self.selection.is_empty();
        let from_the_end = block.end - self.selection.head.min(block.end);

        self.keep_a_step();
        self.joins = None;
        self.text = self.text.replaced(block.clone(), after);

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
            text: std::mem::replace(
                &mut self.text,
                step.text.with_tab_stop(self.indentation.stop),
            ),
            selection: std::mem::replace(&mut self.selection, step.selection),
            ending: std::mem::replace(&mut self.ending, step.ending),
        });
        self.joins = None;
        self.followed += 1;
    }

    fn redo(&mut self) {
        let Some(step) = self.undone.pop() else {
            return;
        };

        self.done.push_back(Step {
            text: std::mem::replace(
                &mut self.text,
                step.text.with_tab_stop(self.indentation.stop),
            ),
            selection: std::mem::replace(&mut self.selection, step.selection),
            ending: std::mem::replace(&mut self.ending, step.ending),
        });
        self.joins = None;
        self.followed += 1;
    }
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

const fn closer_of(opener: char) -> Option<char> {
    match opener {
        '{' => Some('}'),
        '(' => Some(')'),
        '[' => Some(']'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Document, Dropped, Selection};
    use crate::{
        format::Ending,
        manners::{Indentation, Manners},
        rope::Rope,
        span::TabStop,
    };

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

        document.is_saved_as(&saved, Ending::CrLf);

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

    const RUST: Manners = Manners {
        line_comment: Some("//"),
        block_comment: Some(("/*", "*/")),
        goes_in_after: &['{', '(', '['],
    };

    const FOUR_SPACES: Indentation = Indentation {
        stop: TabStop::Four,
        uses_spaces: true,
    };

    #[test]
    fn a_line_after_what_opens_stands_one_step_further_in_and_what_closes_goes_below() {
        let mut document = document("fn f() {}\nif x {  \n  plain");

        document.follows_the_manners_of(RUST);
        document.indents_by(FOUR_SPACES);
        selected(&mut document, 8, 8);
        document.apply(Action::Newline);

        assert_eq!(held(&document), "fn f() {\n    \n}\nif x {  \n  plain");
        assert_eq!(document.selection(), Selection::at(13));

        let end = document.text().line_end(3);

        selected(&mut document, end, end);
        document.apply(Action::Newline);

        assert!(held(&document).contains("if x {  \n    \n  plain"));

        document.follows_the_manners_of(Manners::default());
        document.apply(Action::Undo);
        document.apply(Action::Undo);
        selected(&mut document, 8, 8);
        document.apply(Action::Newline);

        assert_eq!(held(&document), "fn f() {\n}\nif x {  \n  plain");
    }

    #[test]
    fn a_new_line_between_brackets_keeps_the_endings_of_the_text() {
        let mut document = Document::of(Rope::from("a {}\r\n"), Ending::CrLf);

        document.follows_the_manners_of(RUST);
        selected(&mut document, 3, 3);
        document.apply(Action::Newline);

        assert_eq!(held(&document), "a {\r\n\t\r\n}\r\n");
        assert_eq!(document.selection(), Selection::at(6));
    }

    #[test]
    fn a_tab_is_spaces_up_to_the_next_stop_where_the_text_uses_them() {
        let mut document = document("ab\n  cd\nef");

        document.indents_by(FOUR_SPACES);
        selected(&mut document, 2, 2);
        document.apply(Action::Indent);

        assert_eq!(held(&document), "ab  \n  cd\nef");

        let end = document.text().len();

        selected(&mut document, 0, end);
        document.apply(Action::Indent);

        assert_eq!(held(&document), "    ab  \n      cd\n    ef");

        document.apply(Action::Outdent);

        assert_eq!(held(&document), "ab  \n  cd\nef");
    }

    #[test]
    fn lines_are_commented_out_and_in_again_at_the_least_indented_of_them() {
        let text = "fn f() {\n    one();\n\n        two();\n}";
        let mut document = document(text);

        document.follows_the_manners_of(RUST);
        selected(&mut document, 13, 31);
        document.apply(Action::Comment);

        assert_eq!(
            held(&document),
            "fn f() {\n    // one();\n\n    //     two();\n}"
        );

        document.apply(Action::Comment);

        assert_eq!(held(&document), text);

        selected(&mut document, 0, 0);
        document.apply(Action::Comment);

        assert!(held(&document).starts_with("// fn f() {\n"));
        assert_eq!(document.selection(), Selection::at(3));

        document.apply(Action::Undo);

        assert_eq!(held(&document), text);
    }

    #[test]
    fn what_has_no_comment_to_the_end_of_a_line_is_wrapped_in_one() {
        let mut document = document("  <p>\n  </p>\nnext");

        document.follows_the_manners_of(Manners {
            block_comment: Some(("<!--", "-->")),
            ..Manners::default()
        });
        selected(&mut document, 0, 12);
        document.apply(Action::Comment);

        assert_eq!(held(&document), "  <!-- <p>\n  </p> -->\nnext");

        document.apply(Action::Comment);

        assert_eq!(held(&document), "  <p>\n  </p>\nnext");

        document.follows_the_manners_of(Manners::default());
        document.apply(Action::Comment);

        assert_eq!(held(&document), "  <p>\n  </p>\nnext");
    }

    #[test]
    fn a_line_is_doubled_below_and_the_cursor_goes_with_the_copy() {
        let mut document = document("one\ntwo");

        selected(&mut document, 1, 1);
        document.apply(Action::Double);

        assert_eq!(held(&document), "one\none\ntwo");
        assert_eq!(document.selection(), Selection::at(5));

        selected(&mut document, 0, 10);
        document.apply(Action::Double);

        assert_eq!(held(&document), "one\none\ntwo\none\none\ntwo");
    }

    #[test]
    fn what_is_dropped_elsewhere_is_moved_or_copied_in_one_step_and_stays_chosen() {
        let dropped = |at, is_a_copy| {
            let mut document = document("one two three");

            document.apply(Action::Drop(Dropped {
                from: 4..8,
                at,
                is_a_copy,
            }));
            document
        };
        let said = |at, is_a_copy| {
            let document = dropped(at, is_a_copy);

            (held(&document), document.selection().range())
        };

        assert_eq!(said(0, false), ("two one three".to_owned(), 0..4));
        assert_eq!(said(13, false), ("one threetwo ".to_owned(), 9..13));
        assert_eq!(said(0, true), ("two one two three".to_owned(), 0..4));
        assert_eq!(said(13, true), ("one two threetwo ".to_owned(), 13..17));
        assert_eq!(said(8, true), ("one two two three".to_owned(), 8..12));

        for (at, is_a_copy) in [(4, false), (6, false), (8, false), (6, true)] {
            assert_eq!(said(at, is_a_copy), ("one two three".to_owned(), at..at));
            assert!(!dropped(at, is_a_copy).can_undo());
        }

        let mut moved = dropped(0, false);

        moved.apply(Action::Undo);

        assert_eq!(held(&moved), "one two three");
        assert!(!moved.can_undo());
    }

    #[test]
    fn lines_change_places_with_their_neighbour_and_stay_within_the_text() {
        let mut document = Document::of(Rope::from("one\r\ntwo\r\nthree\r\n"), Ending::CrLf);

        selected(&mut document, 6, 6);
        document.apply(Action::MoveLines { is_up: true });

        assert_eq!(held(&document), "two\r\none\r\nthree\r\n");
        assert_eq!(document.selection(), Selection::at(1));

        document.apply(Action::MoveLines { is_up: true });

        assert_eq!(held(&document), "two\r\none\r\nthree\r\n");

        document.apply(Action::MoveLines { is_up: false });
        document.apply(Action::MoveLines { is_up: false });

        assert_eq!(held(&document), "one\r\nthree\r\ntwo\r\n");
        assert_eq!(document.selection(), Selection::at(13));

        document.apply(Action::MoveLines { is_up: false });

        assert_eq!(held(&document), "one\r\nthree\r\ntwo\r\n");

        selected(&mut document, 0, 8);
        document.apply(Action::MoveLines { is_up: false });

        assert_eq!(held(&document), "two\r\none\r\nthree\r\n");
        assert_eq!(document.selection().range(), 5..13);
    }

    #[test]
    fn line_endings_are_changed_in_one_step_that_is_undone_with_them() {
        let mut document = document("one\ntwo\n");

        selected(&mut document, 5, 5);

        let changed = Ending::CrLf.applied_to(document.text());

        document.ends_lines_anew(changed, Ending::CrLf);

        assert_eq!(held(&document), "one\r\ntwo\r\n");
        assert_eq!(document.selection(), Selection::at(6));
        assert!(document.is_modified());

        document.apply(Action::Undo);

        assert_eq!(held(&document), "one\ntwo\n");
        assert_eq!(document.ending(), Ending::Lf);
        assert!(!document.is_modified());

        let none = Document::of(Rope::from("x"), Ending::Lf);
        let mut alone = none.clone();

        alone.ends_lines_anew(Ending::CrLf.applied_to(none.text()), Ending::CrLf);

        assert!(alone.is_modified());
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
