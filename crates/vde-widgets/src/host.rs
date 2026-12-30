use vde_theme::Hue;

const LONGEST: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub whole: String,
    pub colour: Hue,
    pub is_production: bool,
}

impl Host {
    pub fn of(name: &str, whole: &str) -> Option<Self> {
        let clean = |text: &str| -> String {
            text.chars()
                .filter(|letter| !letter.is_control())
                .take(LONGEST)
                .collect::<String>()
                .trim()
                .to_owned()
        };
        let name = clean(name);

        let host = Self {
            colour: Hue::of_a_name(&name),
            name,
            whole: clean(whole),
            is_production: false,
        };

        (!host.name.is_empty()).then_some(host)
    }

    pub fn ruled_by(self, colour: Hue, is_production: bool) -> Self {
        Self {
            colour,
            is_production,
            ..self
        }
    }

    pub fn can_be_ruled(&self) -> bool {
        self.name
            .chars()
            .all(|letter| letter.is_alphanumeric() || "-_.:@".contains(letter))
    }

    pub fn is_called(&self, name: &str) -> bool {
        let ours = self.name.to_lowercase();
        let theirs = name.to_lowercase();
        let is_short_for = |short: &str, long: &str| {
            long.strip_prefix(short)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };

        !theirs.is_empty() && (is_short_for(&ours, &theirs) || is_short_for(&theirs, &ours))
    }
}

#[cfg(test)]
mod tests {
    use super::Host;

    #[test]
    fn a_host_is_known_by_its_short_name_and_its_long_one() {
        let host = Host::of("box", "me@box").unwrap();

        assert!(host.is_called("Box"));
        assert!(host.is_called("box.example.org"));
        assert!(!host.is_called("boxer"));
        assert!(!host.is_called(""));
        assert_eq!(Host::of("\n", "me@"), None);
    }
}
