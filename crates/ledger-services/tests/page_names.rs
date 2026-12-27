//! What somebody typed, or copied from elsewhere, stands on a report's page (milestone M8): a name with signs nobody sees refuses no page.

use ledger_services::exports::page::page;
use ledger_services::exports::pdf::Fonts;
use serde_json::json;

/// A bell, an escape and a null came along with a copied name: each is a blank, and the name stands there.
#[test]
fn a_sign_nobody_sees_is_a_blank() {
    let file = "LedgerTestSans-Regular.ttf";
    let path = format!("{}/tests/fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
    let fonts = Fonts::new(vec![(file.to_string(), std::fs::read(path).unwrap())]).unwrap();
    let status = json!({"business": {"name": "Bugis Shoes", "utc_offset": "+08:00"}});
    let answer = |name: &str| {
        json!({"subject": "journal_line", "as_of": "2026-12-12T13:57:00Z", "more": false, "row_count": 1,
               "period": {"from": "2026-11-01", "to": "2026-11-30"}, "filters": [], "notes": [],
               "columns": ["item", "on_hand_end"], "measures": [{"code": "on_hand_end", "version": 1, "value": "quantity"}],
               "names": {"item": {"SHIRT-1": name}}, "rows": [{"item": "SHIRT-1", "on_hand_end": "3.0000"}]})
    };
    let plain = page(&fonts, &status, &answer("Linen shirt")).unwrap();
    let typed = page(&fonts, &status, &answer("Linen\u{7}\u{1b}shirt\u{0}")).unwrap();
    // the same page, but for its number, which is a digest of the answer
    assert_eq!(typed.len(), plain.len());
}
