//! A single inline script, used by walks that do not need a host parser.

use super::super::interface::EmbeddedOutboundPort;
use super::super::types::{Block, BlockLanguage, Blocks, Markup, Start};
use ryo_language::{Recognition, SourcePath};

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

    fn blocks<'a>(&self, text: Markup<'a>) -> Blocks<'a> {
        let mut blocks = Vec::new();
        for (tag, dialect) in [
            ("<script>", BlockLanguage::Script),
            (r#"<script lang="ts">"#, BlockLanguage::TypeScript),
        ] {
            if let Some(script) = text
                .0
                .strip_prefix(tag)
                .and_then(|body| body.strip_suffix("</script>"))
            {
                blocks.push(Block {
                    start: Start(tag.len()),
                    text: Markup(script),
                    dialect,
                });
            }
        }
        Blocks(blocks)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
