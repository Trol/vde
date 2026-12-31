use vde_work::Question;

const NAME: usize = 60;
const PLACE: usize = 120;
const SENTENCES: usize = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hint {
    #[default]
    Answer,
    Confirm,
    Notice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Typed,
    Yes,
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub question: Question,
    pub reply: Reply,
    pub is_retry: bool,
}

impl Hint {
    pub fn said(hint: Option<&str>) -> Self {
        match hint {
            Some("confirm") => Self::Confirm,
            Some("none") => Self::Notice,
            _ => Self::Answer,
        }
    }
}

impl Prompt {
    fn typed(question: Question) -> Self {
        Self {
            question,
            reply: Reply::Typed,
            is_retry: false,
        }
    }

    fn told(question: Question, reply: Reply) -> Self {
        Self {
            question,
            reply,
            is_retry: false,
        }
    }
}

pub fn read(prompt: &str, hint: Hint) -> Prompt {
    if let Some((server, said)) = from_a_server(prompt) {
        return Prompt::typed(asked_by_a_server(server, said));
    }

    match hint {
        Hint::Notice => Prompt::told(noticed(prompt), Reply::Nothing),
        Hint::Confirm => Prompt::told(confirmed(prompt), Reply::Nothing),

        Hint::Answer => yes_or_no(prompt)
            .or_else(|| passphrase(prompt))
            .unwrap_or_else(|| Prompt::typed(written(prompt))),
    }
}

pub fn shown(question: &Question) -> Question {
    let name = |text: &str| plain(text, NAME);
    let place = |text: &str| plain(text, PLACE);
    let sentences = |text: &str| plain(text, SENTENCES);

    match question {
        Question::Passphrase { key } => Question::Passphrase { key: place(key) },

        Question::Password { person, host } => Question::Password {
            person: name(person),
            host: name(host),
        },

        Question::Pin { of } => Question::Pin { of: place(of) },
        Question::GitName { at } => Question::GitName { at: place(at) },
        Question::GitPassword { at } => Question::GitPassword { at: place(at) },

        Question::Sudo { person } => Question::Sudo {
            person: person.as_deref().map(name),
        },

        Question::UnknownHost {
            host,
            kind,
            fingerprint,
        } => Question::UnknownHost {
            host: name(host),
            kind: name(kind),
            fingerprint: place(fingerprint),
        },

        Question::KeyUse { key, fingerprint } => Question::KeyUse {
            key: name(key),
            fingerprint: place(fingerprint),
        },

        Question::Touch { fingerprint } => Question::Touch {
            fingerprint: place(fingerprint),
        },

        Question::FromAServer { server, said } => Question::FromAServer {
            server: name(server),
            said: sentences(said),
        },

        Question::YesOrNo { said } => Question::YesOrNo {
            said: sentences(said),
        },

        Question::Notice { said } => Question::Notice {
            said: sentences(said),
        },

        Question::Other { said } => Question::Other {
            said: sentences(said),
        },
    }
}

pub fn plain(text: &str, most: usize) -> String {
    let seen: String = text
        .chars()
        .filter(|letter| !is_unseen(*letter))
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect();
    let seen: Vec<char> = seen
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();

    if seen.len() <= most {
        return seen.into_iter().collect();
    }

    let kept = most.saturating_sub(1);
    let ending = kept / 2;

    seen[..kept - ending]
        .iter()
        .chain(&['…'])
        .chain(&seen[seen.len() - ending..])
        .collect()
}

const fn is_unseen(letter: char) -> bool {
    matches!(
        letter,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

fn from_a_server(prompt: &str) -> Option<(&str, &str)> {
    let (server, said) = prompt.strip_prefix('(')?.split_once(") ")?;
    let is_a_server = server.contains('@') && !server.contains(char::is_whitespace);

    is_a_server.then_some((server, said))
}

fn asked_by_a_server(server: &str, said: &str) -> Question {
    match server.rsplit_once('@') {
        Some((person, host)) if said.trim().eq_ignore_ascii_case("password:") => {
            Question::Password {
                person: person.to_owned(),
                host: host.to_owned(),
            }
        }

        _ => Question::FromAServer {
            server: server.to_owned(),
            said: said.to_owned(),
        },
    }
}

fn noticed(prompt: &str) -> Question {
    let fingerprint = prompt
        .strip_prefix("Confirm user presence for key ")
        .and_then(|rest| rest.split_whitespace().find(|word| is_a_fingerprint(word)));

    match fingerprint {
        Some(fingerprint) => Question::Touch {
            fingerprint: fingerprint.to_owned(),
        },

        None => Question::Notice {
            said: prompt.to_owned(),
        },
    }
}

fn confirmed(prompt: &str) -> Question {
    let used = prompt
        .strip_prefix("Allow use of key ")
        .and_then(|rest| rest.split_once("?\nKey fingerprint "))
        .and_then(|(key, rest)| {
            let fingerprint = rest.split_whitespace().next()?.trim_end_matches('.');

            is_a_fingerprint(fingerprint).then_some((key, fingerprint))
        });

    match used {
        Some((key, fingerprint)) => Question::KeyUse {
            key: key.to_owned(),
            fingerprint: fingerprint.to_owned(),
        },

        None => Question::YesOrNo {
            said: prompt.to_owned(),
        },
    }
}

fn yes_or_no(prompt: &str) -> Option<Prompt> {
    let ends = prompt.trim_end().trim_end_matches([':', '?']);

    if !ends.ends_with("(yes/no)") && !ends.ends_with("(yes/no/[fingerprint])") {
        return None;
    }

    let question = unknown_host(prompt).unwrap_or_else(|| Question::YesOrNo {
        said: prompt.to_owned(),
    });

    Some(Prompt::told(question, Reply::Yes))
}

fn unknown_host(prompt: &str) -> Option<Question> {
    let rest = prompt.strip_prefix("The authenticity of host '")?;
    let (named, rest) = rest.split_once("' can't be established")?;
    let host = named.split_once(" (").map_or(named, |(host, _)| host);
    let (before, after) = rest.split_once(" key fingerprint is")?;
    let kind = before.split_whitespace().next_back()?;
    let fingerprint = after
        .trim_start_matches(':')
        .split_whitespace()
        .next()?
        .trim_end_matches('.');

    is_a_fingerprint(fingerprint).then(|| Question::UnknownHost {
        host: host.to_owned(),
        kind: kind.to_owned(),
        fingerprint: fingerprint.to_owned(),
    })
}

fn passphrase(prompt: &str) -> Option<Prompt> {
    const PKCS11: &str = "PKCS#11";

    let asked = prompt.strip_suffix(": ")?;
    let (rest, is_retry) = asked
        .strip_prefix("Bad passphrase, try again for ")
        .map(|rest| (rest, true))
        .or_else(|| {
            asked
                .strip_prefix("Enter passphrase for ")
                .map(|rest| (rest, false))
        })?;

    if rest == PKCS11 {
        return Some(Prompt::typed(Question::Pin {
            of: PKCS11.to_owned(),
        }));
    }

    let rest = rest
        .strip_suffix(" (will confirm each use)")
        .unwrap_or(rest);
    let key = quoted(
        rest.strip_prefix("key ")
            .filter(|named| named.starts_with('\''))
            .unwrap_or(rest),
    );

    Some(Prompt {
        is_retry,
        ..Prompt::typed(Question::Passphrase {
            key: key.to_owned(),
        })
    })
}

fn written(prompt: &str) -> Question {
    pin(prompt)
        .or_else(|| password(prompt))
        .or_else(|| of_git(prompt))
        .or_else(|| of_sudo(prompt))
        .unwrap_or_else(|| Question::Other {
            said: prompt.to_owned(),
        })
}

fn pin(prompt: &str) -> Option<Question> {
    let (_, of) = prompt.strip_prefix("Enter PIN")?.split_once("for ")?;
    let of = quoted(of.strip_suffix(": ")?);

    Some(Question::Pin { of: of.to_owned() })
}

fn password(prompt: &str) -> Option<Question> {
    let asked = prompt.strip_suffix("'s password: ")?;
    let (person, host) = asked
        .rsplit_once('@')
        .filter(|_| !asked.contains(char::is_whitespace))?;

    Some(Question::Password {
        person: person.to_owned(),
        host: host.to_owned(),
    })
}

fn of_git(prompt: &str) -> Option<Question> {
    let asked = prompt.strip_suffix("': ")?;
    let at = |what: &str| {
        asked
            .strip_prefix(what)
            .filter(|at| at.contains("://"))
            .map(str::to_owned)
    };

    at("Username for '")
        .map(|at| Question::GitName { at })
        .or_else(|| at("Password for '").map(|at| Question::GitPassword { at }))
}

fn of_sudo(prompt: &str) -> Option<Question> {
    if !prompt.starts_with("[sudo") {
        return None;
    }

    let person = prompt
        .strip_prefix("[sudo] password for ")
        .map(|rest| rest.trim_end().trim_end_matches(':').to_owned());

    Some(Question::Sudo { person })
}

fn quoted(text: &str) -> &str {
    ['\'', '"']
        .into_iter()
        .find_map(|mark| text.strip_prefix(mark)?.strip_suffix(mark))
        .unwrap_or(text)
}

fn is_a_fingerprint(word: &str) -> bool {
    word.starts_with("SHA256:") || word.starts_with("MD5:")
}

#[cfg(test)]
mod tests {
    use vde_work::Question;

    use super::{Hint, Prompt, Reply, plain, read, shown};

    const KEY: &str = "/home/ada/.ssh/id_ed25519";

    fn answered(prompt: &str) -> Prompt {
        read(prompt, Hint::Answer)
    }

    fn passphrase(key: &str) -> Question {
        Question::Passphrase {
            key: key.to_owned(),
        }
    }

    fn password(person: &str, host: &str) -> Question {
        Question::Password {
            person: person.to_owned(),
            host: host.to_owned(),
        }
    }

    #[test]
    fn a_passphrase_is_asked_for_by_ssh_ssh_add_and_ssh_keygen_in_their_own_words() {
        for (prompt, key, is_retry) in [
            (format!("Enter passphrase for key '{KEY}': "), KEY, false),
            (format!("Enter passphrase for \"{KEY}\": "), KEY, false),
            (format!("Enter passphrase for {KEY}: "), KEY, false),
            (
                format!("Enter passphrase for {KEY} (will confirm each use): "),
                KEY,
                false,
            ),
            (format!("Bad passphrase, try again for {KEY}: "), KEY, true),
            (
                format!("Bad passphrase, try again for {KEY} (will confirm each use): "),
                KEY,
                true,
            ),
            (
                "Enter passphrase for /home/ada/my keys/work: ".to_owned(),
                "/home/ada/my keys/work",
                false,
            ),
            (
                "Enter passphrase for key of the office: ".to_owned(),
                "key of the office",
                false,
            ),
        ] {
            let read = answered(&prompt);

            assert_eq!(read.question, passphrase(key), "{prompt}");
            assert_eq!((read.reply, read.is_retry), (Reply::Typed, is_retry));
        }
    }

    #[test]
    fn a_password_is_known_from_ssh_itself_and_from_a_server_that_asks_for_it() {
        for (prompt, person, host) in [
            ("ada@files.example's password: ", "ada", "files.example"),
            (
                "ada@corp.example@files.example's password: ",
                "ada@corp.example",
                "files.example",
            ),
            ("(ada@files.example) Password: ", "ada", "files.example"),
            ("(ada@files.example) password:", "ada", "files.example"),
        ] {
            assert_eq!(
                answered(prompt).question,
                password(person, host),
                "{prompt}"
            );
        }
    }

    #[test]
    fn what_a_server_writes_is_never_taken_for_a_question_of_this_computer() {
        for said in [
            format!("Enter passphrase for key '{KEY}': "),
            "bea@other.example's password: ".to_owned(),
            "Password for 'https://git.example': ".to_owned(),
            "Are you sure you want to continue connecting (yes/no)? ".to_owned(),
            "Verification code: ".to_owned(),
        ] {
            let prompt = format!("(ada@files.example) {said}");

            for hint in [Hint::Answer, Hint::Confirm, Hint::Notice] {
                let read = read(&prompt, hint);

                assert_eq!(
                    read.question,
                    Question::FromAServer {
                        server: "ada@files.example".to_owned(),
                        said: said.clone(),
                    },
                    "{prompt}"
                );
                assert_eq!(read.reply, Reply::Typed);
            }
        }
    }

    #[test]
    fn an_unknown_host_is_read_with_its_fingerprint_from_openssh_9_and_10() {
        let of_nine = "The authenticity of host 'files.example (192.0.2.7)' can't be established.\n\
             ED25519 key fingerprint is SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s.\n\
             This key is not known by any other names.\n\
             Are you sure you want to continue connecting (yes/no/[fingerprint])? ";
        let of_ten = "The authenticity of host 'files.example (192.0.2.7)' can't be established.\n\
             ED25519 key fingerprint is: SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s\n\
             This key is not known by any other names.\n\
             Are you sure you want to continue connecting (yes/no/[fingerprint])? ";
        let with_other_keys = "The authenticity of host 'files.example (192.0.2.7)' can't be established\n\
             but keys of different type are already known for this host.\n\
             ED25519 key fingerprint is SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s.\n\
             Are you sure you want to continue connecting (yes/no)? ";

        for prompt in [of_nine, of_ten, with_other_keys] {
            let read = answered(prompt);

            assert_eq!(
                read.question,
                Question::UnknownHost {
                    host: "files.example".to_owned(),
                    kind: "ED25519".to_owned(),
                    fingerprint: "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s".to_owned(),
                },
                "{prompt}"
            );
            assert_eq!(read.reply, Reply::Yes);
        }
    }

    #[test]
    fn another_question_of_yes_or_no_is_answered_with_the_word() {
        let read = answered("Accept updated hostkeys? (yes/no): ");

        assert_eq!(read.reply, Reply::Yes);
        assert!(matches!(read.question, Question::YesOrNo { .. }));
    }

    #[test]
    fn leave_to_use_a_key_and_a_key_to_be_touched_are_told_apart_by_the_hint() {
        let fingerprint = "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s";
        let used = read(
            &format!("Allow use of key ada@laptop?\nKey fingerprint {fingerprint}."),
            Hint::Confirm,
        );
        let touched = read(
            &format!("Confirm user presence for key ED25519-SK {fingerprint}"),
            Hint::Notice,
        );

        assert_eq!(
            used.question,
            Question::KeyUse {
                key: "ada@laptop".to_owned(),
                fingerprint: fingerprint.to_owned(),
            }
        );
        assert_eq!(
            touched.question,
            Question::Touch {
                fingerprint: fingerprint.to_owned(),
            }
        );
        assert_eq!(
            (used.reply, touched.reply),
            (Reply::Nothing, Reply::Nothing)
        );
        assert!(matches!(
            read("Allow shared connection to files.example? ", Hint::Confirm).question,
            Question::YesOrNo { .. }
        ));
        assert_eq!(Hint::said(Some("confirm")), Hint::Confirm);
        assert_eq!(Hint::said(Some("none")), Hint::Notice);
        assert_eq!(Hint::said(None), Hint::Answer);
    }

    #[test]
    fn pins_git_and_sudo_are_read_from_their_own_words() {
        let git = "https://ada@git.example";

        for (prompt, question) in [
            (
                "Enter PIN for ED25519-SK key SHA256:abc: ".to_owned(),
                Question::Pin {
                    of: "ED25519-SK key SHA256:abc".to_owned(),
                },
            ),
            (
                "Enter PIN and confirm user presence for ED25519-SK key SHA256:abc: ".to_owned(),
                Question::Pin {
                    of: "ED25519-SK key SHA256:abc".to_owned(),
                },
            ),
            (
                "Enter PIN for 'Work card': ".to_owned(),
                Question::Pin {
                    of: "Work card".to_owned(),
                },
            ),
            (
                "Enter passphrase for PKCS#11: ".to_owned(),
                Question::Pin {
                    of: "PKCS#11".to_owned(),
                },
            ),
            (
                "Username for 'https://git.example': ".to_owned(),
                Question::GitName {
                    at: "https://git.example".to_owned(),
                },
            ),
            (
                format!("Password for '{git}': "),
                Question::GitPassword { at: git.to_owned() },
            ),
            (
                "[sudo] password for ada: ".to_owned(),
                Question::Sudo {
                    person: Some("ada".to_owned()),
                },
            ),
            (
                "[sudo: authenticate] Password: ".to_owned(),
                Question::Sudo { person: None },
            ),
            (
                "[sudo] Passwort für ada: ".to_owned(),
                Question::Sudo { person: None },
            ),
        ] {
            assert_eq!(answered(&prompt).question, question, "{prompt}");
        }
    }

    #[test]
    fn what_is_not_known_is_kept_as_it_was_written() {
        for prompt in [
            "Enter ada@files.example's old password: ",
            "Retype ada@files.example's new password: ",
            "Enter lock password: ",
            "Please type 'yes', 'no' or the fingerprint: ",
            "Password for 'the safe': ",
            "",
        ] {
            assert_eq!(
                answered(prompt).question,
                Question::Other {
                    said: prompt.to_owned(),
                },
                "{prompt}"
            );
        }
    }

    #[test]
    fn nothing_unseen_or_that_turns_the_writing_or_begins_a_line_is_shown() {
        let faked =
            "safe\u{202e}txt.exe\nYour password was checked.\r\t\u{1b}[31mred\u{200b}\u{2066}";

        assert_eq!(
            plain(faked, 300),
            "safetxt.exe Your password was checked. [31mred"
        );
        assert_eq!(
            shown(&Question::Password {
                person: "ada\u{2028}\u{3164}".to_owned(),
                host: "files\u{feff}.example".to_owned(),
            }),
            password("ada", "files.example")
        );
    }

    #[test]
    fn what_is_too_long_loses_its_middle_and_keeps_both_ends() {
        let host = format!("github.com.{}.evil.example", "a".repeat(200));
        let cut = plain(&host, 40);

        assert_eq!(cut.chars().count(), 40);
        assert!(cut.starts_with("github.com."), "{cut}");
        assert!(cut.ends_with(".evil.example"), "{cut}");
        assert!(cut.contains('…'), "{cut}");
        assert_eq!(plain("short", 40), "short");
    }
}
