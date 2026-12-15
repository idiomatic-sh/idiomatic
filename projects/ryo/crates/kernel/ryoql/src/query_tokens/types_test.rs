//! Every nominal query spelling round-trips its original UTF-8.
use crate::check::service::{observation_binding_name_text, observation_name_text};
use crate::ryo_ql_syntax::service::*;
use crate::{QueryView, RefusalMessage};
#[test]
fn every_written_name_lends_its_exact_utf8_spelling() {
    fn round_trip<T>(borrow: fn(&T) -> QueryView<'_>)
    where
        T: From<String> + AsRef<str>,
        String: From<T>,
    {
        let word = "Django/Δ";
        let name = T::from(word.to_owned());
        let view = <&str>::from(borrow(&name));
        assert_eq!(view, word);
        assert!(std::ptr::eq(view, name.as_ref()));
        let bytes = view.as_ptr();
        let owned = String::from(name);
        assert_eq!(owned, word);
        assert_eq!(owned.as_ptr(), bytes);
    }

    round_trip(query_text_text);
    round_trip(step_spelling_text);
    round_trip(written_relation_text);
    round_trip(operation_name_text);
    round_trip(argument_name_text);
    round_trip(written_literal_text);
    round_trip(word_text_text);
    round_trip(written_name_text);
    round_trip(written_parameter_text);
    round_trip(type_name_text);
    round_trip(observation_binding_name_text);
    round_trip(observation_name_text);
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
