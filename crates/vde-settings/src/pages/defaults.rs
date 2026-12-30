use std::{sync::Arc, thread};

use parking_lot::Mutex;
use vde_programs::{Entry as Program, FOLDER, Mimes, Openers};
use vde_toolkit::{Desk, Element, Offer, Offers, Post, Setting};
use vde_words::common;

use crate::{
    Message, SettingsApp,
    faces::Faces,
    sheet::{Row, Sheet},
    words,
};

const WEB_SOUGHT: [&str; 2] = ["x-scheme-handler/http", "x-scheme-handler/https"];
const WEB_WRITTEN: [&str; 3] = [
    "x-scheme-handler/http",
    "x-scheme-handler/https",
    "text/html",
];
const MAIL: [&str; 1] = ["x-scheme-handler/mailto"];
const TEXT: [&str; 1] = ["text/plain"];
const PICTURES: [&str; 4] = ["image/png", "image/jpeg", "image/webp", "image/gif"];
const FILMS: [&str; 3] = ["video/mp4", "video/x-matroska", "video/webm"];
const MUSIC: [&str; 4] = ["audio/mpeg", "audio/flac", "audio/ogg", "audio/x-wav"];
const PDF: [&str; 1] = ["application/pdf"];
const FOLDERS: [&str; 1] = [FOLDER];
const ARCHIVES: [&str; 5] = [
    "application/zip",
    "application/x-tar",
    "application/gzip",
    "application/x-compressed-tar",
    "application/x-7z-compressed",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Web,
    Mail,
    Text,
    Pictures,
    Films,
    Music,
    Pdf,
    Folders,
    Archives,
}

#[derive(Clone, Debug)]
pub enum Asked {
    Loaded(Arc<Openers>, Arc<Mimes>),
    Choose(Kind, String),
}

#[derive(Default)]
pub struct Defaults {
    openers: Openers,
    mimes: Arc<Mimes>,
    is_loaded: bool,
    saving: Arc<Mutex<()>>,
}

impl Kind {
    pub const ALL: [Self; 9] = [
        Self::Web,
        Self::Mail,
        Self::Text,
        Self::Pictures,
        Self::Films,
        Self::Music,
        Self::Pdf,
        Self::Folders,
        Self::Archives,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Web => words::defaults_web(),
            Self::Mail => words::defaults_mail(),
            Self::Text => words::defaults_text(),
            Self::Pictures => words::defaults_pictures(),
            Self::Films => words::defaults_films(),
            Self::Music => words::defaults_music(),
            Self::Pdf => words::defaults_pdf(),
            Self::Folders => words::defaults_folders(),
            Self::Archives => words::defaults_archives(),
        }
    }

    pub const fn sought(self) -> &'static [&'static str] {
        match self {
            Self::Web => &WEB_SOUGHT,
            Self::Mail => &MAIL,
            Self::Text => &TEXT,
            Self::Pictures => &PICTURES,
            Self::Films => &FILMS,
            Self::Music => &MUSIC,
            Self::Pdf => &PDF,
            Self::Folders => &FOLDERS,
            Self::Archives => &ARCHIVES,
        }
    }

    pub const fn written(self) -> &'static [&'static str] {
        match self {
            Self::Web => &WEB_WRITTEN,
            _ => self.sought(),
        }
    }
}

impl Defaults {
    pub fn look(&self, post: &Post<Message>) {
        let post = post.clone();

        thread::spawn(move || {
            post.send(Message::Defaults(Asked::Loaded(
                Arc::new(Openers::load()),
                Arc::new(Mimes::load()),
            )));
        });
    }

    pub fn take(&mut self, asked: Asked, desk: &mut Desk<Message>) {
        match asked {
            Asked::Loaded(openers, mimes) => {
                self.openers = Arc::unwrap_or_clone(openers);
                self.mimes = mimes;
                self.is_loaded = true;
            }

            Asked::Choose(kind, id) => {
                self.openers.remember_usual(kind.written(), &id);

                let saving = Arc::clone(&self.saving);
                let mut openers = self.openers.clone();
                let post = desk.post();

                thread::spawn(move || {
                    let _guard = saving.lock();

                    if let Err(error) = openers.make_usual_for(kind.written(), &id) {
                        post.send(Message::Failed(words::not_saved(error)));
                        post.send(Message::Defaults(Asked::Loaded(
                            Arc::new(Openers::load()),
                            Arc::new(Mimes::load()),
                        )));
                    }
                });
            }
        }
    }

    fn openers_of(&self, kind: Kind) -> Vec<&Program> {
        self.openers.of_any(kind.sought(), &self.mimes)
    }
}

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    let rows = Kind::ALL
        .into_iter()
        .map(|kind| row_of(kind, &app.defaults, &app.faces))
        .collect();

    sheet.group("", rows);
}

fn row_of(kind: Kind, defaults: &Defaults, faces: &Faces) -> Row {
    let name = kind.name();

    if !defaults.is_loaded {
        return Row::of(
            name,
            "",
            Element::setting(name, "", Setting::Told(String::new()), None),
        );
    }

    let found = defaults.openers_of(kind);
    let Some(first) = found.first() else {
        return Row::of(
            name,
            "",
            Element::setting(name, "", Setting::Told(common::none().to_owned()), None),
        );
    };
    let chosen_name = first.name.clone();
    let all = found
        .iter()
        .map(|program| Offer {
            text: program.name.clone(),
            picture: faces.of(Some(program)),
            means: Message::Defaults(Asked::Choose(kind, program.id.clone())),
        })
        .collect();

    Row::of(
        name,
        &chosen_name,
        Element::setting(
            name,
            "",
            Setting::Offers(Offers {
                all,
                chosen: Some(0),
                unless_chosen: String::new(),
            }),
            None,
        ),
    )
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process, sync::Arc, thread};

    use vde_config::Settings;
    use vde_programs::{Mimes, Openers};

    use super::{Defaults, Kind, fill};
    use crate::{SettingsApp, sheet::Body};

    #[test]
    fn every_kind_is_a_row_that_search_finds_and_web_sets_all_three_types() {
        let mut sheet = crate::sheet::Sheet::of(&Settings::default());

        fill(&mut sheet, &SettingsApp::default());

        let rows = match &sheet.groups[0].body {
            Body::Rows(rows) => rows,
            Body::Free(_) => panic!("default programs must be searchable rows"),
        };

        assert_eq!(rows.len(), Kind::ALL.len());

        for word in [
            "web", "mail", "text", "pictures", "films", "music", "pdf", "folders", "archives",
        ] {
            let sought = [word.to_owned()];

            assert!(
                rows.iter().any(|row| row.is_about(&sought)),
                "missing row for {word}"
            );
        }

        assert_eq!(
            Kind::Web.written(),
            [
                "x-scheme-handler/http",
                "x-scheme-handler/https",
                "text/html",
            ]
        );
    }

    #[test]
    fn choosing_a_web_browser_updates_only_its_entries_in_the_persons_list() {
        let folder = env::temp_dir().join(format!(
            "vde-settings-defaults-{}-{:?}",
            process::id(),
            thread::current().id()
        ));
        let path = folder.join("mimeapps.list");
        let before = "[Default Applications]\napplication/pdf=reader.desktop;\n";

        fs::create_dir_all(&folder).unwrap();
        fs::write(&path, before).unwrap();

        let mut openers = Openers::with(Vec::new(), std::slice::from_ref(&path));

        openers
            .make_usual_in(&path, Kind::Web.written(), "browser")
            .unwrap();

        let after = fs::read_to_string(&path).unwrap();

        assert!(after.contains("application/pdf=reader.desktop;\n"));
        assert!(after.contains("x-scheme-handler/http=browser.desktop;\n"));
        assert!(after.contains("x-scheme-handler/https=browser.desktop;\n"));
        assert!(after.contains("text/html=browser.desktop;\n"));

        let defaults = Defaults {
            openers,
            mimes: Arc::new(Mimes::default()),
            is_loaded: true,
            ..Defaults::default()
        };

        assert!(defaults.openers_of(Kind::Web).is_empty());

        fs::remove_dir_all(&folder).unwrap();
    }
}
