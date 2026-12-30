use vde_text::Style;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Element<M> {
    Label { text: String, style: Style },
    Button { text: String, message: M },
    Row(Vec<Self>),
    Column(Vec<Self>),
}

impl<M> Element<M> {
    pub fn label(text: impl Into<String>) -> Self {
        Self::Label {
            text: text.into(),
            style: Style::BODY,
        }
    }

    pub fn title(text: impl Into<String>) -> Self {
        Self::Label {
            text: text.into(),
            style: Style::TITLE,
        }
    }

    pub fn button(text: impl Into<String>, message: M) -> Self {
        Self::Button {
            text: text.into(),
            message,
        }
    }
}
