pub fn words_of(sought: &str) -> Vec<String> {
    sought
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

pub fn away_from((name, about, id): (&str, &str, &str), words: &[String]) -> Option<u32> {
    let name = name.to_lowercase();
    let about = about.to_lowercase();
    let id = id.to_lowercase();

    words
        .iter()
        .map(|word| {
            if name.starts_with(word) {
                Some(0)
            } else if begins_a_word(&name, word) {
                Some(1)
            } else if name.contains(word) {
                Some(2)
            } else if about.contains(word) || id.contains(word) {
                Some(4)
            } else {
                None
            }
        })
        .sum()
}

pub fn begins_a_word(text: &str, sought: &str) -> bool {
    text.split(|letter: char| !letter.is_alphanumeric())
        .any(|part| part.starts_with(sought))
}
