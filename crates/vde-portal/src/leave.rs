use std::{collections::HashMap, io};

use vde_work::{Granted, Leave};
use zbus::Variant;

use crate::{
    files::{Options, Results, SentAsk, ask_of, said, without_a_mnemonic},
    programs::{Asked, answered_by},
};

pub fn to_do(title: String, about: String, more: String, options: &Options) -> Leave {
    let label = |name| {
        said::<String>(options, name)
            .map(|label| without_a_mnemonic(&label))
            .unwrap_or_default()
    };

    Leave {
        title,
        about,
        more,
        picture: None,
        grants: label("grant_label"),
        denies: label("deny_label"),
        asks: said::<Vec<SentAsk>>(options, "choices")
            .unwrap_or_default()
            .into_iter()
            .map(ask_of)
            .collect(),
    }
}

pub fn given(leave: &Leave, asked: &Asked) -> io::Result<Option<Granted>> {
    let mut told = Vec::new();

    leave.told(&mut told)?;

    let answer = answered_by("vde-consent", [Leave::ASKED_BY.to_owned()], &told, asked)?;

    Ok(answer.and_then(|answer| Granted::heard(answer.as_slice()).ok()))
}

pub fn told(granted: Granted) -> Results {
    HashMap::from([("choices", Variant::from(granted.answers))])
}

pub fn program_for_it(
    offered: Vec<String>,
    last: Option<String>,
    asked: &Asked,
) -> io::Result<Option<Results>> {
    let last = last.filter(|last| offered.contains(last));
    let arguments = ["--choose".to_owned()]
        .into_iter()
        .chain(last)
        .chain(offered);
    let answer = answered_by("vde-launcher", arguments, &[], asked)?;

    Ok(answer.and_then(|answer| chosen(&String::from_utf8_lossy(&answer))))
}

fn chosen(answer: &str) -> Option<Results> {
    let mut said = answer.lines().map(|line| Variant::from(line.to_owned()));
    let choice = said.next()?;

    Some(
        [("choice", choice)]
            .into_iter()
            .chain(said.next().map(|token| ("activation_token", token)))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use vde_work::Ask;
    use zbus::{OwnedVariant, Variant};

    use super::{chosen, to_do};
    use crate::files::Options;

    #[test]
    fn a_question_keeps_its_labels_and_what_else_is_asked() {
        let asks = vec![(
            "sound".to_owned(),
            "Sound too".to_owned(),
            Vec::<(String, String)>::new(),
            String::new(),
        )];
        let options: Options = HashMap::from([
            (
                "grant_label".to_owned(),
                OwnedVariant::try_from(Variant::from("_Share")).unwrap(),
            ),
            (
                "choices".to_owned(),
                OwnedVariant::try_from(Variant::from(asks)).unwrap(),
            ),
        ]);
        let leave = to_do("May it?".to_owned(), String::new(), String::new(), &options);

        assert_eq!(leave.grants, "Share");
        assert_eq!(leave.denies, "");
        assert_eq!(leave.asks[0].answer, Ask::NO);
    }

    #[test]
    fn a_program_is_chosen_by_its_name_and_may_come_to_the_front() {
        let told = chosen("org.kde.kwrite\ntoken\n").unwrap();

        assert_eq!(told["choice"], Variant::from("org.kde.kwrite"));
        assert_eq!(told["activation_token"], Variant::from("token"));
        assert_eq!(chosen("org.kde.kwrite").unwrap().len(), 1);
        assert!(chosen("").is_none());
    }
}
