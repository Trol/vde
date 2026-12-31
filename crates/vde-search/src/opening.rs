use vde_programs::Entry;

pub fn settings_at(page: &str, setting: Option<&str>) -> Option<Entry> {
    let mut settings = vde_programs::own("vde-settings")?;

    if !page.is_empty() {
        settings.command = format!("{} --page {}", settings.command, quoted(page));
    }

    if let Some(setting) = setting {
        settings.command = format!("{} --setting {}", settings.command, quoted(setting));
    }

    Some(settings)
}

pub fn settings_of_a_window(page: &str, identifier: &str) -> Option<Entry> {
    let settings = settings_at(page, None)?;

    Some(Entry {
        command: format!("{} --window {}", settings.command, quoted(identifier)),
        ..settings
    })
}

pub fn second_screen() -> Option<Entry> {
    let settings = vde_programs::own("vde-settings")?;

    Some(Entry {
        command: format!("{} --second-screen", settings.command),
        ..settings
    })
}

pub(crate) fn quoted(word: &str) -> String {
    format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn a_word_with_quotes_stays_one_word() {
        assert_eq!(quoted("Power and lock"), "\"Power and lock\"");
        assert_eq!(quoted("say \"a\\b\""), "\"say \\\"a\\\\b\\\"\"");
    }
}
