use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

pub const FLATPAK: &str = "flatpak:";
pub const APP_IMAGE: &str = "appimage:";
pub const SCRIPT: &str = "script:";

pub fn of_a_process(process: u32) -> Option<String> {
    let sandbox = fs::read_to_string(format!("/proc/{process}/root/.flatpak-info"))
        .ok()
        .and_then(|about| flatpak_in(&about));

    sandbox.or_else(|| {
        let program = fs::read_link(format!("/proc/{process}/exe")).ok()?;

        if is_an_interpreter(&program) {
            let words = fs::read(format!("/proc/{process}/cmdline")).ok()?;
            let folder = fs::read_link(format!("/proc/{process}/cwd")).ok()?;

            script_in(&String::from_utf8_lossy(&words), &folder)
        } else {
            Some(named(&program))
        }
    })
}

pub fn is_the_portal(process: u32) -> bool {
    const ROOT: u32 = 0;
    const NAMES: [&str; 2] = ["xdg-desktop-portal", ".xdg-desktop-portal-wrapped"];

    let at = PathBuf::from(format!("/proc/{process}/exe"));
    let is_named_so = fs::read_link(&at).is_ok_and(|program| {
        let program = named(&program);

        NAMES.contains(&program.rsplit('/').next().unwrap_or_default())
    });

    is_named_so && fs::metadata(&at).is_ok_and(|program| program.uid() == ROOT)
}

fn flatpak_in(about: &str) -> Option<String> {
    about
        .lines()
        .skip_while(|line| line.trim() != "[Application]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix("name="))
        .map(|name| format!("{FLATPAK}{}", name.trim()))
}

fn named(program: &Path) -> String {
    const IS_GONE: &str = " (deleted)";
    const MOUNTED: &str = "/tmp/.mount_";
    const BY_CHANCE: usize = 6;

    let program = program.to_string_lossy();
    let program = program.strip_suffix(IS_GONE).unwrap_or(&program);
    let app_image = program
        .strip_prefix(MOUNTED)
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(folder, within)| {
            let kept = folder.len().checked_sub(BY_CHANCE)?;

            Some(format!("{APP_IMAGE}{}/{within}", folder.get(..kept)?))
        });

    app_image.unwrap_or_else(|| program.to_owned())
}

fn is_an_interpreter(program: &Path) -> bool {
    const INTERPRETERS: [&str; 24] = [
        "bash",
        "bun",
        "dash",
        "deno",
        "fish",
        "gjs",
        "gjs-console",
        "guile",
        "java",
        "ksh",
        "lua",
        "luajit",
        "mksh",
        "mono-sgen",
        "node",
        "nu",
        "perl",
        "php",
        "pypy",
        "python",
        "ruby",
        "sh",
        "tclsh",
        "zsh",
    ];

    let name = named(program);
    let name = name.rsplit('/').next().unwrap_or_default();
    let name = name
        .trim_end_matches(|letter: char| letter.is_ascii_digit() || matches!(letter, '.' | '-'));

    INTERPRETERS.contains(&name)
}

fn script_in(words: &str, folder: &Path) -> Option<String> {
    const TAKE_THE_NEXT: [&str; 9] = [
        "-I",
        "-W",
        "-X",
        "-classpath",
        "-cp",
        "-r",
        "--import",
        "--module-path",
        "--require",
    ];
    const HAVE_NO_FILE: [&str; 10] = [
        "-C", "-E", "-c", "-e", "-ec", "-lc", "-m", "-p", "--eval", "--print",
    ];

    let mut words = words.split('\0').skip(1).filter(|word| !word.is_empty());

    while let Some(word) = words.next() {
        if HAVE_NO_FILE.contains(&word) {
            return None;
        }

        if TAKE_THE_NEXT.contains(&word) {
            words.next();
        } else if !word.starts_with('-') {
            return Some(format!("{SCRIPT}{}", whole(&folder.join(word)).display()));
        }
    }

    None
}

fn whole(path: &Path) -> PathBuf {
    let mut whole = PathBuf::new();

    for part in path.components() {
        match part {
            Component::CurDir => {}

            Component::ParentDir => {
                whole.pop();
            }

            _ => whole.push(part),
        }
    }

    whole
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{flatpak_in, is_an_interpreter, is_the_portal, named, of_a_process, script_in};

    #[test]
    fn a_program_keeps_its_name_when_it_is_updated_or_mounted_elsewhere() {
        for (path, name) in [
            ("/usr/lib/firefox/firefox", "/usr/lib/firefox/firefox"),
            ("/usr/bin/git (deleted)", "/usr/bin/git"),
            (
                "/tmp/.mount_CursorAb12Cd/usr/bin/cursor",
                "appimage:Cursor/usr/bin/cursor",
            ),
            ("/tmp/.mount_x/y", "/tmp/.mount_x/y"),
        ] {
            assert_eq!(named(Path::new(path)), name);
        }
    }

    #[test]
    fn a_flatpak_is_known_by_its_name_and_not_by_a_line_elsewhere() {
        let about =
            "[Context]\nname=no\n[Application]\nname=org.gnome.Geary\n[Instance]\nname=no\n";

        assert_eq!(
            flatpak_in(about).as_deref(),
            Some("flatpak:org.gnome.Geary")
        );
        assert_eq!(flatpak_in("[Instance]\nname=no\n"), None);
    }

    #[test]
    fn this_program_is_known_by_where_it_lies() {
        let own = std::env::current_exe().unwrap();

        assert_eq!(of_a_process(std::process::id()).as_deref(), own.to_str());
        assert_eq!(of_a_process(u32::MAX), None);
    }

    #[test]
    fn a_program_that_only_calls_itself_the_portal_is_not_it() {
        let folder = std::env::temp_dir().join(format!("vde-portal-{}", std::process::id()));
        let pretends = folder.join("xdg-desktop-portal");

        std::fs::create_dir_all(&folder).unwrap();
        std::fs::copy("/usr/bin/sleep", &pretends).unwrap();

        let mut child = std::process::Command::new(&pretends)
            .arg("30")
            .spawn()
            .unwrap();

        let is_believed = is_the_portal(child.id());

        child.kill().unwrap();
        child.wait().unwrap();
        std::fs::remove_dir_all(folder).unwrap();

        assert!(!is_believed);
        assert!(!is_the_portal(std::process::id()));
    }

    #[test]
    fn what_runs_scripts_is_known_whatever_its_version() {
        for program in [
            "/usr/bin/python3.14",
            "/usr/bin/bash",
            "/usr/bin/perl5.42.0",
            "/usr/bin/node-24",
            "/usr/bin/python3 (deleted)",
        ] {
            assert!(is_an_interpreter(Path::new(program)), "{program}");
        }

        for program in ["/usr/bin/waybar", "/usr/bin/pythonista", "/opt/python/tool"] {
            assert!(!is_an_interpreter(Path::new(program)), "{program}");
        }
    }

    #[test]
    fn a_script_is_told_apart_from_what_runs_it_or_not_known_at_all() {
        for (words, name) in [
            ("python3\0/usr/bin/tool\0--fast\0", Some("/usr/bin/tool")),
            (
                "python3\0-u\0-W\0ignore\0./bin/../tool.py\0",
                Some("/home/tool.py"),
            ),
            ("java\0-cp\0a.jar\0-jar\0b.jar\0", Some("/home/b.jar")),
            ("python3\0-c\0import tool\0", None),
            ("python3\0-m\0tool\0", None),
            ("bash\0", None),
        ] {
            assert_eq!(
                script_in(words, Path::new("/home")),
                name.map(|name| format!("script:{name}")),
                "{words:?}"
            );
        }
    }
}
