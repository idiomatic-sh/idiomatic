//! Implementation of `ConstraintsServicePort`: classifies Go `//go:build` and `// +build` build constraint lines.

use super::constants::{
    GO_BUILD, GO_BUILD_KIND, NEWLINE, PLUS_BUILD, SLASH_SLASH, SLASH_STAR, STAR_SLASH,
};
use super::interface::ConstraintsServicePort;
use super::types::{At, BlockComment, Constraint, ConstraintBytes, Content, Ending};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::syntax::service::{end_at, start_at};
use ryo_language::{NameText, Position};

/// Classifies build constraints for the worker.
pub(super) struct ConstraintsService<I, N> {
    /// Worker recorder.
    instruments: I,
    /// Assign IDs for build constraints.
    names: N,
}

impl<I: ryo_language::Instruments, N: crate::domain::go_names::interface::GoNamesServicePort>
    ConstraintsService<I, N>
{
    /// Bind before projecting any files.
    pub(super) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }
}

/// `text` without the white space at its ends, as Go's `bytes.TrimSpace` and `strings.TrimSpace` read it.
fn trimmed(text: ConstraintBytes<'_>) -> ConstraintBytes<'_> {
    let text = text.0;
    let mut start = 0;
    for chunk in text.utf8_chunks() {
        let valid = chunk.valid();
        let kept = valid.trim_start_matches(char::is_whitespace);
        start += valid.len() - kept.len();
        if !kept.is_empty() || !chunk.invalid().is_empty() {
            break;
        }
    }
    let rest = text.get(start..).unwrap_or_default();
    let end = rest.utf8_chunks().last().map_or(0, |chunk| {
        if chunk.invalid().is_empty() {
            let valid = chunk.valid();
            valid.len() - valid.trim_end_matches(char::is_whitespace).len()
        } else {
            0
        }
    });
    ConstraintBytes(rest.get(..rest.len() - end).unwrap_or_default())
}

/// Whether `rest`, what follows the word of a constraint, ends the word: nothing follows it, or white space does.
fn ending(rest: ConstraintBytes<'_>) -> Ending {
    if rest.0.is_empty() || trimmed(rest).0.len() < rest.0.len() {
        Ending::Ends
    } else {
        Ending::Continues
    }
}

/// What `line` holds once its comments are left out: a line that holds code ends the header.
fn content(line: ConstraintBytes<'_>, block: &mut BlockComment) -> Content {
    let mut line = line.0;
    while !line.is_empty() {
        if *block == BlockComment::Open {
            let Some(close) = line
                .windows(STAR_SLASH.len())
                .position(|each| each == STAR_SLASH)
            else {
                return Content::Comments;
            };
            *block = BlockComment::Closed;
            line = trimmed(ConstraintBytes(
                line.get(close + STAR_SLASH.len()..).unwrap_or_default(),
            ))
            .0;
        } else if line.starts_with(SLASH_SLASH.as_bytes()) {
            return Content::Comments;
        } else if let Some(rest) = line.strip_prefix(SLASH_STAR) {
            *block = BlockComment::Open;
            line = trimmed(ConstraintBytes(rest)).0;
        } else {
            return Content::Code;
        }
    }
    Content::Comments
}

impl<I: ryo_language::Instruments, N: crate::domain::go_names::interface::GoNamesServicePort>
    ConstraintsServicePort for ConstraintsService<I, N>
{
    fn written(&self, line: ConstraintBytes<'_>) -> Constraint {
        let line = trimmed(line).0;
        if let Some(rest) = line.strip_prefix(GO_BUILD.as_bytes())
            && ending(ConstraintBytes(rest)) == Ending::Ends
        {
            return Constraint::GoBuild;
        }
        if let Some(comment) = line.strip_prefix(SLASH_SLASH.as_bytes())
            && let Some(rest) = trimmed(ConstraintBytes(comment))
                .0
                .strip_prefix(PLUS_BUILD.as_bytes())
            && ending(ConstraintBytes(rest)) == Ending::Ends
        {
            return Constraint::PlusBuild;
        }
        Constraint::Other
    }

    fn constraint(&self, source: ConstraintBytes<'_>, start: At) -> Constraint {
        let bytes = source.0;
        let (mut offset, mut ended, mut block) = (0, false, BlockComment::Closed);
        let mut found = Constraint::Other;
        while offset < bytes.len() {
            let rest = bytes.get(offset..).unwrap_or_default();
            let length = rest
                .iter()
                .position(|each| *each == NEWLINE)
                .unwrap_or(rest.len());
            let raw = rest.get(..length).unwrap_or_default();
            let line_start = offset;
            offset += length + 1;
            let line = trimmed(ConstraintBytes(raw)).0;
            if line.is_empty() && !ended {
                if found == Constraint::PlusBuild {
                    return found;
                }
                continue;
            }
            if !line.starts_with(SLASH_SLASH.as_bytes()) {
                ended = true;
            }
            if (line_start..offset).contains(&start.0) {
                let before = raw.get(..start.0 - line_start).unwrap_or_default();
                if block == BlockComment::Open || !trimmed(ConstraintBytes(before)).0.is_empty() {
                    return Constraint::Other;
                }
                match self.written(ConstraintBytes(line)) {
                    Constraint::GoBuild => return Constraint::GoBuild,
                    Constraint::PlusBuild => found = Constraint::PlusBuild,
                    Constraint::Other => return Constraint::Other,
                }
            }
            if content(ConstraintBytes(line), &mut block) == Content::Code {
                return Constraint::Other;
            }
        }
        Constraint::Other
    }

    fn kind_of(&self, constraint: Constraint) -> NameText<'static> {
        match constraint {
            Constraint::GoBuild => NameText::from(GO_BUILD_KIND),
            Constraint::PlusBuild => NameText::from(PLUS_BUILD),
            Constraint::Other => NameText::default(),
        }
    }

    fn argument<'a>(&self, line: NameText<'a>) -> NameText<'a> {
        let line = <&str>::from(line).trim();
        let rest = line.strip_prefix(GO_BUILD).or_else(|| {
            line.strip_prefix(SLASH_SLASH)
                .unwrap_or(line)
                .trim_start()
                .strip_prefix(PLUS_BUILD)
        });
        rest.map_or_else(NameText::default, |argument| {
            NameText::from(argument.trim())
        })
    }

    fn constraint_at(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Constraint {
        let (start, end) = (
            usize::try_from(u32::from(start_at(tree, at))).unwrap_or(usize::MAX),
            usize::try_from(u32::from(end_at(tree, at))).unwrap_or(usize::MAX),
        );
        let source = <&[u8]>::from(tree.source);
        let text = ConstraintBytes(source.get(start..end).unwrap_or_default());
        if self.written(text) == Constraint::Other {
            return Constraint::Other;
        }
        self.constraint(ConstraintBytes(source), At(start))
    }

    fn directive_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = ryo_language::DirectiveRow> + 'a {
        use crate::domain::syntax::service::{kind_bits, span_of, written};
        use crate::domain::syntax::types::Kind;
        use crate::domain::tokens::types::Token;
        use ryo_language::TreeRead as _;
        let measurement = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DirectiveWriter.directive_rows)
        )));
        tree.table
            .ids_of_kind(kind_bits(Kind::Token(Token::Comment)))
            .iter()
            .filter_map(move |&at| {
                let _span = &measurement;
                if self.constraint_at(tree, at) == Constraint::Other {
                    return None;
                }
                // Check placement on source bytes, then derive both fields from the token text.
                let line = written(tree, at).0;
                let kind = self.written(ConstraintBytes(line.as_bytes()));
                Some(ryo_language::DirectiveRow {
                    file: tree.file,
                    span: span_of(tree, at),
                    kind: self.names.named(words, self.kind_of(kind)),
                    text: self.names.named(words, self.argument(NameText::from(line))),
                })
            })
    }
}
