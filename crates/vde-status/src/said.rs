use std::collections::HashMap;

use zbus::OwnedVariant;

pub type Said = HashMap<String, OwnedVariant>;

pub fn taken<T: TryFrom<OwnedVariant>>(said: &Said, key: &str) -> Option<T> {
    T::try_from(said.get(key)?.clone()).ok()
}
