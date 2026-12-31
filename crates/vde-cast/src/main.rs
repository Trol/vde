mod error;
mod film;
mod looks;
mod negotiation;
mod sheets;

use std::{env, process::ExitCode};

use vde_wayland::ToCast;

use crate::{
    error::{Error, Result},
    film::Film,
};

fn main() -> ExitCode {
    vde_core::outcome("vde-cast", done())
}

fn done() -> Result<()> {
    let (what, has_the_pointer) = asked(env::args().skip(1)).ok_or(Error::NotAsked)?;

    Film::of(&what, has_the_pointer)?.runs()
}

fn asked(mut said: impl Iterator<Item = String>) -> Option<(ToCast, bool)> {
    let what = match (said.next()?.as_str(), said.next()?) {
        ("screen", name) => ToCast::Screen(name),
        ("window", identifier) => ToCast::Window(identifier),
        _ => return None,
    };

    Some((what, said.any(|word| word == "--pointer")))
}

#[cfg(test)]
mod tests {
    use vde_wayland::ToCast;

    use super::asked;

    #[test]
    fn what_is_cast_is_named_and_the_pointer_is_in_it_only_when_asked_for() {
        let of = |said: &str| asked(said.split(' ').map(str::to_owned));

        assert_eq!(
            of("screen DP-1"),
            Some((ToCast::Screen("DP-1".to_owned()), false))
        );
        assert_eq!(
            of("window vde-3-7 --pointer"),
            Some((ToCast::Window("vde-3-7".to_owned()), true))
        );
        assert_eq!(of("screen"), None);
        assert_eq!(of("everything DP-1"), None);
    }
}
