mod gtk;
mod kde;

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use vde_config::Settings;
use zbus::Connection;

const THEMES: &str = "data/themes";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Written {
    colours: String,
    letters: String,
    icons: String,
    gtk: String,
}

#[derive(Debug)]
pub struct Looks {
    at: PathBuf,
    written: Option<Written>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Changed {
    Colours = 0,
    Letters = 1,
    Icons = 4,
}

impl Written {
    fn part(&self, changed: Changed) -> &str {
        match changed {
            Changed::Colours => &self.colours,
            Changed::Letters => &self.letters,
            Changed::Icons => &self.icons,
        }
    }
}

impl Looks {
    pub fn here() -> Option<Self> {
        env::var_os("VDE_LOOKS_AT").map(|at| Self {
            at: at.into(),
            written: None,
        })
    }

    pub fn follow(&mut self, settings: &Settings) -> io::Result<Vec<Changed>> {
        let now = settings.dresses_others.then(|| Written {
            colours: kde::colours(settings),
            letters: kde::letters(settings),
            icons: kde::icons(settings),
            gtk: gtk::sheet(settings),
        });

        if now == self.written {
            return Ok(Vec::new());
        }

        match &now {
            Some(now) => self.write(now, &gtk::name(settings))?,
            None => self.take_away()?,
        }

        let before = std::mem::replace(&mut self.written, now);
        let changed = [Changed::Colours, Changed::Letters, Changed::Icons]
            .into_iter()
            .filter(|changed| {
                let part = |written: &Option<Written>| {
                    written
                        .as_ref()
                        .map(|written| written.part(*changed).to_owned())
                };

                part(&before) != part(&self.written)
            })
            .collect();

        Ok(changed)
    }

    fn write(&self, now: &Written, name_for_gtk: &str) -> io::Result<()> {
        let kde = [&*now.colours, &now.letters, &now.icons].join("\n");
        let scheme =
            format!("[General]\nName={}\n\n{}", kde::NAME, now.colours).replace("[$i]", "");
        let themes = self.at.join(THEMES);

        put(&self.at.join("config/kdeglobals"), &kde)?;
        put(
            &self
                .at
                .join(format!("data/color-schemes/{}.colors", kde::NAME)),
            &scheme,
        )?;
        put(&themes.join(name_for_gtk).join("gtk-3.0/gtk.css"), &now.gtk)?;

        for theme in fs::read_dir(themes)?.flatten() {
            if theme.file_name() != name_for_gtk {
                fs::remove_dir_all(theme.path())?;
            }
        }

        Ok(())
    }

    fn take_away(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.at) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

pub fn theme_for_gtk(settings: &Settings) -> String {
    let is_ours = settings.dresses_others && env::var_os("VDE_LOOKS_AT").is_some();

    if is_ours {
        gtk::name(settings)
    } else {
        gtk::usual(settings.appearance).to_owned()
    }
}

pub async fn tell_kde(bus: &Connection, changed: &[Changed]) {
    const OF_NOTHING_MORE: i32 = 0;
    const EVERY_GROUP: i32 = 0;

    for change in changed {
        let _ = bus
            .emit_signal(
                None::<&str>,
                "/KGlobalSettings",
                "org.kde.KGlobalSettings",
                "notifyChange",
                &(*change as i32, OF_NOTHING_MORE),
            )
            .await;
    }

    if changed.contains(&Changed::Icons) {
        let _ = bus
            .emit_signal(
                None::<&str>,
                "/KIconLoader",
                "org.kde.KIconLoader",
                "iconChanged",
                &(EVERY_GROUP,),
            )
            .await;
    }
}

fn put(path: &Path, text: &str) -> io::Result<()> {
    let beside = path.with_added_extension("new");

    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }

    fs::write(&beside, text)?;
    fs::rename(beside, path)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use vde_config::Settings;
    use vde_theme::Appearance;

    use super::{Changed, Looks, gtk};

    #[test]
    fn programs_of_others_are_given_our_colours_until_they_are_not_wanted() {
        let at = env::temp_dir().join(format!("vde-looks-{}", process::id()));
        let mut looks = Looks {
            at: at.clone(),
            written: None,
        };
        let mut settings = Settings::default();
        let kde = at.join("config/kdeglobals");

        assert_eq!(
            looks.follow(&settings).unwrap(),
            [Changed::Colours, Changed::Letters, Changed::Icons]
        );
        assert_eq!(looks.follow(&settings).unwrap(), []);

        let dark = fs::read_to_string(&kde).unwrap();

        settings.appearance = Appearance::Light;

        assert_eq!(
            looks.follow(&settings).unwrap(),
            [Changed::Colours, Changed::Icons]
        );
        assert_ne!(fs::read_to_string(&kde).unwrap(), dark);

        let themes: Vec<_> = fs::read_dir(at.join("data/themes"))
            .unwrap()
            .map(|theme| theme.unwrap().file_name().into_string().unwrap())
            .collect();

        assert_eq!(themes, [gtk::name(&settings)]);

        settings.dresses_others = false;
        looks.follow(&settings).unwrap();

        assert!(!at.exists());
    }
}
