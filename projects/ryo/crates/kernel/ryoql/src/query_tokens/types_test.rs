//! Every nominal query spelling round-trips its original UTF-8.
#[test]
fn every_written_name_lends_its_exact_utf8_spelling() {
    use crate::check::service::{observation_binding_name_text, observation_name_text};
    use crate::ryo_ql_syntax::{service::*, types::*};

    let word = "Django/Δ";
    macro_rules! twice {
        ($type:ty,$borrow:ident) => {{
            let name = <$type>::from(word.to_owned());
            assert_eq!(<&str>::from($borrow(&name)), word);
            assert_eq!(String::from(name), word);
        }};
    }
    twice!(QueryText, query_text_text);
    twice!(StepSpelling, step_spelling_text);
    twice!(WrittenRelation, written_relation_text);
    twice!(OperationName, operation_name_text);
    twice!(ArgumentName, argument_name_text);
    twice!(WrittenLiteral, written_literal_text);
    twice!(WordText, word_text_text);
    twice!(WrittenName, written_name_text);
    twice!(WrittenParameter, written_parameter_text);
    twice!(TypeName, type_name_text);
    twice!(crate::ObservationBindingName, observation_binding_name_text);
    twice!(crate::ObservationName, observation_name_text);
}
