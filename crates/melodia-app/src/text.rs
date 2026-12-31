use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

// `build.rs` finds the files of each language: `EN` and `FR`.
include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// A language that Melodia speaks.
pub(crate) struct Language {
    pub(crate) code: &'static str,
    /// Its name in the language itself.
    pub(crate) name: &'static str,
    /// The names of its translation files, and what is in them.
    files: &'static [(&'static str, &'static str)],
    decimal: char,
}

const ENGLISH: &Language = &LANGUAGES[0];
pub(crate) const LANGUAGES: &[Language] = &[
    Language {
        code: "en",
        name: "English",
        files: EN,
        decimal: '.',
    },
    Language {
        code: "fr",
        name: "Français",
        files: FR,
        decimal: ',',
    },
];

/// The interface text in one language.
pub(crate) struct Text {
    bundle: FluentBundle<FluentResource>,
    decimal: char,
}

impl Text {
    /// Picks the first preferred language that Melodia has, or English.
    pub(crate) fn new(preferred: &[String]) -> Self {
        let language = preferred
            .iter()
            .filter_map(|tag| tag.parse::<LanguageIdentifier>().ok())
            .find_map(|tag| {
                LANGUAGES
                    .iter()
                    .find(|language| tag.language.as_str() == language.code)
            })
            .unwrap_or(ENGLISH);
        let code = language.code.parse().expect("built-in language code");
        let mut bundle = FluentBundle::new(vec![code]);
        // Direction marks around values would show up as boxes.
        bundle.set_use_isolating(false);
        for (name, source) in language.files {
            let resource = FluentResource::try_new((*source).to_owned())
                .unwrap_or_else(|(_, errors)| panic!("{name}.ftl: {errors:?}"));
            if let Err(errors) = bundle.add_resource(resource) {
                panic!("{name}.ftl repeats a key: {errors:?}");
            }
        }
        Self {
            bundle,
            decimal: language.decimal,
        }
    }

    /// The decimal separator that this language writes.
    pub(crate) fn decimal(&self) -> char {
        self.decimal
    }

    /// The text for a key.
    pub(crate) fn get(&self, key: &str) -> String {
        let mut values = FluentArgs::new();
        values.set("app", crate::NAME);
        self.format(key, Some(&values))
    }

    /// The text for a key, with values filled in.
    pub(crate) fn get_with(&self, key: &str, values: &FluentArgs<'_>) -> String {
        self.format(key, Some(values))
    }

    /// The text of a message from another part of Melodia.
    pub(crate) fn message(&self, message: &crate::Message) -> String {
        let mut values = FluentArgs::new();
        values.set("app", crate::NAME);
        if let Some(count) = message.count {
            values.set("count", count);
        }
        self.get_with(message.key, &values)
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

    /// The keys in each file, after the name of the file. The file with the
    /// name of the language has none.
    fn files(language: &Language) -> Vec<(&str, Vec<&str>)> {
        let files = language.files.iter();
        files
            .map(|(name, source)| {
                let name = if *name == language.code { "" } else { name };
                (name, keys(source))
            })
            .collect()
    }

    #[test]
    fn every_language_has_the_same_keys() {
        let sorted = |language| {
            let mut files = files(language);
            files.sort();
            files
        };
        for language in LANGUAGES {
            assert_eq!(sorted(language), sorted(ENGLISH), "{}", language.code);
        }
    }

    #[test]
    fn every_language_can_be_shown() {
        for language in LANGUAGES {
            Text::new(&[language.code.to_owned()]);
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
