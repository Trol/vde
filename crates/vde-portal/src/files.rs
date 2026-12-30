use std::{
    collections::HashMap,
    env, io,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
};

use parking_lot::Mutex;
use vde_core::address_of;
use vde_work::{Ask, Choosing, Chosen, Rule, Sort, Wanted};
use zbus::{OwnedVariant, Variant};

pub type Options = HashMap<String, OwnedVariant>;
pub type Results = HashMap<&'static str, Variant<'static>>;
pub type Asked = Arc<Mutex<Option<Child>>>;

type SentSort = (String, Vec<(u32, String)>);
type SentAsk = (String, String, Vec<(String, String)>, String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Open,
    Save,
    SaveSeveral,
}

pub fn said<T: TryFrom<OwnedVariant>>(options: &Options, name: &str) -> Option<T> {
    T::try_from(options.get(name)?.try_clone().ok()?).ok()
}

pub fn wanted(how: How, title: &str, parent: &str, options: &Options) -> Choosing {
    let flag = |name| said::<bool>(options, name).unwrap_or_default();
    let several = flag("multiple");
    let mut sorts: Vec<SentSort> = said(options, "filters").unwrap_or_default();
    let current: Option<SentSort> = said(options, "current_filter");
    let sort = current.map_or(0, |current| {
        sorts
            .iter()
            .position(|sort| *sort == current)
            .unwrap_or_else(|| {
                sorts.push(current);
                sorts.len() - 1
            })
    });

    Choosing {
        title: title.to_owned(),
        accept: said::<String>(options, "accept_label")
            .map(|label| without_a_mnemonic(&label))
            .filter(|label| !label.is_empty()),
        wanted: match how {
            How::Open if flag("directory") => Wanted::Folders { several },
            How::Open => Wanted::Files { several },
            How::Save => Wanted::ANewFile {
                name: said(options, "current_name").unwrap_or_default(),
            },
            How::SaveSeveral => Wanted::AFolderFor {
                names: said::<Vec<Vec<u8>>>(options, "files")
                    .unwrap_or_default()
                    .into_iter()
                    .map(path_in)
                    .collect(),
            },
        },
        folder: said(options, "current_folder").map(path_in),
        chosen: said(options, "current_file").map(path_in),
        sorts: sorts.into_iter().map(sort_of).collect(),
        sort,
        asks: said::<Vec<SentAsk>>(options, "choices")
            .unwrap_or_default()
            .into_iter()
            .map(ask_of)
            .collect(),
        parent: parent.strip_prefix("wayland:").map(str::to_owned),
    }
}

pub fn told(chosen: &Chosen, asked: &Choosing, options: &Options) -> Results {
    let paths = match &asked.wanted {
        Wanted::AFolderFor { names } => chosen
            .paths
            .first()
            .map(|folder| names.iter().map(|name| free_name(folder, name)).collect())
            .unwrap_or_default(),
        _ => chosen.paths.clone(),
    };
    let uris: Vec<String> = paths.iter().map(|path| address_of(path)).collect();
    let mut results = HashMap::from([("uris", Variant::from(uris))]);

    if !chosen.answers.is_empty() {
        results.insert("choices", Variant::from(chosen.answers.clone()));
    }

    let sorts: Vec<SentSort> = said(options, "filters").unwrap_or_default();
    let sort = chosen
        .sort
        .and_then(|sort| sorts.into_iter().nth(sort))
        .or_else(|| said(options, "current_filter"));

    if let Some(sort) = sort {
        results.insert("current_filter", Variant::from(sort));
    }

    if let Wanted::Files { .. } = asked.wanted {
        results.insert("writable", Variant::from(true));
    }

    results
}

pub fn asks(choosing: &Choosing, asked: &Asked) -> io::Result<Option<Chosen>> {
    const FILES: &str = "vde-files";

    let program = env::current_exe()?.with_file_name(FILES);
    let mut child = Command::new(program)
        .arg(Choosing::ASKED_BY)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());

    *asked.lock() = Some(child);

    if let Some(stdin) = stdin {
        choosing.told(stdin)?;
    }

    let chosen = stdout.and_then(|stdout| Chosen::heard(stdout).ok());

    if let Some(mut child) = asked.lock().take() {
        child.wait()?;
    }

    Ok(chosen)
}

fn sort_of((name, rules): SentSort) -> Sort {
    const BY_NAME: u32 = 0;

    Sort {
        name,
        rules: rules
            .into_iter()
            .map(|(kind, rule)| {
                if kind == BY_NAME {
                    Rule::Named(rule)
                } else {
                    Rule::OfAKind(rule)
                }
            })
            .collect(),
    }
}

fn ask_of((id, text, options, answer): SentAsk) -> Ask {
    let usual = options
        .first()
        .map_or_else(|| Ask::NO.to_owned(), |(id, _)| id.clone());

    Ask {
        id,
        text,
        answer: if answer.is_empty() { usual } else { answer },
        options,
    }
}

fn path_in(mut bytes: Vec<u8>) -> PathBuf {
    if let Some(end) = bytes.iter().position(|byte| *byte == 0) {
        bytes.truncate(end);
    }

    std::ffi::OsString::from_vec(bytes).into()
}

fn without_a_mnemonic(label: &str) -> String {
    let mut told = String::new();
    let mut letters = label.chars();

    while let Some(letter) = letters.next() {
        if letter == '_' {
            told.extend(letters.next());
        } else {
            told.push(letter);
        }
    }

    told
}

fn free_name(folder: &Path, name: &Path) -> PathBuf {
    let path = folder.join(name.file_name().unwrap_or_default());

    if !path.exists() {
        return path;
    }

    let stem = path.file_stem().unwrap_or_default().to_owned();
    let ending = path.extension().map(ToOwned::to_owned);

    (2..)
        .map(|count| {
            let mut name = stem.clone();

            name.push(format!(" ({count})"));

            if let Some(ending) = &ending {
                name.push(".");
                name.push(ending);
            }

            folder.join(name)
        })
        .find(|path| !path.exists())
        .unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        path::{Path, PathBuf},
    };

    use vde_work::{Ask, Chosen, Rule, Wanted};
    use zbus::{OwnedVariant, Variant};

    use super::{How, Options, free_name, told, wanted, without_a_mnemonic};

    fn options<const N: usize>(told: [(&str, Variant<'static>); N]) -> Options {
        HashMap::from(
            told.map(|(name, value)| (name.to_owned(), OwnedVariant::try_from(value).unwrap())),
        )
    }

    fn sort(name: &str, rules: &[(u32, &str)]) -> (String, Vec<(u32, String)>) {
        (
            name.to_owned(),
            rules
                .iter()
                .map(|(kind, rule)| (*kind, (*rule).to_owned()))
                .collect(),
        )
    }

    #[test]
    fn what_a_program_wants_is_understood() {
        let pictures = sort("Pictures", &[(1, "image/*"), (0, "*.xcf")]);
        let all = sort("All", &[(0, "*")]);
        let options = options([
            ("multiple", true.into()),
            ("accept_label", "_Take__it".to_owned().into()),
            ("filters", vec![pictures, all.clone()].into()),
            ("current_filter", all.into()),
            ("current_folder", b"/tmp\0".to_vec().into()),
            (
                "choices",
                vec![(
                    "mode".to_owned(),
                    "Read only".to_owned(),
                    Vec::<(String, String)>::new(),
                    String::new(),
                )]
                .into(),
            ),
        ]);
        let asked = wanted(How::Open, "Open", "wayland:vde-1", &options);

        assert_eq!(asked.wanted, Wanted::Files { several: true });
        assert_eq!(asked.accept.as_deref(), Some("Take_it"));
        assert_eq!(asked.sort, 1);
        assert_eq!(asked.sorts[0].rules[1], Rule::Named("*.xcf".to_owned()));
        assert_eq!(asked.folder, Some(PathBuf::from("/tmp")));
        assert_eq!(asked.parent.as_deref(), Some("vde-1"));
        assert!(asked.asks[0].is_yes_or_no());
        assert_eq!(asked.asks[0].answer, Ask::NO);

        let chosen = Chosen {
            paths: vec![PathBuf::from("/tmp/a b")],
            sort: Some(0),
            answers: vec![("mode".to_owned(), Ask::YES.to_owned())],
        };
        let told = told(&chosen, &asked, &options);

        assert_eq!(
            told["uris"],
            Variant::from(vec!["file:///tmp/a%20b".to_owned()])
        );
        assert_eq!(told.len(), 4);
    }

    #[test]
    fn a_label_loses_only_its_marks() {
        for (label, told) in [("_Open", "Open"), ("Open", "Open"), ("a__b_", "a_b")] {
            assert_eq!(without_a_mnemonic(label), told);
        }
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        assert_eq!(
            free_name(Path::new("/etc"), Path::new("passwd")),
            Path::new("/etc/passwd (2)")
        );
        assert_eq!(
            free_name(Path::new("/nowhere"), Path::new("../a.txt")),
            Path::new("/nowhere/a.txt")
        );
    }
}
