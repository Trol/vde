use std::ops::Range;

use vde_core::{LetterSpan, is_read_leftward};
use vde_words::spoken;

use crate::{Measure, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Caret {
    pub place: usize,
    pub leans_ahead: bool,
}

impl Caret {
    pub fn ahead_of(place: usize) -> Self {
        Self {
            place,
            leans_ahead: true,
        }
    }

    pub fn behind(place: usize) -> Self {
        Self {
            place,
            leans_ahead: false,
        }
    }

    pub fn under(self, text: &str, rect: Rect, x: f32, measure: &Measure) -> Self {
        let spans = measure.letter_spans(text);
        let scrolled = scrolled_to_show(text, &spans, self.x_among(&spans), rect, measure);

        Self::nearest(&spans, x - rect.x + scrolled)
    }

    pub fn letter_under(
        self,
        text: &str,
        rect: Rect,
        x: f32,
        measure: &Measure,
    ) -> Option<LetterSpan> {
        let spans = measure.letter_spans(text);
        let scrolled = scrolled_to_show(text, &spans, self.x_among(&spans), rect, measure);
        let within = x - rect.x + scrolled;

        spans
            .iter()
            .find(|span| (span.left..span.right).contains(&within))
            .copied()
    }

    pub fn x_of(self, other: Self, text: &str, rect: Rect, measure: &Measure) -> f32 {
        let spans = measure.letter_spans(text);
        let scrolled = scrolled_to_show(text, &spans, self.x_among(&spans), rect, measure);

        rect.x + other.x_among(&spans) - scrolled
    }

    pub fn x_among(self, spans: &[LetterSpan]) -> f32 {
        let ahead = self.letter_ahead(spans).map(leading_edge);
        let behind = self.letter_behind(spans).map(trailing_edge);

        let x = if self.leans_ahead {
            ahead.or(behind)
        } else {
            behind.or(ahead)
        };

        x.unwrap_or(0.0)
    }

    pub fn leaning_on(self, spans: &[LetterSpan]) -> Option<&LetterSpan> {
        let (ahead, behind) = (self.letter_ahead(spans), self.letter_behind(spans));

        if self.leans_ahead {
            ahead.or(behind)
        } else {
            behind.or(ahead)
        }
    }

    pub fn nearest(spans: &[LetterSpan], x: f32) -> Self {
        let away = |span: &LetterSpan| (span.left - x).max(x - span.right).max(0.0);
        let under = spans
            .iter()
            .find(|span| (span.left..span.right).contains(&x))
            .or_else(|| spans.iter().min_by(|a, b| away(a).total_cmp(&away(b))));

        match under {
            Some(span) if 2.0 * x > span.left + span.right => on_the_right_of(span),
            Some(span) => on_the_left_of(span),
            None => Self::default(),
        }
    }

    pub fn beside(spans: &[LetterSpan], x: f32, is_leftwards: bool) -> Option<Self> {
        const SAME_PLACE: f32 = 0.25;

        let wide = spans.iter().filter(|span| span.right > span.left);

        if is_leftwards {
            wide.filter(|span| span.left < x - SAME_PLACE)
                .max_by(|a, b| a.left.total_cmp(&b.left))
                .map(on_the_left_of)
        } else {
            wide.filter(|span| span.right > x + SAME_PLACE)
                .min_by(|a, b| a.right.total_cmp(&b.right))
                .map(on_the_right_of)
        }
    }

    fn letter_ahead(self, spans: &[LetterSpan]) -> Option<&LetterSpan> {
        spans.iter().find(|span| span.start == self.place)
    }

    fn letter_behind(self, spans: &[LetterSpan]) -> Option<&LetterSpan> {
        spans.iter().find(|span| span.end == self.place)
    }
}

pub(crate) fn begins_at_the_right(text: &str) -> bool {
    is_read_leftward(text).unwrap_or_else(|| spoken().is_leftward())
}

pub(crate) fn scrolled_to_show(
    text: &str,
    spans: &[LetterSpan],
    caret_at: f32,
    rect: Rect,
    measure: &Measure,
) -> f32 {
    let caret = measure.of(2.0).max(1.0);

    if !begins_at_the_right(text) {
        return (caret_at + caret - rect.width).max(0.0);
    }

    let whole = spans.iter().map(|span| span.right).fold(0.0, f32::max);

    (whole + caret - rect.width).min(caret_at)
}

pub(crate) fn runs_of(spans: &[LetterSpan], within: Range<usize>, mut run: impl FnMut(f32, f32)) {
    const TOUCHING: f32 = 0.5;

    let mut open: Option<(f32, f32)> = None;

    for span in spans
        .iter()
        .filter(|span| span.start >= within.start && span.end <= within.end)
    {
        open = Some(match open {
            Some((left, right))
                if span.left <= right + TOUCHING && span.right >= left - TOUCHING =>
            {
                (left.min(span.left), right.max(span.right))
            }

            Some((left, right)) => {
                run(left, right);
                (span.left, span.right)
            }

            None => (span.left, span.right),
        });
    }

    if let Some((left, right)) = open {
        run(left, right);
    }
}

fn leading_edge(span: &LetterSpan) -> f32 {
    if span.is_leftward {
        span.right
    } else {
        span.left
    }
}

fn trailing_edge(span: &LetterSpan) -> f32 {
    if span.is_leftward {
        span.left
    } else {
        span.right
    }
}

fn on_the_left_of(span: &LetterSpan) -> Caret {
    if span.is_leftward {
        Caret::behind(span.end)
    } else {
        Caret::ahead_of(span.start)
    }
}

fn on_the_right_of(span: &LetterSpan) -> Caret {
    if span.is_leftward {
        Caret::ahead_of(span.start)
    } else {
        Caret::behind(span.end)
    }
}
