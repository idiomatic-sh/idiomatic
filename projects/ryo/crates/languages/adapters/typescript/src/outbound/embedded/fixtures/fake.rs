//! A single inline script, used by walks that do not need a host parser.

use super::super::interface::EmbeddedOutboundPort;
use super::super::types::Markup;
use crate::domain::syntax::types::ScriptStretches;
use crate::domain::syntax::types::{Stretch, Written};
use ryo_language::Count;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;

/// Recognizes the fixture host and an optional typed script tag.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EmbeddedFake;

impl EmbeddedOutboundPort for EmbeddedFake {
    fn claims(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref().ends_with(".component") {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn blocks(&self, text: Markup<'_>, out: &mut ScriptStretches) {
        out.0.clear();
        for (tag, dialect) in [
            ("<script>", Written::Script),
            (r#"<script lang="ts">"#, Written::TypeScript),
        ] {
            if let Some(script) = text
                .0
                .strip_prefix(tag)
                .and_then(|body| body.strip_suffix("</script>"))
            {
                out.0.push(Stretch {
                    start: Count::from(tag.len()),
                    end: Count::from(tag.len() + script.len()),
                    written: dialect,
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
