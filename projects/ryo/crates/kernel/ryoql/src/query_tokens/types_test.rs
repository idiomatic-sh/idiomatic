//! Every nominal query spelling round-trips its original UTF-8.
use super::types::*;
use crate::check::types::ObservationBindingName;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::RefusalMessage;
#[test]
fn every_written_name_lends_its_exact_utf8_spelling() {
    fn round_trip<T>()
    where
        T: From<String> + AsRef<str>,
        String: From<T>,
    {
        let word = "Django/Δ";
        let name = T::from(word.to_owned());
        let view = <&str>::from(QueryView::from(name.as_ref()));
        assert_eq!(view, word);
        assert!(std::ptr::eq(view, name.as_ref()));
        let bytes = view.as_ptr();
        let owned = String::from(name);
        assert_eq!(owned, word);
        assert_eq!(owned.as_ptr(), bytes);
    }

    round_trip::<QueryText>();
    round_trip::<StepSpelling>();
    round_trip::<WrittenRelation>();
    round_trip::<OperationName>();
    round_trip::<ArgumentName>();
    round_trip::<WrittenLiteral>();
    round_trip::<WordText>();
    round_trip::<WrittenName>();
    round_trip::<WrittenParameter>();
    round_trip::<TypeName>();
    round_trip::<ObservationBindingName>();
    round_trip::<ObservationName>();
}

#[test]
fn refusal_text_borrows_and_transfers_the_original_bytes() {
    let text = "Δ is not a step";
    let refusal = RefusalMessage::from(text.to_owned());
    assert_eq!(refusal.as_ref(), text);
    assert_eq!(refusal.to_string(), text);
    let bytes = refusal.as_ref().as_ptr();
    let owned = String::from(refusal);
    assert_eq!(owned, text);
    assert_eq!(owned.as_ptr(), bytes);
}
