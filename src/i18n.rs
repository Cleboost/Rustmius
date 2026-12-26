//! Internationalization helpers backed by `rust-i18n` and `locales/*.yml`.

pub use rustmius_core::language::Language;

pub fn apply(language: Language) {
    rust_i18n::set_locale(language.code());
}

#[cfg(test)]
mod tests {
    /// Maps each key to its `%{placeholder}`s.
    fn entries(yml: &str) -> std::collections::BTreeMap<&str, Vec<&str>> {
        yml.lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once(": "))
            .map(|(key, value)| {
                let mut names: Vec<_> = value
                    .split("%{")
                    .skip(1)
                    .filter_map(|s| s.split('}').next())
                    .collect();
                names.sort_unstable();
                (key, names)
            })
            .collect()
    }

    #[test]
    fn every_locale_has_the_same_keys_and_placeholders() {
        let en = entries(include_str!("../locales/en.yml"));
        assert!(en.len() > 200);
        assert_eq!(en, entries(include_str!("../locales/fr.yml")));
        assert_eq!(en, entries(include_str!("../locales/es.yml")));
    }
}
