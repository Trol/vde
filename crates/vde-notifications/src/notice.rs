use std::time::Duration;

use vde_core::Picture;

const LONGEST_SUMMARY: usize = 160;
const LONGEST_BODY: usize = 480;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share(u8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    pub id: u32,
    pub program: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<Action>,
    pub urgency: Urgency,
    pub stays_after_an_action: bool,
    pub edition: u64,
    pub picture: Option<Picture>,
    pub came: u64,
    pub is_passing: bool,
    pub share: Option<Share>,
    pub icon: String,
}

impl Share {
    pub fn of(percent: i32) -> Self {
        Self(percent.clamp(0, 100) as u8)
    }

    pub fn part(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    pub fn told(self) -> String {
        format!("{}%", self.0)
    }
}

impl Urgency {
    pub const fn of(level: u8) -> Self {
        match level {
            0 => Self::Low,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }

    pub fn lasts(self, asked: i32, usual: Option<Duration>) -> Option<Duration> {
        match (u64::try_from(asked), self) {
            (Ok(0), _) | (Err(_), Self::Critical) => None,
            (Ok(asked), _) => Some(Duration::from_millis(asked)),
            (Err(_), Self::Low) => usual.map(|usual| usual / 2),
            (Err(_), Self::Normal) => usual,
        }
    }
}

impl Notice {
    pub fn new(program: &str, summary: &str, body: &str, actions: &[String]) -> Self {
        Self {
            program: program.trim().to_owned(),
            summary: shortened(summary.trim(), LONGEST_SUMMARY),
            body: shortened(plain(body).trim(), LONGEST_BODY),
            actions: actions
                .as_chunks()
                .0
                .iter()
                .map(|[key, name]| Action {
                    key: key.clone(),
                    name: if name.trim().is_empty() {
                        "Open".to_owned()
                    } else {
                        name.trim().to_owned()
                    },
                })
                .collect(),
            ..Self::default()
        }
    }
}

fn shortened(text: &str, longest: usize) -> String {
    match text.char_indices().nth(longest) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

fn plain(body: &str) -> String {
    const ENTITIES: [(&str, &str); 5] = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ];

    let mut text = String::with_capacity(body.len());
    let mut left = body;

    while let Some(start) = left.find('<') {
        let (before, tag) = left.split_at(start);

        text.push_str(before);
        left = if let Some(end) = length_of_a_tag(tag) {
            &tag[end..]
        } else {
            text.push('<');
            &tag[1..]
        };
    }

    text.push_str(left);

    ENTITIES
        .into_iter()
        .fold(text, |text, (entity, letter)| text.replace(entity, letter))
}

fn length_of_a_tag(text: &str) -> Option<usize> {
    const TAGS: [&str; 5] = ["b", "i", "u", "a", "img"];

    let end = text.find('>')?;
    let inner = text[1..end].trim_start_matches('/').trim_end_matches('/');
    let name = inner.split(char::is_whitespace).next()?;

    TAGS.contains(&name.to_lowercase().as_str())
        .then_some(end + 1)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Notice, Urgency, plain};

    #[test]
    fn a_body_loses_its_markup_and_keeps_its_words() {
        for (body, words) in [
            ("<b>Two</b> new <i>mails</i>", "Two new mails"),
            (r#"see <a href="x">this</a><img src="y"/>"#, "see this"),
            ("1 &lt; 2 &amp;&amp; 3 > 2", "1 < 2 && 3 > 2"),
            ("a < b and <none> <", "a < b and <none> <"),
            ("&amp;lt;", "&lt;"),
        ] {
            assert_eq!(plain(body), words, "{body}");
        }
    }

    #[test]
    fn what_is_too_long_is_cut_between_letters() {
        let notice = Notice::new("", &"ä".repeat(500), &"b ".repeat(5000), &[]);

        assert_eq!(notice.summary.chars().count(), 161);
        assert!(notice.summary.ends_with('…'));
        assert!(notice.body.chars().count() <= 481);
    }

    #[test]
    fn actions_come_in_pairs_and_one_without_a_name_opens() {
        let said = ["default", "", "reply", "Reply", "left over"].map(str::to_owned);
        let notice = Notice::new("", "", "", &said);
        let named: Vec<(&str, &str)> = notice
            .actions
            .iter()
            .map(|action| (action.key.as_str(), action.name.as_str()))
            .collect();

        assert_eq!(named, [("default", "Open"), ("reply", "Reply")]);
    }

    #[test]
    fn a_notice_lasts_as_long_as_it_is_asked_to_and_a_critical_one_until_it_is_seen() {
        const USUAL: Option<Duration> = Some(Duration::from_secs(7));

        assert_eq!(
            Urgency::Normal.lasts(1500, USUAL),
            Some(Duration::from_millis(1500))
        );
        assert_eq!(Urgency::Normal.lasts(0, USUAL), None);
        assert_eq!(Urgency::Critical.lasts(-1, USUAL), None);
        assert!(Urgency::Low.lasts(-1, USUAL) < Urgency::Normal.lasts(-1, USUAL));
        assert_eq!(Urgency::of(9), Urgency::Normal);
    }
}
