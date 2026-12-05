//! ECMAScript find/replace parity with Node (non-Unicode RegExp over UTF-16 code units).
//!
//! Expected outputs were recorded from Node v26.13.1 unless a case says otherwise.

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FindJob {
    pattern: String,
    replacement: String,
    regex: bool,
    case_sensitive: bool,
    values: Vec<String>,
}

/// Run each job's pattern over its values, as one batch rule would.
fn js_find_replace(jobs: serde_json::Value) -> Result<Vec<Vec<String>>, String> {
    let jobs: Vec<FindJob> = serde_json::from_value(jobs).map_err(|error| error.to_string())?;
    jobs.into_iter()
        .map(|job| {
            let regex = crate::js_regex::Regex::new(&job.pattern, job.regex, job.case_sensitive)?;
            job.values
                .iter()
                .map(|value| regex.replace(value, &job.replacement))
                .collect()
        })
        .collect()
}

fn assert_js_find_cases(cases: &[(&str, &str, &str)]) {
    let mut jobs = Vec::new();
    for case_sensitive in [false, true] {
        for &(pattern, input, _) in cases {
            jobs.push(serde_json::json!({
                "pattern": pattern, "replacement": "#", "regex": true,
                "caseSensitive": case_sensitive, "values": [input]
            }));
        }
    }
    let results = js_find_replace(serde_json::Value::Array(jobs)).unwrap();
    for (result, (pattern, input, expected)) in results.iter().zip(cases.iter().cycle()) {
        assert_eq!(result, &[*expected], "{pattern} on {input:?}");
    }
}

#[test]
fn find_replace_uses_utf16_units_and_keeps_results_valid_utf8() {
    // Node outputs with unpaired surrogates are made well-formed only after replacement.
    assert_js_find_cases(&[
        (r"\uD83D\uDE00", "😀 uD83DuDE00", "# uD83DuDE00"),
        (r"[\uD83D\uDE00]", "😀", "##"),
        (r"[\uD83D\uDE00-\uDE01]", "😀", "##"),
        (r"[\uD83D-\uDE00]", "😀", "##"),
        (r"[a-\uD83D]", "a\u{d7ff}\u{e000}", "##\u{e000}"),
        (r"[\uD83D-\uE001]", "a\u{e000}\u{e001}", "a##"),
        (r"[a\uD83D]", "a😀", "##�"),
        (r"[^\uD83D]", "aé😀\n", "##�##"),
        (r"[^\uD83D\uDE00]", "aé😀\n", "##😀#"),
        (r"\ud800\udc00", "𐀀 uD800uDC00", "# uD800uDC00"),
        (r"\uDBFF\uDFFF", "\u{10ffff} uDBFFuDFFF", "# uDBFFuDFFF"),
        (r"\uD83D", "😀", "#�"),
        (r"\uDE00", "😀", "�#"),
        (r"\uD83D\u0041", "😀 uD83DA", "😀 uD83DA"),
        (r"😀+", "😀😀", "##"),
        (r"(?:😀)+", "😀😀", "#"),
        (r"[😀]", "😀", "##"),
        (r"[^😀]", "aé😀\n", "##😀#"),
    ]);
}

#[test]
fn find_replace_annex_b_escapes_and_backreferences_match_node() {
    assert_js_find_cases(&[
        (r"[\141]", "a141", "#141"),
        (r"\141", "a141", "#141"),
        (r"[\00-\07]", "\0\x07\x08", "##\x08"),
        (r"[\377]", "ÿ377", "#377"),
        (r"[\400]", " 0Ā", "##Ā"),
        (r"\400", " 0Ā", "#Ā"),
        (r"[\8\9]", "89", "##"),
        (r"\8\9", "89", "#"),
        (r"\1", "\x011", "#1"),
        (r"(a)\1", "aa a1", "# a1"),
        (r"\1(a)", "a", "#"),
        (r"(a)\2", "a\x02a2", "#a2"),
        (r"[\b\B]", "\x08B", "##"),
        (r"[\cA-\cZ]", "\x01\x1aAZ", "##AZ"),
        (r"[\c0\c_]", "\x10\x1f", "##"),
        (r"\c0", r"\c0c0", "#c0"),
        (r"\cA", "\x01cA", "#cA"),
        (r"[\x61\u0062]", "abx61u0062", "##x61u0062"),
        (r"[\xZZ\uZZZZ]", "xuZ", "###"),
    ]);
}

#[test]
fn find_replace_dot_anchors_words_and_line_terminators_match_node() {
    assert_js_find_cases(&[
        (r".+", "A\rB\u{2028}C\u{2029}D", "#\r#\u{2028}#\u{2029}#"),
        (r".", "😀\n\r\u{2028}\u{2029}", "##\n\r\u{2028}\u{2029}"),
        (r"[.]", ".\r", "#\r"),
        (r"\.", ".\n", "#\n"),
        (r"^|$", "x\r\n", "#x\r\n#"),
        (r"^.+$", "x\n", "x\n"),
        (r"[^]", "😀\r\n\u{2028}\u{2029}", "######"),
        (r"\d", "2٢", "#٢"),
        (r"\D", "2٢", "2#"),
        (r"\w+", "café", "#é"),
        (r"[\w]+", "café", "#é"),
        (r"\W", "café", "caf#"),
        (r"[\W]", "café", "caf#"),
        (r"[^\W]+", "café", "#é"),
        (r"\b", "café", "#caf#é"),
        (r"\B", "café", "c#a#fé#"),
        (r"[\b]", "café", "café"),
        (r"[\B]", "café", "café"),
        (r"[é\D]", "é٢2", "##2"),
    ]);
}

#[test]
fn find_replace_whitespace_classes_match_ecmascript() {
    let whitespace = "\t\n\x0b\x0c\r \u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
    let mut jobs = Vec::new();
    let mut expected = Vec::new();
    for case_sensitive in [false, true] {
        for (pattern, feff, nel, a) in [
            (r"\s", true, false, false),
            (r"\S", false, true, true),
            (r"[\s]", true, false, false),
            (r"[\S]", false, true, true),
            (r"[^\s]", false, true, true),
            (r"[^\S]", true, false, false),
            (r"[a\s]", true, false, true),
            (r"[a\S]", false, true, true),
            (r"[\s\S]", true, true, true),
            (r"[^\s\S]", false, false, false),
        ] {
            let values = vec![whitespace.to_owned(), "\u{85}".into(), "a".into()];
            jobs.push(serde_json::json!({"pattern": pattern, "replacement": "#", "regex": true, "caseSensitive": case_sensitive, "values": values}));
            expected.push(vec![
                if feff {
                    "#".repeat(whitespace.chars().count())
                } else {
                    whitespace.into()
                },
                if nel { "#".into() } else { "\u{85}".into() },
                if a { "#".into() } else { "a".into() },
            ]);
        }
    }
    assert_eq!(
        js_find_replace(serde_json::Value::Array(jobs)).unwrap(),
        expected
    );
}

#[test]
fn find_replace_case_folding_matches_non_unicode_node() {
    let mut cases = vec![
        (r"[a-z]", "kSKſ", "##Kſ"),
        (r"[k]", "kKKſ", "##Kſ"),
        (r"k", "kKKſ", "##Kſ"),
        (r"K", "kKKſ", "##Kſ"),
        (r"s", "sSKſ", "##Kſ"),
        (r"S", "sSKſ", "##Kſ"),
        (r"Kſ", "kSKſ", "kS#"),
        (r"[^s]", "sSKſ", "sS##"),
        (r"(?<snake>k)", "kKKſ", "##Kſ"),
        (r"[\w]", "kSKſ", "##Kſ"),
        (r"[\W]", "aéKſ", "a###"),
        (r"[^\W]", "kSKſ", "##Kſ"),
        (r"[^\w]", "kSKſ", "kS##"),
        (r"[a-z\w]", "kSKſ", "##Kſ"),
        (r"[\Wk]", "kKxsKſ", "##xs##"),
        (r"[[]\w", "[a a [é", "# a [é"),
        (r"[\]\w]", "a]Kſ", "##Kſ"),
        (r"[]a]", "]a]", "]a]"),
        (r"[^]", "\n]", "##"),
        (r"[\q]", "qQ\0", "##\0"),
        (r"\q", "qQ", "##"),
        (r"[\cA\0\]\-\^\\]", "\x01\0]-^\\x", "######x"),
        (r"[\x6a-\x6c]", "JklK", "###K"),
        (r"[\u{73}]", "suU{73}x", "s######x"),
        (r"\u{6b}", "Ku{6b}U{6B}", "K##"),
        (r"ß", "ßẞ", "#ẞ"),
        (r"[ß]", "ßẞ", "#ẞ"),
        (r"[^ß]", "ßẞ", "ß#"),
        (r"ẞ", "ßẞ", "ß#"),
        (r"[ẞ]", "ßẞ", "ß#"),
        (r"[^ẞ]", "ßẞ", "#ẞ"),
        (r"𐐀", "𐐀𐐨", "#𐐨"),
        (r"𐐨", "𐐀𐐨", "𐐀#"),
        (r"[𐐀]", "𐐀𐐨", "###�"),
        (r"[^𐐀]", "𐐀𐐨", "𐐀�#"),
        (r"\uD801\uDC00", "𐐀𐐨", "#𐐨"),
    ];
    let jobs = cases.iter().map(|(pattern, input, _)| serde_json::json!({"pattern": pattern, "replacement": "#", "regex": true, "caseSensitive": false, "values": [input]})).collect();
    let results = js_find_replace(serde_json::Value::Array(jobs)).unwrap();
    for (result, (pattern, _, expected)) in results.iter().zip(cases.drain(..)) {
        assert_eq!(result, &[expected], "{pattern}");
    }
}

#[test]
fn find_replace_exhaustive_non_unicode_case_classes_match_node_and_rust_differences() {
    use crate::js_regex::canonicalize as canonical;

    // FNV-1a of little-endian Canonicalize(u16), verified against Node v26.13.1.
    let mut hash = 0xcbf29ce484222325u64;
    let mut mappings = 0;
    for unit in 0..=u16::MAX {
        let folded = canonical(unit);
        assert_eq!(canonical(folded), folded, "idempotence U+{unit:04X}");
        assert!(unit < 128 || folded >= 128, "ASCII exclusion U+{unit:04X}");
        if (0xd800..=0xdfff).contains(&unit) {
            assert_eq!(folded, unit);
        }
        mappings += usize::from(folded != unit);
        for byte in folded.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    assert_eq!(hash, 0xb9daf72883ef7c48);
    assert_eq!(mappings, 1173);
    let mut case_chars = String::new();
    for cp in 0..=0x10ffff {
        if let Some(ch) = char::from_u32(cp)
            && (ch.to_uppercase().to_string() != ch.to_string()
                || ch.to_lowercase().to_string() != ch.to_string())
        {
            case_chars.push(ch);
        }
    }
    let mut jobs = Vec::new();
    let mut expected = Vec::new();
    let mut rust_differences = 0;
    for ch in case_chars.chars() {
        let literal = ch.to_string();
        let rust = regex::RegexBuilder::new(&regex::escape(&literal))
            .case_insensitive(true)
            .build()
            .unwrap();
        let input = rust
            .find_iter(&case_chars)
            .map(|matched| matched.as_str())
            .collect::<String>();
        let units = literal.encode_utf16().map(canonical).collect::<Vec<_>>();
        let literal_result = input
            .chars()
            .map(|other| {
                if other
                    .to_string()
                    .encode_utf16()
                    .map(canonical)
                    .eq(units.iter().copied())
                {
                    '#'.to_string()
                } else {
                    other.to_string()
                }
            })
            .collect::<String>();
        if literal_result != "#".repeat(input.chars().count()) {
            rust_differences += 1;
        }
        for (pattern, result) in [
            (literal.clone(), literal_result),
            (
                format!("[{literal}]"),
                String::from_utf16_lossy(
                    &input
                        .encode_utf16()
                        .map(|unit| {
                            if units.contains(&canonical(unit)) {
                                u16::from(b'#')
                            } else {
                                unit
                            }
                        })
                        .collect::<Vec<_>>(),
                ),
            ),
            (
                format!("[^{literal}]"),
                String::from_utf16_lossy(
                    &input
                        .encode_utf16()
                        .map(|unit| {
                            if !units.contains(&canonical(unit)) {
                                u16::from(b'#')
                            } else {
                                unit
                            }
                        })
                        .collect::<Vec<_>>(),
                ),
            ),
        ] {
            jobs.push(serde_json::json!({"pattern": pattern, "replacement": "#", "regex": true, "caseSensitive": false, "values": [input]}));
            expected.push(vec![result]);
        }
    }
    let results = js_find_replace(serde_json::Value::Array(jobs)).unwrap();
    assert_eq!(results.len(), 9234);
    assert_eq!(results.len(), expected.len());
    let mut output_hash = 0xcbf29ce484222325u64;
    for (index, (actual, expected)) in results.iter().zip(expected).enumerate() {
        assert_eq!(actual, &expected, "case-class job {index}");
        for value in actual {
            for byte in (value.len() as u64)
                .to_le_bytes()
                .into_iter()
                .chain(value.bytes())
            {
                output_hash = (output_hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
        }
    }
    // Independently hashed Node results, including UTF-16 surrogate normalization.
    assert_eq!(output_hash, 0xdccd546d51ddc312);
    assert!(rust_differences > 0);
    eprintln!(
        "Node-verified golden: {mappings} canonical mappings; {} literal/class/negated-class jobs; {rust_differences} Rust folding differences",
        results.len()
    );
}

#[test]
fn find_replace_unicode_group_identifiers_match_node_golden() {
    let mut hash = 0xcbf29ce484222325u64;
    for cp in 0..=0x10ffff {
        let flags = char::from_u32(cp).map_or(0, |ch| {
            u8::from(crate::js_regex::identifier_character(ch, true))
                | (u8::from(crate::js_regex::identifier_character(ch, false)) << 1)
        });
        hash = (hash ^ u64::from(flags)).wrapping_mul(0x100000001b3);
    }
    // Node v26.13.1 / Unicode 18: ID_Start/Continue plus $, _, ZWNJ, ZWJ.
    assert_eq!(hash, 0x20e9c787471d1328);
    for name in ["$", "_", "é", "𐐀", "\u{558}", "\u{3d000}", "a\u{1acf}"] {
        let regex = crate::js_regex::Regex::new(&format!("(?<{name}>a)"), true, true).unwrap();
        assert_eq!(regex.replace("a", &format!("$<{name}>")).unwrap(), "a");
    }
}

#[test]
fn find_replace_lookarounds_captures_and_substitutions_match_node() {
    let cases = [
        (
            r"(?<name>a)(b)?",
            "a ab",
            "<$<name>:$1:$2:$&:$$:$`:$'>",
            "<a:a::a:$:: ab> <a:a:b:ab:$:a :>",
        ),
        (r"(?<=a)b(?=c)", "abc abx", "[$&]", "a[b]c abx"),
        (r"(a)\1", "aa aA", "$1", "a a"),
        (r"(a)|(b)", "ab", "$1$2$12$99", "aa2$99b2$99"),
        (r"(?=.)", "😀", "#", "#�#�"),
        (r"(.)", "😀", "$1", "😀"),
        (r"(.)(.)", "😀", "$2$1", "��"),
        (r"(?<!a)b", "ab bb", "#", "ab ##"),
    ];
    let jobs = cases.iter().map(|(pattern, input, replacement, _)| serde_json::json!({"pattern": pattern, "replacement": replacement, "regex": true, "caseSensitive": false, "values": [input]})).collect();
    let results = js_find_replace(serde_json::Value::Array(jobs)).unwrap();
    for (result, (pattern, _, _, expected)) in results.iter().zip(cases) {
        assert_eq!(result, &[expected], "{pattern}");
    }
    let result = js_find_replace(serde_json::json!([{"pattern": "a.b", "replacement": "$&-$$", "regex": false, "caseSensitive": false, "values": ["a.b A.B axb"]}])).unwrap();
    assert_eq!(result, [["a.b-$ A.B-$ axb"]]);
}

#[test]
fn find_replace_modifiers_rtl_captures_and_empty_repeats_match_node() {
    // Golden outputs verified with new RegExp(source, "g" / "gi") in Node v26.13.1.
    for (pattern, input, replacement, case_sensitive, expected) in [
        (r#"(?i:k)"#, "kKK", "<$&>", true, "<k><K>K"),
        (r#"(?-i:K)"#, "kKK", "<$&>", false, "k<K>K"),
        (r#"(?s:.)"#, "a\n\r  😀", "#", true, "#######"),
        (r#"(?s:a(?-s:.)b)"#, "a\nb axb", "#", true, "a\nb #"),
        (r#"(?m:^a$)"#, "a\r\na\nb", "[x]", true, "[x]\r\n[x]\nb"),
        (r#"(?<=(a))b"#, "ab aab", "$1", true, "aa aaa"),
        (r#"(?<=(a)(b))c"#, "abc", "$1$2", true, "abab"),
        (
            r#"(?<=([ab]+)([bc]+))$"#,
            "abc",
            "[$1:$2]",
            true,
            "abc[a:bc]",
        ),
        (r#"(?<=([ab])+)c"#, "abc", "[$1]", true, "ab[a]"),
        (r#"(?<=\1(a))b"#, "aab", "[$1]", true, "aa[a]"),
        (r#"(?<=(a)\1)b"#, "aab", "[$1]", true, "aa[a]"),
        (
            r#"(?<letter>a)\k<letter>"#,
            "aa aA ab",
            "$<letter>",
            false,
            "a a ab",
        ),
        (r#"\k<letter>(?<letter>a)"#, "aa", "$<letter>", true, "aa"),
        (
            r#"\k<missing>"#,
            "k<missing>",
            "$<missing>",
            true,
            "$<missing>",
        ),
        (r#"(a)"#, "a", "$<a>", true, "$<a>"),
        (
            r#"(?<a>a)?b"#,
            "b ab",
            "$<a>:$<missing>:$<",
            true,
            "::$< a::$<",
        ),
        (r#"(?:a*)*"#, "baaa", "[$&]", true, "[]b[aaa][]"),
        (r#"(a*)*"#, "baaa", "[$1]", true, "[]b[aaa][]"),
        (r#"(a*)+"#, "b", "[$1]", true, "[]b[]"),
        (r#"(a|(b))+"#, "ba", "$1:$2", true, "a:"),
        (
            r#"(z)((a+)?(b+)?(c))*"#,
            "zaacbbbcac",
            "[$1:$2:$3:$4:$5]",
            true,
            "[z:ac:a::c]",
        ),
        (
            r#"(a)?b"#,
            "b ab",
            "$1-$01-$00-$10-$99",
            true,
            "--$00-0-$99 a-a-$00-a0-$99",
        ),
        (r#"(?=(a+))a*b\1"#, "baabac", "[$1]", true, "ba[a]c"),
        (r#"(?=(a))?a"#, "a", "[$1]", true, "[]"),
        (r#"(?=(a))??a"#, "a", "[$1]", true, "[]"),
        (r#"(?!(a))?a"#, "a", "[$1]", true, "[]"),
        (r#"[\d-a]+"#, "123-aX", "#", true, "#X"),
        (r#"[\c-]+"#, "\\c-!", "#", true, "#!"),
        (r#"\c*"#, "\\ccc x", "#", true, "# x"),
        (r#"\u{3}"#, "uuu u{3}", "#", true, "# u{3}"),
        (r"(?i-:k)", "kKK", "#", true, "##K"),
        (
            r"a{99999999999999999999999,10000000000000000000000}",
            "a",
            "#",
            true,
            "a",
        ),
    ] {
        let regex = crate::js_regex::Regex::new(pattern, true, case_sensitive).unwrap();
        assert_eq!(
            regex.replace(input, replacement).unwrap(),
            expected,
            "{pattern}"
        );
    }
}

#[test]
fn find_replace_duplicate_names_across_alternatives_match_node() {
    // Golden outputs verified with new RegExp(source, "g") in Node v26.13.1.
    for (pattern, input, replacement, expected) in [
        (
            r"(?<part>a)|(?<part>b)",
            "ab c",
            "<$<part>:$1:$2>",
            "<a:a:><b::b> c",
        ),
        (
            r"(?:(?<x>a)|(?<x>b))-\k<x>",
            "a-a b-b a-b b-a",
            "[$<x>:$1:$2]",
            "[a:a:] [b::b] a-b b-a",
        ),
        (
            r"(?:(?<x>a)|(?<x>b))(?<y>\k<x>)",
            "aa bb ab ba",
            "[$<x>:$<y>:$1:$2:$3]",
            "[a:a:a::a] [b:b::b:b] ab ba",
        ),
        (
            r"(?<=(?<x>a)|(?<x>b))c",
            "ac bc cc",
            "[$<x>:$1:$2]",
            "a[a:a:] b[b::b] cc",
        ),
        (
            r"(?:(?<x>a)|(?<x>b))*",
            "abba ba",
            "[$<x>:$1:$2]",
            "[a:a:][::] [a:a:][::]",
        ),
        (
            r"(?:(?<x>a)|(?<x>b))+\k<x>",
            "abb baa aba",
            "[$<x>:$1:$2]",
            "[b::b] [a:a:] aba",
        ),
        (
            r"(?:(?<x>a)|(?<x>b))+?\k<x>",
            "abb baa aba",
            "[$<x>:$1:$2]",
            "[b::b] [a:a:] aba",
        ),
        (
            r"(?<=(?:(?<x>a)|(?<x>b))+)c",
            "abc bac",
            "[$<x>:$1:$2]",
            "ab[a:a:] ba[b::b]",
        ),
        (
            r"(?:(?<x>a)|(?<x>b)|c)+",
            "abc c cab",
            "[$<x>:$1:$2]",
            "[::] [::] [b::b]",
        ),
        (
            r"(?:(?<x>a)|(?<x>b))?c\k<x>",
            "c aca bcb",
            "[$<x>:$<missing>:$1:$2]",
            "[:::] [a::a:] [b:::b]",
        ),
        (r"(?<\u0078>a)|(?<x>b)", "ab", "$<x>", "ab"),
        (
            r"(?:(?<x>a)|(?<x>b)){2,3}b",
            "abb bab aab",
            "[$<x>:$1:$2]",
            "[b::b] [a:a:] [a:a:]",
        ),
        (
            r"(?:(?<x>a)|(?<x>b)){2,3}?b",
            "abb bab aab",
            "[$<x>:$1:$2]",
            "[b::b] [a:a:] [a:a:]",
        ),
        (
            r"(?:(?<x>a)|(?<x>b)){2,3}c|(?<x>d)",
            "abc d bac",
            "[$<x>:$1:$2:$3]",
            "[b::b:] [d:::d] [a:a::]",
        ),
        (
            r"(?!(?<x>a)|(?<x>b))c\k<x>",
            "c ac bc",
            "[$<x>:$1:$2]",
            "[::] a[::] b[::]",
        ),
    ] {
        let regex = crate::js_regex::Regex::new(pattern, true, true).unwrap();
        assert_eq!(
            regex.replace(input, replacement).unwrap(),
            expected,
            "{pattern}"
        );
    }
    for pattern in [
        r"(?:(?<x>a)|(?<y>b))(?<x>c)",
        r"((?<x>a)|(?<x>b))(?<x>c)",
        r"(?<x>a)(?<x>b)",
        r"(?<x>a(?<x>b))",
        r"(?<x>a|(?<x>b))",
        r"(?<x>a)(?=(?<x>b))",
        r"(?<=(?<x>a))(?<x>b)",
        r"(?!(?<x>a))(?<x>b)",
        r"(?:(?<x>a)|b)(?:c|(?<x>d))",
        r"(?<x>a){0}(?<x>b)",
        r"(?:(?<x>a)|(?<x>b))\k<missing>",
    ] {
        assert!(
            crate::js_regex::Regex::new(pattern, true, true).is_err(),
            "{pattern}"
        );
    }
}

#[test]
fn find_replace_rejects_invalid_names_modifiers_and_repetition() {
    for pattern in [
        r"(?ii:k)",
        r"(?i-i:k)",
        r"(?-:k)",
        r"(?-u:k)",
        r"(?<a>a)(?<a>b)",
        r"(?<1>a)",
        r"(?<>a)",
        r"(?<a-b>a)",
        r"(?<a>a)\k",
        r"(?<a>a)\k<",
        r"(?<a>a)\k<missing>",
        r"(?<=a)*",
        r"a{2147483647,2147483646}",
    ] {
        assert!(
            crate::js_regex::Regex::new(pattern, true, true).is_err(),
            "{pattern}"
        );
    }
    for pattern in [
        r"(?<é>a)\k<é>",
        r"(?<𐐀>a)\k<𐐀>",
        r"(?<\u{61}>a)\k<a>",
        r"(?<a\u200c>a)\k<a\u200c>",
    ] {
        let regex = crate::js_regex::Regex::new(pattern, true, true).unwrap();
        assert_eq!(regex.replace("aa", "[$1]").unwrap(), "[a]", "{pattern}");
    }
}

#[test]
fn find_replace_literal_mode_still_expands_ecmascript_substitutions() {
    let regex = crate::js_regex::Regex::new("a.b", false, false).unwrap();
    assert_eq!(
        regex.replace("a.b A.B axb", "$&-$$").unwrap(),
        "a.b-$ A.B-$ axb"
    );
    assert_eq!(
        regex.replace("a.b", "$1:$<name>:$`:$'").unwrap(),
        "$1:$<name>::"
    );
}
