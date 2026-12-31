use std::{collections::BTreeMap, fmt::Write as _};

use crate::{
    catalogue::{Catalogue, Key, Part, Uses, is_a_count},
    error::{Error, Result},
};

const LANGUAGES: [(&str, &str, bool); 4] = [
    ("en", "English", false),
    ("ar", "Arabic", true),
    ("de", "German", false),
    ("pl", "Polish", false),
];
const WORDS_OF_RUST: [&str; 51] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    Crate,
    All,
}

pub(crate) struct Told {
    pub language: String,
    pub catalogue: Catalogue,
}

struct Speaker<'a> {
    name: &'static str,
    is_leftward: bool,
    parts: &'a [Part],
}

pub(crate) fn module(told: &[Told], reach: Reach) -> Result<String> {
    let [source, others @ ..] = told else {
        return Ok(String::new());
    };
    let mut written = String::new();

    for Told {
        language,
        catalogue,
    } in others
    {
        refuse_what_the_source_lacks(language, catalogue, &source.catalogue)?;
    }

    for name in source.catalogue.names() {
        let speakers = told
            .iter()
            .filter_map(|told| {
                let parts = told.catalogue.messages.get(name)?;

                Some(speaker(&told.language, parts))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut variables: BTreeMap<&str, Uses> = BTreeMap::new();

        for told in told {
            for (variable, uses) in told.catalogue.variables_of(name) {
                let known = variables.entry(variable).or_insert(uses);

                *known = uses.max(*known);
            }
        }

        function(&mut written, name, &variables, &speakers, reach)?;
    }

    Ok(written)
}

fn refuse_what_the_source_lacks(
    language: &str,
    catalogue: &Catalogue,
    source: &Catalogue,
) -> Result<()> {
    for name in catalogue.names() {
        if !source.messages.contains_key(name) {
            return Err(Error::NotInTheSource {
                language: language.to_owned(),
                message: name.to_owned(),
            });
        }

        let known = source.variables_of(name);

        if let Some(variable) = catalogue
            .variables_of(name)
            .into_keys()
            .find(|variable| !known.contains_key(variable))
        {
            return Err(Error::VariableNotInTheSource {
                language: language.to_owned(),
                message: name.to_owned(),
                variable: variable.to_owned(),
            });
        }
    }

    Ok(())
}

fn speaker<'a>(language: &str, parts: &'a [Part]) -> Result<Speaker<'a>> {
    LANGUAGES
        .iter()
        .find(|(code, ..)| *code == language)
        .map(|(_, name, is_leftward)| Speaker {
            name,
            is_leftward: *is_leftward,
            parts,
        })
        .ok_or_else(|| Error::LanguageNotKnown(language.to_owned()))
}

fn function(
    on: &mut String,
    name: &str,
    variables: &BTreeMap<&str, Uses>,
    speakers: &[Speaker<'_>],
    reach: Reach,
) -> Result<()> {
    let known = in_rust(name)?;
    let taken = variables
        .iter()
        .map(|(variable, uses)| {
            let sort = match uses {
                Uses::Shown => "impl ::std::fmt::Display",
                Uses::Counted => "impl ::std::convert::Into<::vde_words::Count>",
                Uses::ChosenBy => "&str",
            };

            Ok(format!("{}: {sort}", in_rust(variable)?))
        })
        .collect::<Result<Vec<_>>>()?
        .join(", ");
    let (reach, given) = (
        match reach {
            Reach::Crate => "pub(crate)",
            Reach::All => "pub",
        },
        if variables.is_empty() {
            "&'static str"
        } else {
            "::std::string::String"
        },
    );

    line(on, 0, "#[allow(clippy::all)]");
    line(on, 0, &format!("{reach} fn {known}({taken}) -> {given} {{"));

    if !variables.is_empty() {
        line(on, 1, "let mut told = ::std::string::String::new();");

        for variable in variables.keys().filter(|variable| is_a_count(variable)) {
            let variable = in_rust(variable)?;

            line(
                on,
                1,
                &format!("let {variable}: ::vde_words::Count = {variable}.into();"),
            );
        }
    }

    line(on, 1, "match ::vde_words::spoken() {");

    for speaker in speakers.iter().skip(1) {
        arm(
            on,
            speaker,
            &format!("::vde_words::Language::{}", speaker.name),
            variables,
        )?;
    }

    if let Some(source) = speakers.first() {
        arm(on, source, "_", variables)?;
    }

    line(on, 1, "}");

    if !variables.is_empty() {
        line(on, 1, "told");
    }

    line(on, 0, "}");
    Ok(())
}

fn arm(
    on: &mut String,
    speaker: &Speaker<'_>,
    language: &str,
    variables: &BTreeMap<&str, Uses>,
) -> Result<()> {
    if variables.is_empty() {
        let text = speaker
            .parts
            .iter()
            .map(|part| match part {
                Part::Text(text) => text.as_str(),
                _ => "",
            })
            .collect::<String>();

        line(on, 2, &format!("{language} => {text:?},"));
        return Ok(());
    }

    line(on, 2, &format!("{language} => {{"));
    says(on, speaker, speaker.parts, 3)?;
    line(on, 2, "}");
    Ok(())
}

fn says(on: &mut String, speaker: &Speaker<'_>, parts: &[Part], depth: usize) -> Result<()> {
    const ISOLATED: (&str, &str) = ("\\u{2068}", "\\u{2069}");

    for part in parts {
        match part {
            Part::Text(text) => line(on, depth, &format!("told.push_str({text:?});")),

            Part::Variable(variable) => {
                let (before, after) = if speaker.is_leftward && !is_a_count(variable) {
                    ISOLATED
                } else {
                    ("", "")
                };

                line(
                    on,
                    depth,
                    &format!(
                        "let _ = ::std::fmt::Write::write_fmt(&mut told, \
                         ::std::format_args!(\"{before}{{}}{after}\", {}));",
                        in_rust(variable)?
                    ),
                );
            }

            Part::Choice {
                by,
                among,
                otherwise,
            } => {
                let by = in_rust(by)?;

                for (key, parts) in among {
                    let is_it = match key {
                        Key::Exactly(count) => format!("{by}.is({count})"),
                        Key::Named(name) => format!("{by} == {name:?}"),
                        Key::Form(form) => format!(
                            "{by}.takes(::vde_words::Form::{form}, ::vde_words::Language::{})",
                            speaker.name
                        ),
                    };

                    line(on, depth, &format!("if {is_it} {{"));
                    says(on, speaker, parts, depth + 1)?;
                    line(on, depth, "} else");
                }

                line(on, depth, "{");
                says(on, speaker, otherwise, depth + 1)?;
                line(on, depth, "}");
            }
        }
    }

    Ok(())
}

fn in_rust(name: &str) -> Result<String> {
    if WORDS_OF_RUST.contains(&name) || name == "told" {
        return Err(Error::WordOfRust {
            message: name.to_owned(),
        });
    }

    Ok(name.replace('-', "_").to_lowercase())
}

fn line(on: &mut String, depth: usize, text: &str) {
    let _ = writeln!(on, "{:1$}{text}", "", depth * 4);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Reach, Told, module};
    use crate::{catalogue::Catalogue, error::Error};

    fn told(language: &str, text: &str) -> Told {
        Told {
            language: language.to_owned(),
            catalogue: Catalogue::read(Path::new(language), text).unwrap(),
        }
    }

    #[test]
    fn a_message_without_variables_is_a_text_that_lasts() {
        let written = module(
            &[
                told("en", "not-now = Not now"),
                told("de", "not-now = Nicht jetzt"),
            ],
            Reach::Crate,
        )
        .unwrap();

        assert!(written.contains("pub(crate) fn not_now() -> &'static str"));
        assert!(written.contains("::vde_words::Language::German => \"Nicht jetzt\""));
        assert!(written.contains("_ => \"Not now\""));
    }

    #[test]
    fn a_message_is_said_with_what_is_given_for_its_variables() {
        let catalogue = told("en", "with-acute = { $letter } with acute").catalogue;

        assert_eq!(
            catalogue.said("with-acute", &[("letter", "a")]).as_deref(),
            Some("a with acute")
        );
        assert_eq!(catalogue.said("with-acute", &[]), None);
        assert_eq!(catalogue.said("with-grave", &[("letter", "a")]), None);
    }

    #[test]
    fn variables_are_taken_in_the_order_of_the_alphabet() {
        let written = module(
            &[told("en", "moved = { $name } to { $folder }, { $count }")],
            Reach::All,
        )
        .unwrap();

        assert!(written.contains(
            "pub fn moved(count: impl ::std::convert::Into<::vde_words::Count>, \
             folder: impl ::std::fmt::Display, name: impl ::std::fmt::Display)"
        ));
    }

    #[test]
    fn a_translation_may_not_say_more_than_the_source() {
        let source = || told("en", "moved = { $name } moved");
        let refused = |text| module(&[source(), told("de", text)], Reach::Crate).unwrap_err();

        assert!(matches!(
            refused("gone = Fort"),
            Error::NotInTheSource { .. }
        ));
        assert!(matches!(
            refused("moved = { $file } verschoben"),
            Error::VariableNotInTheSource { .. }
        ));
    }

    #[test]
    fn what_cannot_be_checked_is_refused() {
        let refused =
            |text: &str| Catalogue::read(Path::new("en.ftl"), text).expect_err("it is refused");

        assert!(matches!(refused("a = { $b"), Error::Unreadable { .. }));
        assert!(matches!(refused("# told\na = b"), Error::Comment { .. }));
        assert!(matches!(refused("a = b\na = c"), Error::Twice { .. }));
        assert!(matches!(refused("a = { b }"), Error::NotThere { .. }));
        assert!(matches!(refused("a = { a }"), Error::NotThere { .. }));
        assert!(matches!(
            refused("a = { NUMBER($b) }"),
            Error::Unknown { .. }
        ));
        assert!(matches!(
            refused("a = { $size ->\n    [one] b\n   *[other] c\n }"),
            Error::NotACount { .. }
        ));
        assert!(matches!(
            refused("a = { $count ->\n    [single] b\n   *[other] c\n }"),
            Error::NoForm { .. }
        ));
    }
}
