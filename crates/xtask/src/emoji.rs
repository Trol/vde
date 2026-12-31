use std::{
    collections::{BTreeSet, HashMap},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use unicode_normalization::UnicodeNormalization;
use vde_emoji::{Group, Tone, Tones, filled, folded, words_of};
use vde_words::Language;
use vde_words_build::{Catalogue, catalogues_in};
use xtask::{Error, Result};

const HEADING: char = '\t';
const SHOWN_AS_A_PICTURE: char = '\u{fe0f}';

#[derive(Clone, Debug, PartialEq, Eq)]
struct Listed {
    text: String,
    group: Group,
    base: Option<char>,
    second: String,
    third: String,
}

struct Toned {
    text: String,
    tones: Tones,
}

#[derive(Default)]
struct Annotated {
    names: HashMap<String, String>,
    words: HashMap<String, String>,
}

struct Told {
    cldr: Annotated,
    own: Catalogue,
}

#[derive(Debug, PartialEq, Eq)]
struct Written {
    text: String,
    unnamed: Vec<String>,
}

pub fn made(folder: Option<&str>) -> Result<()> {
    let folder = folder.ok_or_else(|| Error::NothingSaid {
        word: "emoji".to_owned(),
    })?;
    let from = Path::new(folder);
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let crated = workspace.join("crates/vde-emoji");
    let to = crated.join("assets/unicode");

    let mut listed = emoji_in(&read(&from.join("emoji-test.txt"))?)?;

    listed.extend(symbols());
    listed.extend(letters());

    let own = catalogues_in(&crated.join("lang")).map_err(unsaid)?;
    let english = told_in(from, &own, Language::English)?;

    write(&to.join("items.txt"), &items_written(&listed))?;

    for language in Language::ALL {
        let told = told_in(from, &own, language)?;
        let written = named(&listed, &told, &english)?;

        write(&to.join(format!("{}.txt", language.code())), &written.text)?;

        println!(
            "{}: {} items, {} named in English for want of a name",
            language.code(),
            listed.len(),
            written.unnamed.len()
        );

        for text in written.unnamed {
            println!("  {text}");
        }
    }

    write(&to.join("LICENSE"), &read(&from.join("license.txt"))?)
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })
}

fn write(path: &PathBuf, text: &str) -> Result<()> {
    fs::write(path, text).map_err(|source| Error::Write {
        path: path.clone(),
        source,
    })
}

fn unsaid(source: vde_words_build::Error) -> Error {
    Error::Words {
        source: Box::new(source),
    }
}

fn told_in(from: &Path, own: &[(String, Catalogue)], language: Language) -> Result<Told> {
    let mut cldr = Annotated::default();

    for kind in ["annotations", "annotationsDerived"] {
        let path = from.join(kind).join(format!("{}.xml", language.code()));

        cldr.read(&read(&path)?);
    }

    let own = own
        .iter()
        .find(|(code, _)| code == language.code())
        .map(|(_, catalogue)| catalogue.clone())
        .unwrap_or_default();

    Ok(Told { cldr, own })
}

impl Annotated {
    fn read(&mut self, xml: &str) {
        for line in xml.lines() {
            let annotation = line
                .trim()
                .strip_prefix("<annotation cp=\"")
                .and_then(|rest| rest.split_once('"'))
                .and_then(|(cp, rest)| {
                    let (attributes, rest) = rest.split_once('>')?;
                    let (said, _) = rest.split_once("</annotation>")?;

                    Some((unescaped(cp), attributes, unescaped(said)))
                });
            let Some((cp, attributes, said)) = annotation else {
                continue;
            };
            let into = if attributes.contains("type=\"tts\"") {
                &mut self.names
            } else {
                &mut self.words
            };

            into.entry(cp).or_insert(said);
        }
    }
}

fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn emoji_in(test: &str) -> Result<Vec<Listed>> {
    const GROUPS: [(&str, Group); 9] = [
        ("Smileys & Emotion", Group::Smileys),
        ("People & Body", Group::People),
        ("Animals & Nature", Group::Animals),
        ("Food & Drink", Group::Food),
        ("Travel & Places", Group::Travel),
        ("Activities", Group::Activities),
        ("Objects", Group::Objects),
        ("Symbols", Group::Symbols),
        ("Flags", Group::Flags),
    ];

    let mut group = None;
    let mut listed: Vec<Listed> = Vec::new();
    let mut plain: HashMap<String, usize> = HashMap::new();
    let mut toned: Vec<(usize, Vec<Toned>)> = Vec::new();

    for (line, number) in test.lines().zip(1..) {
        if let Some(named) = line.strip_prefix("# group: ") {
            group = GROUPS
                .iter()
                .find(|(name, _)| *name == named)
                .map(|(_, group)| *group);
            continue;
        }

        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }

        let unread = || Error::EmojiLine { line: number };
        let (points, rest) = line.split_once(';').ok_or_else(unread)?;

        let (status, comment) = rest.split_once('#').ok_or_else(unread)?;

        if status.trim() != "fully-qualified" {
            continue;
        }

        let text = points
            .split_whitespace()
            .map(|point| u32::from_str_radix(point, 16).ok().and_then(char::from_u32))
            .collect::<Option<String>>()
            .ok_or_else(unread)?;
        let name = comment
            .trim()
            .splitn(3, ' ')
            .nth(2)
            .ok_or_else(unread)?
            .to_owned();
        let worn: Vec<Tone> = text.chars().filter_map(Tone::of).collect();

        let Some(&first) = worn.first() else {
            plain.insert(name, listed.len());
            listed.push(Listed {
                text,
                group: group.ok_or_else(unread)?,
                base: None,
                second: String::new(),
                third: String::new(),
            });
            continue;
        };

        let second = worn
            .iter()
            .copied()
            .find(|tone| *tone != first)
            .unwrap_or(first);
        let place = without_tones(&name)
            .iter()
            .find_map(|name| plain.get(name).copied())
            .ok_or(Error::NoEmojiWithoutTone { name })?;
        let worn = Toned {
            text,
            tones: Tones::of(first, second),
        };

        match toned.iter_mut().find(|(of, _)| *of == place) {
            Some((_, all)) => all.push(worn),
            None => toned.push((place, vec![worn])),
        }
    }

    for (place, all) in toned {
        let both = pattern_of(&all, |tones| matches!(tones, Tones::Both(_)))?;
        let each = pattern_of(&all, |tones| matches!(tones, Tones::Each(..)))?;

        listed[place].second = both;
        listed[place].third = each;
    }

    Ok(listed)
}

fn without_tones(name: &str) -> Vec<String> {
    let Some((before, after)) = name.split_once(": ") else {
        return vec![name.to_owned()];
    };
    let others: Vec<&str> = after
        .split(", ")
        .filter(|part| !part.ends_with("skin tone"))
        .collect();

    if others.is_empty() {
        vec![before.to_owned()]
    } else {
        vec![
            format!("{before}: {}", others.join(", ")),
            before.to_owned(),
        ]
    }
}

fn pattern_of(all: &[Toned], is_of_the_kind: impl Fn(Tones) -> bool) -> Result<String> {
    let mut of_the_kind = all.iter().filter(|worn| is_of_the_kind(worn.tones));

    let Some(model) = of_the_kind.next() else {
        return Ok(String::new());
    };
    let pattern: String = model
        .text
        .chars()
        .map(|letter| match Tone::of(letter) {
            Some(tone) if tone == model.tones.first() => '~',
            Some(_) => '^',
            None => letter,
        })
        .collect();

    match std::iter::once(model)
        .chain(of_the_kind)
        .find(|worn| filled(&pattern, worn.tones) != worn.text)
    {
        Some(worn) => Err(Error::TonesWithoutPattern {
            text: worn.text.clone(),
        }),
        None => Ok(pattern),
    }
}

fn symbols() -> Vec<Listed> {
    const SYMBOLS: [(Group, &str); 5] = [
        (Group::Arrows, "←→↑↓↔↕↖↗↘↙⇐⇒⇑⇓⇔↦↩↪↵↺↻⟵⟶⟷➔➜"),
        (
            Group::Maths,
            "±×÷−∓·∙√∛∞≈≠≡≤≥≪≫∝∑∏∫∂∇∈∉⊂⊃⊆⊇∪∩∅∀∃¬∧∨∠⊥∥‰½⅓⅔¼¾⅛⁰¹²³⁴ⁿ₀₁₂₃πµαβγδλσφωΔΣΩ",
        ),
        (Group::Money, "€$£¥¢₩₽₹₺₴₪₫₱₿₦₸₼₾฿₡₲₵₭₮¤"),
        (Group::Punctuation, "–—―‐‑…„“”‚‘’«»‹›¿¡‽•‣§¶†‡′″‾،؛؟"),
        (
            Group::Marks,
            "°℃℉©®™℠№✓✔✗✘✕☐☑☒★☆●○■□▲△▼▽◆◇♠♣♥♦♤♡♧♢♩♪♫♬♭♮♯ªºℓ⌘⌥⇧⌃⏎⌫␣✦✧❖",
        ),
    ];

    SYMBOLS
        .into_iter()
        .flat_map(|(group, symbols)| {
            symbols.chars().map(move |symbol| Listed {
                text: symbol.to_string(),
                group,
                base: None,
                second: String::new(),
                third: String::new(),
            })
        })
        .collect()
}

fn letters() -> Vec<Listed> {
    const LETTERS: [(char, &str); 19] = [
        ('a', "àáâäãåāăąæ"),
        ('c', "çćĉčċ"),
        ('d', "ďđð"),
        ('e', "èéêëēĕėęěə"),
        ('g', "ĝğġģ"),
        ('h', "ĥħ"),
        ('i', "ìíîïĩīĭįıİ"),
        ('j', "ĵ"),
        ('k', "ķ"),
        ('l', "ĺļľŀł"),
        ('n', "ñńņňŋ"),
        ('o', "òóôöõøōŏőœ"),
        ('r', "ŕŗř"),
        ('s', "ßśŝşšș"),
        ('t', "ţťŧțþ"),
        ('u', "ùúûüũūŭůűų"),
        ('w', "ŵẁẃẅ"),
        ('y', "ỳýŷÿ"),
        ('z', "źżž"),
    ];

    LETTERS
        .into_iter()
        .flat_map(|(base, letters)| {
            letters.chars().map(move |letter| Listed {
                text: letter.to_string(),
                group: Group::Letters,
                base: Some(base),
                second: capital_of(letter).unwrap_or_default(),
                third: String::new(),
            })
        })
        .collect()
}

fn capital_of(letter: char) -> Option<String> {
    match letter {
        'ß' => Some("ẞ".to_owned()),
        'ı' | 'İ' => None,

        _ => {
            Some(letter.to_uppercase().to_string()).filter(|capital| *capital != letter.to_string())
        }
    }
}

fn items_written(listed: &[Listed]) -> String {
    let mut written = String::new();
    let mut headed = None;

    for item in listed {
        if headed != Some((item.group, item.base)) {
            headed = Some((item.group, item.base));

            let _ = write!(written, "{HEADING}{}", item.group.code());

            if let Some(base) = item.base {
                let _ = write!(written, "\t{base}");
            }

            written.push('\n');
        }

        written.push_str(&item.text);

        if !item.second.is_empty() || !item.third.is_empty() {
            let _ = write!(written, "\t{}", item.second);
        }

        if !item.third.is_empty() {
            let _ = write!(written, "\t{}", item.third);
        }

        written.push('\n');
    }

    written
}

fn named(listed: &[Listed], told: &Told, english: &Told) -> Result<Written> {
    let mut written = String::new();
    let mut unnamed = Vec::new();
    let mut headed = None;

    for item in listed {
        if headed != Some(item.group) {
            headed = Some(item.group);

            let message = format!("group-{}", item.group.code());
            let heading = told
                .own
                .said(&message, &[])
                .or_else(|| english.own.said(&message, &[]))
                .ok_or(Error::NoMessage { message })?;

            let _ = writeln!(written, "{HEADING}{}\t{heading}", item.group.code());
        }

        let name = match name_of(item, told) {
            Some(name) => name,

            None if name_of(item, english).is_some() => {
                unnamed.push(item.text.clone());
                String::new()
            }

            None => {
                return Err(Error::NoEnglishName {
                    text: item.text.clone(),
                });
            }
        };
        let words = words_kept(&name, &words_told(item, told));

        written.push_str(&name);

        if !words.is_empty() {
            let _ = write!(written, "\t{words}");
        }

        written.push('\n');
    }

    Ok(Written {
        text: written,
        unnamed,
    })
}

fn key_of(text: &str) -> String {
    text.chars()
        .filter(|letter| *letter != SHOWN_AS_A_PICTURE)
        .collect()
}

fn message_of(text: &str) -> String {
    let points: Vec<String> = text
        .chars()
        .map(|letter| format!("{:04x}", u32::from(letter)))
        .collect();

    format!("symbol-{}", points.join("-"))
}

fn accent_of(text: &str) -> Option<(char, &'static str)> {
    let mut parts = text.nfd();

    let (letter, mark) = (parts.next()?, parts.next()?);

    if parts.next().is_some() {
        return None;
    }

    let accent = match mark {
        '\u{300}' => "grave",
        '\u{301}' => "acute",
        '\u{302}' => "circumflex",
        '\u{303}' => "tilde",
        '\u{304}' => "macron",
        '\u{306}' => "breve",
        '\u{307}' => "dot",
        '\u{308}' => "diaeresis",
        '\u{30a}' => "ring",
        '\u{30b}' => "double-acute",
        '\u{30c}' => "caron",
        '\u{326}' => "comma",
        '\u{327}' => "cedilla",
        '\u{328}' => "ogonek",
        _ => return None,
    };

    Some((letter, accent))
}

fn name_of(item: &Listed, told: &Told) -> Option<String> {
    let own = || told.own.said(&message_of(&item.text), &[]);

    if item.group != Group::Letters {
        return told
            .cldr
            .names
            .get(&key_of(&item.text))
            .cloned()
            .or_else(own);
    }

    own().or_else(|| {
        let (letter, accent) = accent_of(&item.text)?;

        told.own.said(
            &format!("accent-{accent}"),
            &[("letter", &letter.to_string())],
        )
    })
}

fn words_told(item: &Listed, told: &Told) -> String {
    let message = format!("{}-words", message_of(&item.text));
    let accent = accent_of(&item.text)
        .filter(|_| item.group == Group::Letters)
        .and_then(|(_, accent)| told.own.said(&format!("accent-{accent}-words"), &[]));
    let cldr = told
        .cldr
        .words
        .get(&key_of(&item.text))
        .filter(|_| item.group != Group::Letters)
        .cloned();

    [cldr, told.own.said(&message, &[]), accent]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}

fn words_kept(name: &str, words: &str) -> String {
    let name = folded(name);
    let words = folded(words);

    let in_the_name: Vec<&str> = words_of(&name).collect();
    let said: BTreeSet<&str> = words_of(&words).collect();

    said.iter()
        .filter(|word| {
            !in_the_name.iter().any(|named| named.starts_with(*word))
                && !said
                    .iter()
                    .any(|longer| longer != *word && longer.starts_with(*word))
        })
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use vde_words::Language;
    use vde_words_build::Catalogue;
    use xtask::Error;

    use super::{Annotated, Group, Told, emoji_in, items_written, named, words_kept};

    const TEST: &str = "\
# group: People & Body
1F44B ; fully-qualified # 👋 E0.6 waving hand
1F44B 1F3FB ; fully-qualified # 👋🏻 E1.0 waving hand: light skin tone
1F44B 1F3FF ; fully-qualified # 👋🏿 E1.0 waving hand: dark skin tone
1F91D ; fully-qualified # 🤝 E3.0 handshake
1F91D 1F3FB ; fully-qualified # 🤝🏻 E14.0 handshake: light skin tone
1FAF1 1F3FB 200D 1FAF2 1F3FF ; fully-qualified # 🫱🏻‍🫲🏿 E14.0 handshake: light skin tone, dark skin tone
263A ; unqualified # ☺ E0.6 smiling face
";

    fn told(cldr: &str, own: &str) -> Told {
        let mut annotated = Annotated::default();

        annotated.read(cldr);

        Told {
            cldr: annotated,
            own: Catalogue::read(Language::English.code().as_ref(), own).unwrap(),
        }
    }

    #[test]
    fn tones_become_patterns_of_the_emoji_that_wears_them() {
        let listed = emoji_in(TEST).unwrap();

        assert_eq!(
            items_written(&listed),
            "\tpeople\n👋\t👋~\n🤝\t🤝~\t🫱~\u{200d}🫲^\n"
        );
    }

    #[test]
    fn a_name_comes_from_cldr_or_else_from_the_catalogue_or_else_is_told_of() {
        let listed = emoji_in(TEST).unwrap();
        let english = told(
            "<annotation cp=\"👋\" type=\"tts\">waving hand</annotation>\n\
             <annotation cp=\"🤝\" type=\"tts\">handshake</annotation>\n\
             <annotation cp=\"🤝\">agreement | hand &amp; meet</annotation>",
            "group-people = People",
        );
        let german = told(
            "<annotation cp=\"👋\" type=\"tts\">winkende Hand</annotation>",
            "group-people = Menschen",
        );

        let written = named(&listed, &german, &english).unwrap();

        assert_eq!(written.text, "\tpeople\tMenschen\nwinkende Hand\n\n");
        assert_eq!(written.unnamed, ["🤝"]);

        assert_eq!(
            named(&listed, &english, &english).unwrap().text,
            "\tpeople\tPeople\nwaving hand\nhandshake\tagreement meet\n"
        );
        assert!(matches!(
            named(&listed, &told("", ""), &told("", "group-people = People")),
            Err(Error::NoEnglishName { .. })
        ));
        assert_eq!(listed[0].group, Group::People);
    }

    #[test]
    fn a_search_word_that_finds_nothing_more_is_left_out() {
        assert_eq!(
            words_kept("waving hand", "Hand | wave | waves | waving | Grüße | gru"),
            "grusse waves"
        );
    }
}
