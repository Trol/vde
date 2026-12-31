const OFTEN: [&str; 99] = [
    "😂", "❤️", "🤣", "👍", "😭", "🙏", "😘", "🥰", "😍", "😊", "🎉", "😁", "💕", "🥺", "😅", "🔥",
    "☺️", "🤦", "♥️", "🤷", "🙄", "😆", "🤗", "😉", "🎂", "🤔", "👏", "🙂", "😳", "🥳", "😎", "👌",
    "💜", "😔", "💪", "✨", "💖", "👀", "😋", "😏", "😢", "👉", "💗", "😩", "💯", "🌹", "💞", "🎈",
    "💙", "😃", "😡", "💐", "😜", "🙈", "🤞", "😄", "🤤", "🙌", "🤪", "❣️", "😀", "💋", "💀", "👇",
    "💔", "😌", "💓", "🤩", "🙃", "😬", "😱", "😴", "🤭", "😐", "🌞", "😒", "😇", "🌸", "😈", "🎶",
    "✌️", "🎊", "🥵", "😞", "💚", "☀️", "🖤", "💰", "😚", "👑", "🎁", "💥", "🙋", "☹️", "😑", "🥴",
    "👈", "💩", "✅",
];

pub fn place_among_the_often_used(text: &str) -> Option<usize> {
    OFTEN.iter().position(|often| *often == text)
}

#[cfg(test)]
mod tests {
    use vde_words::Language;

    use super::OFTEN;
    use crate::Book;

    #[test]
    fn each_that_is_often_used_is_written_as_it_is_in_the_book() {
        let book = Book::in_language(Language::English);

        for often in OFTEN {
            assert!(
                book.items().iter().any(|item| item.text() == often),
                "{often}"
            );
        }
    }
}
