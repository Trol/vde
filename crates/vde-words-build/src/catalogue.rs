use std::{
    collections::{BTreeMap, btree_map::Entry as Place},
    path::Path,
};

use fluent_syntax::{
    ast::{Entry, Expression, InlineExpression, Pattern, PatternElement, VariantKey},
    parser,
    unicode::unescape_unicode_to_string,
};

use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Uses {
    Shown,
    Counted,
    ChosenBy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Form(&'static str),
    Exactly(u64),
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Text(String),
    Variable(String),
    Choice {
        by: String,
        among: Vec<(Key, Vec<Part>)>,
        otherwise: Vec<Part>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalogue {
    pub(crate) messages: BTreeMap<String, Vec<Part>>,
}

struct Reader<'a> {
    path: &'a Path,
    patterns: BTreeMap<String, &'a Pattern<&'a str>>,
}

pub(crate) fn is_a_count(variable: &str) -> bool {
    variable == "count" || variable.ends_with("-count")
}

impl Catalogue {
    pub fn read(path: &Path, text: &str) -> Result<Self> {
        let parsed = parser::parse(text).map_err(|(_, errors)| Error::Unreadable {
            path: path.to_path_buf(),
            line: errors.first().map_or(1, |error| {
                text[..error.pos.start.min(text.len())]
                    .lines()
                    .count()
                    .max(1)
            }),
        })?;

        let mut reader = Reader {
            path,
            patterns: BTreeMap::new(),
        };
        let mut told = Vec::new();

        for entry in &parsed.body {
            let (name, pattern, has_attributes) = match entry {
                Entry::Message(message) if message.comment.is_none() => {
                    let name = message.id.name.to_owned();
                    let pattern = message.value.as_ref().ok_or_else(|| Error::Nothing {
                        path: path.to_path_buf(),
                        message: name.clone(),
                    })?;

                    told.push(name.clone());
                    (name, pattern, !message.attributes.is_empty())
                }

                Entry::Term(term) if term.comment.is_none() => (
                    format!("-{}", term.id.name),
                    &term.value,
                    !term.attributes.is_empty(),
                ),

                _ => {
                    return Err(Error::Comment {
                        path: path.to_path_buf(),
                    });
                }
            };

            if has_attributes {
                return Err(Error::Attributes {
                    path: path.to_path_buf(),
                    message: name,
                });
            }

            match reader.patterns.entry(name) {
                Place::Vacant(place) => {
                    place.insert(pattern);
                }

                Place::Occupied(place) => {
                    return Err(Error::Twice {
                        path: path.to_path_buf(),
                        message: place.key().clone(),
                    });
                }
            }
        }

        let messages = told
            .into_iter()
            .map(|name| {
                let parts = reader.parts(&name, reader.patterns[&name], &mut vec![name.clone()])?;

                Ok((name, joined(parts)))
            })
            .collect::<Result<_>>()?;

        Ok(Self { messages })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.messages.keys().map(String::as_str)
    }

    pub fn said(&self, message: &str, given: &[(&str, &str)]) -> Option<String> {
        self.messages
            .get(message)?
            .iter()
            .map(|part| match part {
                Part::Text(text) => Some(text.as_str()),
                Part::Variable(variable) => given
                    .iter()
                    .find(|(name, _)| name == variable)
                    .map(|(_, value)| *value),
                Part::Choice { .. } => None,
            })
            .collect()
    }

    pub fn variables_of(&self, message: &str) -> BTreeMap<&str, Uses> {
        let mut found = BTreeMap::new();

        if let Some(parts) = self.messages.get(message) {
            variables_in(parts, &mut found);
        }

        found
    }
}

impl Reader<'_> {
    fn parts(
        &self,
        message: &str,
        pattern: &Pattern<&str>,
        within: &mut Vec<String>,
    ) -> Result<Vec<Part>> {
        let mut parts = Vec::new();

        for element in &pattern.elements {
            match element {
                PatternElement::TextElement { value } => {
                    parts.push(Part::Text((*value).to_owned()));
                }

                PatternElement::Placeable { expression } => {
                    self.expression(message, expression, within, &mut parts)?;
                }
            }
        }

        Ok(parts)
    }

    fn expression(
        &self,
        message: &str,
        expression: &Expression<&str>,
        within: &mut Vec<String>,
        parts: &mut Vec<Part>,
    ) -> Result<()> {
        let unknown = || Error::Unknown {
            path: self.path.to_path_buf(),
            message: message.to_owned(),
        };

        match expression {
            Expression::Inline(InlineExpression::StringLiteral { value }) => {
                parts.push(Part::Text(unescape_unicode_to_string(value).into_owned()));
            }

            Expression::Inline(InlineExpression::NumberLiteral { value }) => {
                parts.push(Part::Text((*value).to_owned()));
            }

            Expression::Inline(InlineExpression::VariableReference { id }) => {
                parts.push(Part::Variable(id.name.to_owned()));
            }

            Expression::Inline(InlineExpression::Placeable { expression }) => {
                self.expression(message, expression, within, parts)?;
            }

            Expression::Inline(InlineExpression::MessageReference {
                id,
                attribute: None,
            }) => parts.extend(self.mentioned(message, id.name.to_owned(), within)?),

            Expression::Inline(InlineExpression::TermReference {
                id,
                attribute: None,
                arguments: None,
            }) => parts.extend(self.mentioned(message, format!("-{}", id.name), within)?),

            Expression::Select {
                selector: InlineExpression::VariableReference { id },
                variants,
            } => {
                let mut among = Vec::new();
                let mut otherwise = Vec::new();

                for variant in variants {
                    let told = self.parts(message, &variant.value, within)?;

                    if variant.default {
                        otherwise = told;
                    } else {
                        among.push((self.key(message, id.name, &variant.key)?, told));
                    }
                }

                among.sort_by_key(|(key, _)| !matches!(key, Key::Exactly(_)));
                parts.push(Part::Choice {
                    by: id.name.to_owned(),
                    among,
                    otherwise,
                });
            }

            _ => return Err(unknown()),
        }

        Ok(())
    }

    fn mentioned(
        &self,
        message: &str,
        mentioned: String,
        within: &mut Vec<String>,
    ) -> Result<Vec<Part>> {
        let pattern = self
            .patterns
            .get(&mentioned)
            .filter(|_| !within.contains(&mentioned))
            .ok_or_else(|| Error::NotThere {
                path: self.path.to_path_buf(),
                message: message.to_owned(),
                mentioned: mentioned.clone(),
            })?;

        within.push(mentioned);

        let parts = self.parts(message, pattern, within);

        within.pop();
        parts
    }

    fn key(&self, message: &str, variable: &str, key: &VariantKey<&str>) -> Result<Key> {
        const FORMS: [(&str, &str); 6] = [
            ("zero", "Zero"),
            ("one", "One"),
            ("two", "Two"),
            ("few", "Few"),
            ("many", "Many"),
            ("other", "Other"),
        ];

        let (path, message, variable) = (
            self.path.to_path_buf(),
            message.to_owned(),
            variable.to_owned(),
        );
        let is_a_count = is_a_count(&variable);

        match key {
            VariantKey::Identifier { name } => {
                let form = FORMS.iter().find(|(known, _)| known == name);

                match form {
                    Some((_, form)) if is_a_count => Ok(Key::Form(form)),
                    Some(_) => Err(Error::NotACount {
                        path,
                        message,
                        variable,
                    }),
                    None if is_a_count => Err(Error::NoForm {
                        path,
                        message,
                        variable,
                        key: (*name).to_owned(),
                    }),
                    None => Ok(Key::Named((*name).to_owned())),
                }
            }

            VariantKey::NumberLiteral { .. } if !is_a_count => Err(Error::NotACount {
                path,
                message,
                variable,
            }),

            VariantKey::NumberLiteral { value } => {
                value.parse().map(Key::Exactly).map_err(|_| Error::NoForm {
                    path,
                    message,
                    variable,
                    key: (*value).to_owned(),
                })
            }
        }
    }
}

fn joined(parts: Vec<Part>) -> Vec<Part> {
    let mut joined: Vec<Part> = Vec::new();

    for part in parts {
        match (joined.last_mut(), part) {
            (Some(Part::Text(before)), Part::Text(text)) => before.push_str(&text),

            (
                _,
                Part::Choice {
                    by,
                    among,
                    otherwise,
                },
            ) => joined.push(Part::Choice {
                by,
                among: among
                    .into_iter()
                    .map(|(key, parts)| (key, self::joined(parts)))
                    .collect(),
                otherwise: self::joined(otherwise),
            }),

            (_, part) => joined.push(part),
        }
    }

    joined
}

fn variables_in<'a>(parts: &'a [Part], found: &mut BTreeMap<&'a str, Uses>) {
    let mut uses = |variable: &'a str, uses: Uses| {
        let uses = if is_a_count(variable) {
            Uses::Counted
        } else {
            uses
        };
        let known = found.entry(variable).or_insert(uses);

        *known = uses.max(*known);
    };

    for part in parts {
        match part {
            Part::Text(_) => {}
            Part::Variable(variable) => uses(variable, Uses::Shown),
            Part::Choice { by, .. } => uses(by, Uses::ChosenBy),
        }
    }

    for part in parts {
        if let Part::Choice {
            among, otherwise, ..
        } = part
        {
            for (_, parts) in among {
                variables_in(parts, found);
            }

            variables_in(otherwise, found);
        }
    }
}
