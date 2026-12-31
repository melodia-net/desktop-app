use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

const ENGLISH: (&str, &str) = ("en", include_str!("../locales/en.ftl"));
const LANGUAGES: [(&str, &str); 2] = [ENGLISH, ("fr", include_str!("../locales/fr.ftl"))];

/// The interface text in one language.
pub(crate) struct Text {
    bundle: FluentBundle<FluentResource>,
    decimal: char,
}

impl Text {
    /// Picks the first preferred language that Melodia has, or English.
    pub(crate) fn new(preferred: &[String]) -> Self {
        let (code, source) = preferred
            .iter()
            .filter_map(|tag| tag.parse::<LanguageIdentifier>().ok())
            .find_map(|tag| {
                LANGUAGES
                    .into_iter()
                    .find(|(code, _)| tag.language.as_str() == *code)
            })
            .unwrap_or(ENGLISH);
        let language = code.parse().expect("built-in language code");
        let resource =
            FluentResource::try_new(source.to_owned()).expect("built-in translation file");
        let mut bundle = FluentBundle::new(vec![language]);
        // Direction marks around values would show up as boxes.
        bundle.set_use_isolating(false);
        bundle
            .add_resource(resource)
            .expect("built-in translation file has no repeated keys");
        let decimal = if code == "fr" { ',' } else { '.' };
        Self { bundle, decimal }
    }

    /// The decimal separator that this language writes.
    pub(crate) fn decimal(&self) -> char {
        self.decimal
    }

    /// The text for a key.
    pub(crate) fn get(&self, key: &str) -> String {
        self.format(key, None)
    }

    /// The text for a key, with values filled in.
    pub(crate) fn get_with(&self, key: &str, values: &FluentArgs<'_>) -> String {
        self.format(key, Some(values))
    }

    fn format(&self, key: &str, values: Option<&FluentArgs<'_>>) -> String {
        let pattern = self
            .bundle
            .get_message(key)
            .and_then(|message| message.value());
        let Some(pattern) = pattern else {
            debug_assert!(false, "no text for {key}");
            return key.to_owned();
        };
        let mut errors = Vec::new();
        let text = self.bundle.format_pattern(pattern, values, &mut errors);
        debug_assert!(errors.is_empty(), "{key}: {errors:?}");
        text.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(source: &str) -> Vec<&str> {
        source
            .lines()
            .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
            .filter_map(|line| Some(line.split_once('=')?.0.trim()))
            .collect()
    }

    #[test]
    fn every_language_has_the_same_keys() {
        for (code, source) in LANGUAGES {
            assert_eq!(keys(source), keys(ENGLISH.1), "{code}");
        }
    }

    #[test]
    fn the_first_known_language_wins() {
        let text = |tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|&tag| tag.to_owned()).collect();
            Text::new(&tags).get("file-exit")
        };
        assert_eq!(text(&["nl-BE", "fr-BE", "en-US"]), "Quitter");
        assert_eq!(text(&["en-GB", "fr-FR"]), "Exit");
        assert_eq!(text(&["nl-BE"]), "Exit");
        assert_eq!(text(&[]), "Exit");
    }
}
