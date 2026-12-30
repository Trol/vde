mod board;
mod cover;
mod editor;
mod error;
mod kept;
mod marks;
mod part;

use std::{
    env,
    ffi::{OsStr, OsString},
    io::{self, Read},
    os::unix::ffi::OsStrExt,
    path::{self, PathBuf},
    process::{Command, ExitCode},
    sync::{Arc, mpsc::channel},
    thread,
};

use vde_core::{Picture, Pixels, address_of};
use vde_toolkit::{
    reached, run_on_each_screen,
    wayland::{SeenWindow, Taken, ToCast, picture_of},
};

use crate::{
    cover::{Cover, Picked, Wanted},
    error::{Error, Result},
    part::{Share, cut, windows_on},
};

const KEEP: &str = "keep";
const HOLD: &str = "hold";
const EDIT: &str = "edit";
const TELL: &str = "--tell";
const SEES: &str = "--sees";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wish {
    Choose(Wanted),
    TheScreen,
    TheWindow,
}

#[derive(Debug)]
struct Asked {
    wish: Wish,
    is_told: bool,
    window: Option<String>,
    seen: Vec<SeenWindow>,
}

struct Shown {
    taken: Taken,
    picture: Picture,
    windows: Vec<(Share, bool)>,
}

impl Asked {
    fn by(arguments: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut asked = Self {
            wish: Wish::Choose(Wanted::APart),
            is_told: false,
            window: None,
            seen: Vec::new(),
        };

        while let Some(said) = arguments.next() {
            match said.as_str() {
                "part" => asked.wish = Wish::Choose(Wanted::APart),
                "colour" => asked.wish = Wish::Choose(Wanted::AColour),
                "screen" => asked.wish = Wish::TheScreen,
                "window" => asked.wish = Wish::TheWindow,
                "of" => asked.window = Some(arguments.next().ok_or(Error::NothingChosen)?),
                TELL => asked.is_told = true,
                SEES => asked
                    .seen
                    .extend(arguments.next().and_then(|seen| seen.parse().ok())),
                _ => return Err(Error::UnknownWish { said }),
            }
        }

        Ok(asked)
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-shot", done())
}

fn done() -> Result<()> {
    let mut arguments = env::args_os().skip(1).peekable();

    if arguments.next_if(|said| said == KEEP).is_some() {
        let path = arguments.next().ok_or(Error::NothingChosen)?;

        return kept::offer(&PathBuf::from(path));
    }

    if arguments.next_if(|said| said == HOLD).is_some() {
        return kept::hold();
    }

    if arguments.next_if(|said| said == EDIT).is_some() {
        let said = arguments.next().ok_or(Error::NoFileNamed)?;

        return editor::run(path_said(said));
    }

    if let Some(said) = arguments.next_if(|said| is_a_file(said)) {
        return editor::run(path_said(said));
    }

    let asked = Asked::by(arguments.map(|said| said.to_string_lossy().into_owned()))?;

    if let Some(identifier) = asked.window {
        let pixels = picture_of(&ToCast::Window(identifier))?.ok_or(Error::NothingTaken)?;

        return keep(&pixels, asked.is_told);
    }

    let shown: Vec<Shown> = reached()?
        .pictures_of_the_screens()?
        .into_iter()
        .map(|taken| Shown {
            windows: windows_on(&taken, &asked.seen),
            picture: taken.pixels.clone().into(),
            taken,
        })
        .collect();

    if shown.is_empty() {
        return Err(Error::NothingTaken);
    }

    let picked = match asked.wish {
        Wish::Choose(wanted) => chosen(&shown, wanted)?,
        Wish::TheScreen | Wish::TheWindow => at_once(&shown, asked.wish),
    };

    match picked {
        Picked::Nothing => Ok(()),

        Picked::Colour(colour) => {
            let [red, green, blue] = colour.map(|part| f64::from(part) / f64::from(u8::MAX));

            println!("{red} {green} {blue}");
            Ok(())
        }

        Picked::Part { screen, share } => {
            let pixels = &shown[screen].taken.pixels;
            let part = share.of(pixels.size);

            keep(&cut(pixels, part), asked.is_told)
        }
    }
}

fn is_a_file(said: &OsStr) -> bool {
    [b"/".as_slice(), b"file:"]
        .iter()
        .any(|start| said.as_bytes().starts_with(start))
}

fn path_said(said: OsString) -> PathBuf {
    let path = said
        .to_str()
        .and_then(vde_core::path_of)
        .unwrap_or_else(|| PathBuf::from(&said));

    path::absolute(&path).unwrap_or(path)
}

fn keep(pixels: &Pixels, is_told: bool) -> Result<()> {
    if pixels.bytes.is_empty() {
        return Err(Error::NothingChosen);
    }

    if is_told {
        println!("{}", address_of(&kept::for_a_program(pixels)?));
        return Ok(());
    }

    let path = kept::for_the_person(pixels)?;
    let not_kept = |source| Error::NotKept {
        path: path.clone(),
        source,
    };

    let mut keeper = Command::new(env::current_exe().map_err(not_kept)?);

    keeper.arg(KEEP).arg(&path);
    once_it_is_in(keeper).map_err(not_kept)
}

fn once_it_is_in(mut keeper: Command) -> io::Result<()> {
    let (mut heard, told) = io::pipe()?;

    keeper.stdin(told).spawn()?;
    drop(keeper);

    let _ = heard.read_exact(&mut [0; 1]);
    Ok(())
}

fn at_once(shown: &[Shown], wish: Wish) -> Picked {
    let active = shown.iter().enumerate().find_map(|(screen, shown)| {
        shown
            .windows
            .iter()
            .find(|(_, is_active)| *is_active)
            .map(|(share, _)| (screen, *share))
    });

    match (active, wish) {
        (Some((screen, share)), Wish::TheWindow) => Picked::Part { screen, share },
        (active, _) => Picked::Part {
            screen: active.map_or(0, |(screen, _)| screen),
            share: Share::WHOLE,
        },
    }
}

fn chosen(shown: &[Shown], wanted: Wanted) -> Result<Picked> {
    let (says, said) = channel();
    let covers: Arc<Vec<_>> = Arc::new(
        shown
            .iter()
            .enumerate()
            .map(|(place, shown)| {
                let windows: Vec<Share> = shown.windows.iter().map(|(share, _)| *share).collect();

                (shown.taken.screen, place, shown.picture.clone(), windows)
            })
            .collect(),
    );
    let (failed, fails) = channel();

    thread::spawn(move || {
        let done = run_on_each_screen(move |screen| {
            let (_, place, picture, windows) = covers
                .iter()
                .find(|(known, ..)| *known == screen)
                .unwrap_or(&covers[0]);

            Cover::over(
                (*place, picture.clone()),
                windows.clone(),
                wanted,
                says.clone(),
            )
        });

        if let Err(error) = done {
            let _ = failed.send(error);
        }
    });

    match said.recv() {
        Ok(picked) => Ok(picked),
        Err(_) => fails
            .recv()
            .map_or(Ok(Picked::Nothing), |error| Err(error.into())),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        process::{self, Command},
    };

    use vde_core::Rect;
    use vde_toolkit::wayland::SeenWindow;

    use super::{Asked, Error, SEES, TELL, Wish, once_it_is_in};
    use crate::cover::Wanted;

    #[test]
    fn the_keeper_is_waited_for_until_it_says_that_it_is_in() {
        let told = env::temp_dir().join(format!("vde-keeper-{}", process::id()));
        let script = format!(
            "sleep 0.2; : > '{}'; echo >&0; exec sleep 1 >/dev/null 2>&1",
            told.display()
        );
        let mut keeper = Command::new("sh");

        keeper.args(["-c", &script]);
        once_it_is_in(keeper).unwrap();

        assert!(told.exists());

        fs::remove_file(told).unwrap();
    }

    #[test]
    fn a_keeper_that_ends_without_a_word_is_not_waited_for() {
        once_it_is_in(Command::new("true")).unwrap();
    }

    #[test]
    fn what_is_asked_for_is_read_from_the_command() {
        let window = SeenWindow {
            screen: "DP 1".to_owned(),
            area: Rect::new(1, 2, 3, 4),
            is_active: true,
        };
        let asked = |said: &[&str]| Asked::by(said.iter().map(|said| (*said).to_owned()));

        assert_eq!(asked(&[]).unwrap().wish, Wish::Choose(Wanted::APart));

        let told = asked(&["window", TELL, SEES, &window.to_string()]).unwrap();

        assert!(told.is_told);
        assert_eq!(told.wish, Wish::TheWindow);
        assert_eq!(told.seen, [window]);
        assert!(matches!(asked(&["moon"]), Err(Error::UnknownWish { .. })));
    }
}
