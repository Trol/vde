#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterSpan {
    pub start: usize,
    pub end: usize,
    pub left: f32,
    pub right: f32,
    pub is_leftward: bool,
}
