//! Every rule of our packs says itself in a sentence (M8), and a version that only adds the sentences changes nothing else.
//! Written before the packs.

use ledger_services::packs::Manifest;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packs")
        .join(name)
}

/// A rule of a pack: its code, its condition and its sentence.
struct Rule {
    code: String,
    condition: String,
    words: Option<String>,
}

fn rules_of(manifest: &Manifest) -> Vec<Rule> {
    manifest
        .sections
        .iter()
        .filter(|section| section.name == "rules")
        .flat_map(|section| &section.entries)
        .map(|entry| {
            let word = |name: &str| {
                entry
                    .get(name)
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
            };
            Rule {
                code: word("code").unwrap(),
                condition: word("condition").unwrap(),
                words: word("words"),
            }
        })
        .collect()
}

/// The rules of the newest version of every pack, by kind and code.
fn newest() -> BTreeMap<String, Vec<Rule>> {
    let mut found = BTreeMap::new();
    for kind in std::fs::read_dir(folder("")).unwrap() {
        let kind = kind.unwrap().path();
        for file in std::fs::read_dir(&kind).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_none_or(|ext| ext != "toml") {
                continue;
            }
            let manifest = Manifest::parse(&std::fs::read_to_string(&file).unwrap())
                .unwrap_or_else(|faults| panic!("{}: {faults:?}", file.display()));
            let version = manifest.header.version;
            let code = format!(
                "{}/{}",
                kind.file_name().unwrap().to_string_lossy(),
                manifest.header.code
            );
            if found.get(&code).is_none_or(|(held, _)| *held < version) {
                found.insert(code, (version, rules_of(&manifest)));
            }
        }
    }
    found
        .into_iter()
        .map(|(code, (_, rules))| (code, rules))
        .collect()
}

#[test]
fn every_rule_of_our_packs_has_its_sentence() {
    let mut seen = 0;
    for (pack, rules) in newest() {
        for Rule { code, words, .. } in rules {
            seen += 1;
            let words = words.unwrap_or_else(|| panic!("{pack}: the rule {code} has no words"));
            assert!(
                !words.trim().is_empty() && words.chars().count() <= 160,
                "{pack} {code}: {words}"
            );
            // read before the rule's code and "so it needs approval"
            assert!(!words.ends_with('.'), "{pack} {code}: {words}");
            for program in [" times ", "true", "_", "||", "&&"] {
                assert!(!words.contains(program), "{pack} {code}: {words}");
            }
        }
    }
    assert!(seen >= 12, "the packs' rules are read: {seen}");
}

/// The figures of a sentence are its condition's: whoever changes one changes the other.
#[test]
fn a_sentence_s_figures_are_its_condition_s() {
    let packs = newest();
    for (pack, code, condition, words) in [
        ("domain/sales", "sale-discount-limit", "* 20", "20 %"),
        ("domain/sales", "invoice-discount-limit", "* 20", "20 %"),
        ("domain/sales", "quote-discount-limit", "* 20", "20 %"),
        ("domain/sales", "refund-limit", "> 150.00", "150.00"),
        ("domain/sales", "exchange-discount-limit", "* 20", "20 %"),
        ("domain/sales", "exchange-limit", "> 150.00", "150.00"),
        ("domain/sales", "void-limit", "> 150.00", "150.00"),
        ("domain/sales", "refund-goods-not-back", "> 20.00", "20.00"),
        (
            "domain/sales",
            "sale-back-dated",
            "date < today",
            "earlier day",
        ),
        (
            "trade/online-seller",
            "online-seller.journal.limit",
            "> 2000.00",
            "2,000.00",
        ),
    ] {
        let rule = packs[pack]
            .iter()
            .find(|rule| rule.code == code)
            .unwrap_or_else(|| panic!("{pack} has no {code}"));
        assert!(
            rule.condition.contains(condition),
            "{code}: {}",
            rule.condition
        );
        assert!(
            rule.words
                .as_deref()
                .is_some_and(|said| said.contains(words)),
            "{code}: {:?}",
            rule.words
        );
    }
}

/// The versions that bring labels bring nothing else: every figure is counted as before. "Stock on hand" alone asks for other
/// days, as its version says.
#[test]
fn a_version_with_labels_counts_as_before() {
    for (before, after) in [
        ("domain/stock-1.3.toml", "domain/stock-1.4.toml"),
        ("domain/customers-1.1.toml", "domain/customers-1.2.toml"),
        (
            "trade/fashion-retail-1.0.toml",
            "trade/fashion-retail-1.1.toml",
        ),
    ] {
        let without = |path: &str| -> Vec<String> {
            std::fs::read_to_string(folder(path))
                .unwrap()
                .lines()
                .filter(|line| {
                    !["#", "label = ", "unit = ", "heads = ", "version = "]
                        .iter()
                        .any(|begins| line.starts_with(begins))
                })
                .map(|line| match line.split_once(", label = ") {
                    Some((grouping, _)) => format!("{grouping} }},"),
                    None => line.to_string(),
                })
                .collect()
        };
        let (mut was, is) = (without(before), without(after));
        if after == "domain/stock-1.4.toml" {
            let period = was
                .iter_mut()
                .find(|line| line.starts_with("period = "))
                .unwrap();
            assert_eq!(period, "period = \"2000-01-01..\"");
            *period = "period = \"last:90d\"".into();
            // and what is in stock keeps the places the goods have
            let whole = was
                .iter_mut()
                .find(|line| line.as_str() == "places = 0")
                .unwrap();
            *whole = "places = 4 # half a metre is half a metre, also in the sum".into();
        }
        if after == "trade/fashion-retail-1.1.toml" {
            // it changes a figure too, on purpose: what there was to sell (`the_stock_of_the_first_day_is_there_to_sell`)
            let of_it = |line: &String| {
                [
                    "sell_through",
                    "units_there",
                    "units_received",
                    "units_sold / ",
                    "+ units_sold",
                ]
                .iter()
                .any(|word| line.contains(word))
            };
            let left = |lines: &[String]| -> std::collections::BTreeSet<String> {
                lines.iter().filter(|line| !of_it(line)).cloned().collect()
            };
            assert_eq!(left(&was), left(&is), "{after}");
            continue;
        }
        assert_eq!(was, is, "{after}");
    }
}

/// The versions that bring the sentences bring nothing else: what the tests of the version before prove still holds.
#[test]
fn a_version_with_the_sentences_changes_nothing_else() {
    for (before, after) in [
        ("domain/sales-1.2.toml", "domain/sales-1.3.toml"),
        ("domain/stock-1.1.toml", "domain/stock-1.2.toml"),
        (
            "trade/online-seller-1.0.toml",
            "trade/online-seller-1.1.toml",
        ),
    ] {
        let without = |path: &str| -> Vec<String> {
            std::fs::read_to_string(folder(path))
                .unwrap()
                .lines()
                .filter(|line| {
                    !line.starts_with('#')
                        && !line.starts_with("words = ")
                        && !line.starts_with("version = ")
                })
                .map(str::to_string)
                .collect()
        };
        assert_eq!(without(before), without(after), "{after}");
    }
}
