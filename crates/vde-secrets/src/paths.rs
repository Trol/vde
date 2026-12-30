use vde_vault::{Id, Place};
use zbus::{ObjectPath, OwnedObjectPath};

pub const SERVICE: &str = "/org/freedesktop/secrets";
pub const COLLECTIONS: &str = "/org/freedesktop/secrets/collection";
pub const ALIASES: &str = "/org/freedesktop/secrets/aliases";
pub const SESSIONS: &str = "/org/freedesktop/secrets/session";
pub const PROMPTS: &str = "/org/freedesktop/secrets/prompt";

pub fn nowhere() -> OwnedObjectPath {
    built("/".to_owned())
}

pub fn of_a_ring(ring: &str) -> OwnedObjectPath {
    built(format!("{COLLECTIONS}/{ring}"))
}

pub fn of(place: &Place) -> OwnedObjectPath {
    built(format!("{COLLECTIONS}/{}/{}", place.ring, place.item.0))
}

pub fn numbered(folder: &str, number: u64) -> OwnedObjectPath {
    built(format!("{folder}/{number}"))
}

pub fn ring_at(path: &str) -> Option<&str> {
    after(path, COLLECTIONS).filter(|ring| !ring.contains('/'))
}

pub fn alias_at(path: &str) -> Option<&str> {
    after(path, ALIASES).filter(|alias| !alias.contains('/'))
}

pub fn place_at(path: &str) -> Option<Place> {
    let (ring, item) = after(path, COLLECTIONS)?.split_once('/')?;

    Some(Place {
        ring: ring.to_owned(),
        item: Id(item.parse().ok()?),
    })
}

pub fn number_at(path: &str, folder: &str) -> Option<u64> {
    after(path, folder)?.parse().ok()
}

fn after<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    path.strip_prefix(folder)?.strip_prefix('/')
}

fn built(path: String) -> OwnedObjectPath {
    ObjectPath::try_from(path)
        .expect("a path of letters and digits")
        .into()
}

#[cfg(test)]
mod tests {
    use super::{PROMPTS, number_at, of, place_at, ring_at};

    #[test]
    fn a_place_is_found_again_by_its_path() {
        let path = "/org/freedesktop/secrets/collection/ring12/7";
        let place = place_at(path).unwrap();

        assert_eq!((place.ring.as_str(), place.item.0), ("ring12", 7));
        assert_eq!(of(&place).as_str(), path);
        assert_eq!(ring_at(path), None);
        assert_eq!(
            ring_at("/org/freedesktop/secrets/collection/login"),
            Some("login")
        );
        assert_eq!(
            place_at("/org/freedesktop/secrets/collection/login/x"),
            None
        );
        assert_eq!(
            number_at("/org/freedesktop/secrets/prompt/4", PROMPTS),
            Some(4)
        );
        assert_eq!(number_at("/org/freedesktop/secrets/prompt", PROMPTS), None);
    }
}
