//! Implementation of `Decorations`: reads arguments passed by a TypeScript decorator.

use super::interface::Decorations;
use crate::domain::file_view::interface::FileView;
use ryo_language::Integer;

use crate::domain::file_view::types::{SyntaxReaders, TypeScriptFile};
use crate::domain::name_facts::constants::{
    BLOCK_COMMENT, BLOCK_END, CLOSE_PARAMETERS, LINE_COMMENT, OPEN_PARAMETERS,
};
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{ByteSlice, Offset, Position, Symbol};

/// Whole-file decorates writer and its syntax readers.
#[derive(Debug)]
pub(crate) struct DecorationsService<I, N, S, V> {
    /// Worker recorder.
    instruments: I,
    /// Name, syntax and file operations selected together at link time.
    readers: SyntaxReaders<N, S, V>,
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView>
    DecorationsService<I, N, S, V>
{
    /// Bind the reader to the selected worker and its dependencies.
    pub(crate) const fn new(instruments: I, readers: SyntaxReaders<N, S, V>) -> Self {
        Self {
            instruments,
            readers,
        }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView> Decorations
    for DecorationsService<I, N, S, V>
{
    fn decorates_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::DecoratesRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DecorationsService.decorates_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.readers.syntax.word_sink(words, &mut word_buf);
            for at in self
                .readers
                .views
                .of_kinds(file, &[Kind::Node(Node::Decorator)])
            {
                let declaration = self.readers.syntax.parent(file, at);
                rows.write(ryo_language::DecoratesRow {
                    occurrence: self.readers.views.node_cell(file, at),
                    declaration: self.readers.views.node_cell(file, declaration),
                    ordinal: Integer::from(
                        i64::try_from(
                            self.readers
                                .names
                                .nodes(file, declaration)
                                .take_while(|child| *child != at)
                                .filter(|child| {
                                    self.readers.syntax.kind(file, *child)
                                        == Kind::Node(Node::Decorator)
                                })
                                .count(),
                        )
                        .unwrap_or(i64::MAX),
                    ),
                    target: self.readers.names.target(file, &mut words, at),
                    arguments: self.arguments(file, &mut words, at),
                    file: file.file,
                    span: self.readers.views.span_at(file, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn arguments(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        let call = self.readers.names.nodes(tree, at).find(|child| {
            self.readers.syntax.kind(tree, *child) == Kind::Node(Node::CallExpression)
        });
        let between = call.and_then(|call| {
            let mut parts = self.readers.names.nodes(tree, call);
            let callee = parts.next()?;
            let mut after = self.readers.syntax.end_of(tree, callee);
            if let Some(generic) = parts.next()
                && self.readers.syntax.kind(tree, generic)
                    == Kind::Node(Node::TSTypeParameterInstantiation)
            {
                after = self.readers.syntax.end_of(tree, generic);
            }
            let close = usize::try_from(u32::from(self.readers.syntax.end_of(tree, call)))
                .unwrap_or(usize::MAX)
                .checked_sub(1)?;
            let from = usize::try_from(u32::from(after)).unwrap_or(usize::MAX);
            let bytes = <&[u8]>::from(tree.source);
            if bytes.get(close) != CLOSE_PARAMETERS.as_bytes().first() {
                return None;
            }
            let open = usize::try_from(u32::from(open_parenthesis(ByteSlice::from(
                bytes.get(from..close)?,
            ))?))
            .unwrap_or(usize::MAX)
            .checked_add(from)?;
            Some((
                Offset::from(u32::try_from(open.checked_add(1)?).unwrap_or(u32::MAX)),
                Offset::from(u32::try_from(close).unwrap_or(u32::MAX)),
            ))
        });
        let begun = self.readers.syntax.begin_name(symbols);
        if let Some((from, to)) = between {
            self.readers
                .syntax
                .push_span(symbols, tree.source, from, to);
        }
        self.readers.syntax.end_name(symbols, begun)
    }
}

/// Byte offset of the first non-comment `(` in `bytes`.
fn open_parenthesis(bytes: ByteSlice<'_>) -> Option<Offset> {
    let raw = <&[u8]>::from(bytes);
    let mut at = 0;
    while at < raw.len() {
        let rest = raw.get(at..)?;
        if let Some(inside) = rest.strip_prefix(BLOCK_COMMENT.as_bytes()) {
            let end = inside
                .windows(BLOCK_END.len())
                .position(|pair| pair == BLOCK_END.as_bytes())?;
            at += BLOCK_COMMENT.len() + end + BLOCK_END.len();
        } else if let Some(inside) = rest.strip_prefix(LINE_COMMENT.as_bytes()) {
            at += LINE_COMMENT.len() + inside.iter().position(|each| *each == b'\n')? + 1;
        } else if rest.starts_with(OPEN_PARAMETERS.as_bytes()) {
            return Some(Offset::from(u32::try_from(at).unwrap_or(u32::MAX)));
        } else {
            at += 1;
        }
    }
    None
}
