//! The OS's preferred languages, for the UI's "follow the system language" default.

/// Preferred languages as BCP 47 tags, most preferred first.
pub fn system_locales() -> Vec<String> {
    let locales: Vec<String> = sys_locale::get_locales().collect();
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    let locales = mark_latin_script(locales, posix_latin_languages());
    locales
}

/// Languages that the POSIX locale variables put in Latin script with an `@latin` modifier
/// (`sr_RS.UTF-8@latin`). sys-locale drops modifiers, so Serbian in Latin would read as Cyrillic.
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
fn posix_latin_languages() -> Vec<String> {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .flat_map(|v| v.split(':').map(str::to_owned).collect::<Vec<_>>())
        .filter(|l| l.ends_with("@latin"))
        .filter_map(|l| l.split(['_', '.', '@']).next().map(str::to_owned))
        .collect()
}

/// Inserts a `Latn` script subtag into tags whose language came with `@latin` (`sr-RS` → `sr-Latn-RS`).
#[cfg_attr(not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))), allow(dead_code))]
fn mark_latin_script(locales: Vec<String>, latin: Vec<String>) -> Vec<String> {
    locales
        .into_iter()
        .map(|tag| {
            let mut parts = tag.split('-');
            let lang = parts.next().unwrap_or_default();
            let rest: Vec<&str> = parts.collect();
            let has_script = rest.first().is_some_and(|p| p.len() == 4);
            if !has_script && latin.iter().any(|l| l == lang) {
                [lang, "Latn"].into_iter().chain(rest).collect::<Vec<_>>().join("-")
            } else {
                tag
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_serbian_latin() {
        let tags = vec!["sr-RS".to_owned(), "sr".to_owned(), "en-US".to_owned(), "sr-Cyrl-RS".to_owned()];
        assert_eq!(mark_latin_script(tags, vec!["sr".to_owned()]), ["sr-Latn-RS", "sr-Latn", "en-US", "sr-Cyrl-RS"]);
    }

    #[test]
    fn leaves_tags_without_latin_modifier() {
        let tags = vec!["sr-RS".to_owned(), "de-DE".to_owned()];
        assert_eq!(mark_latin_script(tags.clone(), vec![]), tags);
    }
}
