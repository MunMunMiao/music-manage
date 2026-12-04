use std::collections::{BTreeMap, BTreeSet};

fn names(template: &str) -> BTreeSet<&str> {
    template
        .split('{')
        .skip(1)
        .filter_map(|part| {
            let (name, _) = part.split_once('}')?;
            let mut bytes = name.bytes();
            let first = bytes.next()?;
            ((first.is_ascii_alphabetic() || first == b'_')
                && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
            .then_some(name)
        })
        .collect()
}

pub(crate) fn mismatches(
    base: &BTreeMap<String, String>,
    catalog: &BTreeMap<String, String>,
    locale: &str,
) -> Vec<String> {
    base.iter()
        .filter_map(|(key, template)| {
            let expected = names(template);
            let actual = names(catalog.get(key)?);
            (expected != actual).then(|| {
                format!("{locale} \"{key}\": expected placeholders {expected:?}, found {actual:?}")
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_missing_and_extra_interpolation_placeholders() {
        let base = BTreeMap::from([("shell.count".into(), "{count} items in {name}".into())]);
        let translated = |text: &str| BTreeMap::from([("shell.count".into(), text.into())]);
        assert!(mismatches(&base, &translated("{name} ({count})"), "ar").is_empty());
        assert_eq!(
            mismatches(&base, &translated("{total} items in {name}"), "ar"),
            [
                r#"ar "shell.count": expected placeholders {"count", "name"}, found {"name", "total"}"#
            ]
        );
        assert!(mismatches(&base, &translated("{name} {count"), "ar").len() == 1);
    }
}
