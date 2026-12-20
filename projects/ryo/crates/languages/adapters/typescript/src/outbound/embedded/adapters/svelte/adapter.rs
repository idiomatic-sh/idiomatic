//! The svelte adapter: the instance and module `<script>` blocks of a `.svelte` file. Template expressions and styles are not read.
use super::constants::{
    EXTENSION, SVELTE_CLOSE, SVELTE_COMMENT_CLOSE, SVELTE_COMMENT_OPEN, SVELTE_LANG, SVELTE_OPEN,
    SVELTE_SELF_CLOSE, SVELTE_TAG_END, SVELTE_TSX, SVELTE_TYPESCRIPT,
};
use crate::domain::syntax::types::{Stretch, Written};
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::embedded::types::Markup;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;

/// Finds the script blocks of a `.svelte` file.
#[derive(Debug)]
pub(super) struct EmbeddedSvelteAdapter<I> {
    /// The kit selected at provider construction.
    instruments: I,
}

impl<I> EmbeddedSvelteAdapter<I>
where
    I: Instruments,
{
    /// Bind this adapter to the worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// The value of the `lang` attribute, however it is written: `lang="ts"`, `lang='ts'`, `lang=ts`, white space around the `=` allowed.
fn lang_of(attributes: Markup<'_>) -> Option<Markup<'_>> {
    let mut rest = attributes.0;
    while let Some((before, after)) = rest.split_once(SVELTE_LANG) {
        let named_alone = before.chars().next_back().is_none_or(char::is_whitespace);
        rest = after;
        if !named_alone {
            continue;
        }
        let Some(value) = after.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let mut characters = value.chars();
        return Some(Markup(match characters.next() {
            Some(quote @ ('"' | '\'')) => {
                characters.as_str().split(quote).next().unwrap_or_default()
            }
            Some(_) | None => value.split(char::is_whitespace).next().unwrap_or_default(),
        }));
    }
    None
}

/// The dialect a script tag's attributes name: `lang="tsx"` and `lang="ts"`, anything else is script.
fn dialect(attributes: Markup<'_>) -> Written {
    match lang_of(attributes).map(|lang| lang.0) {
        Some(SVELTE_TSX) => Written::Tsx,
        Some(SVELTE_TYPESCRIPT) => Written::TypeScript,
        Some(_) | None => Written::Script,
    }
}

impl<I: Instruments> EmbeddedOutboundPort for EmbeddedSvelteAdapter<I> {
    fn claims(&self, path: SourcePath<'_>) -> Recognition {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(EmbeddedSvelteAdapter.claims)
        )));
        let result = {
            if path.as_ref().ends_with(EXTENSION) {
                Recognition::Reads
            } else {
                Recognition::Declines
            }
        };
        self.instruments.leave(mark, &[]);
        result
    }

    fn blocks(
        &self,
        text: Markup<'_>,
        out: &mut crate::outbound::embedded::types::ScriptStretches,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(EmbeddedSvelteAdapter.blocks)
        )));
        {
            let source = text.0;
            out.clear();
            let mut at = 0;
            while let Some(offset) = source.get(at..).and_then(|tail| tail.find(SVELTE_OPEN)) {
                let tag = at + offset;
                at = tag + SVELTE_OPEN.len();
                let (Some(before), Some(rest)) = (source.get(..tag), source.get(at..)) else {
                    break;
                };
                let boundary =
                    rest.starts_with(char::is_whitespace) || rest.starts_with(SVELTE_TAG_END);
                let commented = before
                    .rfind(SVELTE_COMMENT_OPEN)
                    .and_then(|open| before.get(open..))
                    .is_some_and(|comment| !comment.contains(SVELTE_COMMENT_CLOSE));
                if !boundary || commented {
                    continue;
                }
                let Some((attributes, _)) = rest.split_once(SVELTE_TAG_END) else {
                    break;
                };
                let start = at + attributes.len() + SVELTE_TAG_END.len();
                at = start;
                if attributes.ends_with(SVELTE_SELF_CLOSE) {
                    continue;
                }
                let Some((script, _)) = source
                    .get(start..)
                    .and_then(|tail| tail.split_once(SVELTE_CLOSE))
                else {
                    break;
                };
                out.push(Stretch {
                    start: Count::from(start),
                    end: Count::from(start + script.len()),
                    written: dialect(Markup(attributes)),
                });
                at = start + script.len() + SVELTE_CLOSE.len();
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
