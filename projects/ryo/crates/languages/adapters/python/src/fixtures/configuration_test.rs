//! Declared target selection is fixture setup, never a production source directive.

use super::select;
use crate::fixtures::contract::{QuietKit, SelectedFixture};
use ryo_language::Connected as _;

#[test]
fn malformed_and_unsupported_declarations_fail_without_a_default() {
    for text in [
        "# parse_options: not-json\nx = 1\n",
        "# parse_options: []\nx = 1\n",
        "# parse_options: {\"target-version\":\"3.13\",\"target-version\":\"3.14\"}\n",
        "# parse_options: {\"target-version\": null}\n",
        "# parse_options: {\"target-version\": 313}\n",
        "# parse_options: {\"target-version\": \"9.9\"}\n",
        "# parse_options {\"target-version\": \"3.13\"}\n",
        "# parse_options: {}\n# parse_options: {}\n",
    ] {
        let Err(err) = select(text, QuietKit) else {
            panic!("malformed parse_options must be rejected: {text}");
        };
        assert!(
            !err.is_empty(),
            "rejection must carry a diagnostic for {text}"
        );
    }
    for text in ["x = 1\n", "# parse_options: {}\nx = 1\n"] {
        assert!(
            matches!(select(text, QuietKit), Ok(SelectedFixture::Inherit)),
            "absent target must return Inherit for {text:?}"
        );
    }
}

#[test]
fn every_pinned_target_has_an_explicit_configuration() {
    for minor in 7_u8..=15_u8 {
        let source = format!("# parse_options: {{\"target-version\": \"3.{minor}\"}}\n");
        match select(&source, QuietKit) {
            Ok(SelectedFixture::Configured(selected)) => {
                assert_eq!(
                    <&str>::from(selected.language.walk().configuration_identity()),
                    format!("python-target=3.{minor}")
                );
            }
            Ok(SelectedFixture::Inherit) => panic!("expected explicit target for 3.{minor}"),
            Err(error) => panic!("expected valid target for 3.{minor}, got {error}"),
        }
    }
}
