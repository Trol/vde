use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::Read as _,
    path::{Path, PathBuf},
};

use crate::command::found;

const ASKS_FOR: &str = "--password-store";
const LIES_BESIDE_IT: &str = "chrome_100_percent.pak";

pub fn is_told_of_the_keyring(words: &mut Vec<OsString>) {
    let is_on_our_desktop = env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|desktops| desktops.split(':').any(|desktop| desktop == "VDE"));

    if is_on_our_desktop {
        tell_of_the_keyring(words);
    }
}

fn tell_of_the_keyring(words: &mut Vec<OsString>) {
    let is_told_already = words
        .iter()
        .any(|word| word.as_encoded_bytes().starts_with(ASKS_FOR.as_bytes()));
    let program = words.iter().position(|word| !is_before_a_program(word));

    if let Some(at) = program
        && !is_told_already
        && let Some(path) = words[at].to_str().and_then(found)
        && is_built_on_chromium(&path)
    {
        words.insert(
            at + 1,
            OsString::from(format!("{ASKS_FOR}=gnome-libsecret")),
        );
    }
}

fn is_before_a_program(word: &OsStr) -> bool {
    word == "env" || word == "/usr/bin/env" || word.as_encoded_bytes().contains(&b'=')
}

fn is_built_on_chromium(program: &Path) -> bool {
    const SCRIPTS_IN_A_ROW: usize = 3;

    let mut next = vec![program.to_path_buf()];

    for _ in 0..=SCRIPTS_IN_A_ROW {
        if next.iter().any(|program| lies_beside_chromium(program)) {
            return true;
        }

        next = next.iter().flat_map(|script| begun_by(script)).collect();
    }

    false
}

fn lies_beside_chromium(program: &Path) -> bool {
    let Ok(program) = fs::canonicalize(program) else {
        return false;
    };
    let around: Vec<&Path> = program.ancestors().skip(1).take(2).collect();

    let its_library = around
        .last()
        .zip(program.file_name())
        .map(|(above, name)| above.join("lib").join(name));

    around
        .into_iter()
        .chain(its_library.as_deref())
        .any(|folder| folder.join(LIES_BESIDE_IT).is_file())
}

fn begun_by(script: &Path) -> Vec<PathBuf> {
    const LONGEST: u64 = 64 * 1024;

    let mut text = Vec::new();

    let is_read = File::open(script).and_then(|script| script.take(LONGEST).read_to_end(&mut text));

    if is_read.is_err() || !text.starts_with(b"#!") {
        return Vec::new();
    }

    String::from_utf8_lossy(&text)
        .lines()
        .filter_map(|line| line.trim().strip_prefix("exec "))
        .flat_map(|line| line.split_whitespace())
        .map(|word| word.trim_matches(['"', '\'']))
        .filter(|word| word.starts_with('/') || word.starts_with("electron"))
        .filter_map(found)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{env, ffi::OsString, fs, os::unix::fs::symlink, path::PathBuf, process};

    use super::{LIES_BESIDE_IT, tell_of_the_keyring};

    const TOLD: &str = "--password-store=gnome-libsecret";

    struct Installed(PathBuf);

    impl Installed {
        fn new(name: &str) -> Self {
            let folder =
                Self(env::temp_dir().join(format!("vde-chromium-{name}-{}", process::id())));

            fs::create_dir_all(folder.0.join("opt/bin")).unwrap();
            fs::write(folder.0.join("opt").join(LIES_BESIDE_IT), "").unwrap();
            fs::write(folder.0.join("opt/browser"), "\x7fELF").unwrap();
            fs::write(folder.0.join("opt/bin/code"), "#!/bin/sh\n").unwrap();
            fs::create_dir_all(folder.0.join("usr/bin")).unwrap();
            fs::create_dir_all(folder.0.join("usr/lib/shell")).unwrap();
            fs::write(folder.0.join("usr/bin/shell"), "#!/bin/sh\n").unwrap();
            fs::write(folder.0.join("usr/lib/shell").join(LIES_BESIDE_IT), "").unwrap();
            fs::write(folder.0.join("plain"), "#!/bin/sh\nexec /bin/true\n").unwrap();
            symlink(folder.0.join("opt/browser"), folder.0.join("linked")).unwrap();
            fs::write(
                folder.0.join("script"),
                format!(
                    "#!/bin/bash\nif true; then\n  exec \"{}\" \"$@\"\nfi\n",
                    folder.path("opt/bin/code")
                ),
            )
            .unwrap();
            fs::write(
                folder.0.join("named"),
                format!("#!/bin/sh\necho {}\n", folder.path("opt/browser")),
            )
            .unwrap();
            folder
        }

        fn path(&self, name: &str) -> String {
            self.0.join(name).to_str().unwrap().to_owned()
        }
    }

    impl Drop for Installed {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn told(words: &[&str]) -> Vec<OsString> {
        let mut words = words.iter().map(OsString::from).collect();

        tell_of_the_keyring(&mut words);
        words
    }

    #[test]
    fn a_program_on_chromium_is_told_of_the_keyring_however_it_is_begun() {
        let installed = Installed::new("told");

        for name in [
            "opt/browser",
            "opt/bin/code",
            "usr/bin/shell",
            "linked",
            "script",
        ] {
            let program = installed.path(name);

            assert_eq!(told(&[&program, "--", "a"]), [&program, TOLD, "--", "a"]);
            assert_eq!(
                told(&["env", "A=1", &program]),
                ["env", "A=1", &program, TOLD]
            );
        }
    }

    #[test]
    fn others_and_those_told_something_else_are_left_as_they_are() {
        let installed = Installed::new("left");
        let browser = installed.path("opt/browser");

        for words in [
            &[installed.path("plain").as_str()][..],
            &[installed.path("named").as_str()],
            &[browser.as_str(), "--password-store=basic"],
            &["/no/such/program"],
            &["env", "A=1"],
            &[],
        ] {
            assert_eq!(told(words), words);
        }
    }
}
