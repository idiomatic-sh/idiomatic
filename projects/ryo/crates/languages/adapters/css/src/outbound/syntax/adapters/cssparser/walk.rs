//! The file tree the walk writes: the tree of the writer's callbacks and tokens, numbered as the engine's tree numbers it. The role
//! of a part of a declaration (its name, its value, its `!important`) is known only when the declaration ends, so what a declaration
//! holds is kept in reusable buffers until it closes and written then, each part in its role.

use super::constants::EMPTY;
use super::types::HoldState;
use super::writer::Out;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{
    DeclPart, Decodings, HeldOp, OpIndex, TextBuffer, TextIndex, TextRange,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{
    ColonPresence, Field, Importance, Kind, NamePresence, Word, WordPosition, WordTotal,
};
use crate::domain::syntax::{interface::Declarations, service::kind_bits};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileTreeWriter, NameText, Offset, TreeWrite as _};

/// Reusable declaration-buffering slices borrowed from `ParseBuffers`.
pub(super) struct HeldBuffers<'a> {
    /// Buffered operations inside the currently open declaration.
    pub(super) ops: &'a mut Vec<HeldOp>,
    /// Concatenated decoded token text for buffered declarations.
    pub(super) text: &'a mut TextBuffer,
    /// Top-level non-trivia parts of the declaration being flushed.
    pub(super) parts: &'a mut Vec<DeclPart>,
    /// Per-op field roles indexed by `place` in `ops`.
    pub(super) roles: &'a mut Vec<Field>,
}

/// The tree written into the builder of a file's tree.
pub(super) struct CssTokenWriter<'b, 'w, 't, 'd, I, V, G> {
    /// Records decoded tokens on the selected file view.
    view: &'b V,
    /// Reader for buffered declaration roles.
    grammar: &'b G,
    /// What the tree is written through.
    pub(super) builder: &'b mut FileTreeWriter<'w, I>,
    /// The bytes of the file, which a token's text is read from.
    text: ByteSlice<'t>,
    /// How many diagnostics have been recorded for the file.
    pub(super) said: Count,
    /// Whether a declaration is currently open and buffering operations.
    holding: HoldState,
    /// Number of nested nodes open inside the buffered declaration.
    held_depth: Count,
    /// Reusable declaration buffering storage.
    held: HeldBuffers<'d>,
    /// What the library decoded of the tokens, kept beside the tree.
    decodings: &'d mut Decodings,
}

/// Returns the UTF-8 text of `from..to` in `text`, or empty when out of range / non-UTF-8.
fn spelled_slice(text: ByteSlice<'_>, from: Offset, to: Offset) -> NameText<'_> {
    text.row_text(from, to)
}

/// Builds a `Word` view for `part` using `source` and `held_text`.
fn word_of<'a>(source: ByteSlice<'a>, held_text: &'a TextBuffer, part: DeclPart) -> Word<'a> {
    let spelled = if part.from == Offset::from(0_u32) && part.to == Offset::from(0_u32) {
        NameText::from(EMPTY)
    } else {
        spelled_slice(source, part.from, part.to)
    };
    let decoded = part
        .decoded
        .and_then(|range| held_text.0.get(range.start.0..range.end.0))
        .map(NameText::from);
    Word {
        kind: part.kind,
        spelled,
        decoded,
    }
}

impl<'b, 'w, 't, 'd, I: ryo_language::Instruments, V: FileView, G: Declarations>
    CssTokenWriter<'b, 'w, 't, 'd, I, V, G>
{
    /// A tree written through `builder`, whose stylesheet node is open, over the bytes `text` of the file.
    pub(super) fn new(
        view: &'b V,
        grammar: &'b G,
        builder: &'b mut FileTreeWriter<'w, I>,
        text: ByteSlice<'t>,
        decodings: &'d mut Decodings,
        held: HeldBuffers<'d>,
    ) -> Self {
        held.ops.clear();
        held.text.0.clear();
        held.parts.clear();
        held.roles.clear();
        Self {
            view,
            grammar,
            builder,
            text,
            said: Count::from(0_usize),
            holding: HoldState::Direct,
            held_depth: Count::from(0_usize),
            held,
            decodings,
        }
    }

    /// Collects the top-level non-trivia parts of the buffered declaration and assigns their field roles.
    fn assign_roles(&mut self) {
        let mut depth = 0_usize;
        self.held.parts.clear();
        for (place, op) in self.held.ops.iter().enumerate() {
            match *op {
                HeldOp::Enter(kind, _) => {
                    if depth == 0 {
                        self.held.parts.push(DeclPart {
                            place: OpIndex(place),
                            kind,
                            from: Offset::from(0_u32),
                            to: Offset::from(0_u32),
                            decoded: None,
                        });
                    }
                    depth += 1;
                }
                HeldOp::Leave(_) => depth = depth.saturating_sub(1),
                HeldOp::Token(kind, from, to, decoded) => {
                    if depth == 0
                        && !matches!(
                            kind,
                            Kind::Token(Token::Whitespace) | Kind::Extra(Extra::Comment)
                        )
                    {
                        self.held.parts.push(DeclPart {
                            place: OpIndex(place),
                            kind,
                            from,
                            to,
                            decoded,
                        });
                    }
                }
            }
        }
        let word_count = WordTotal(self.held.parts.len());
        let name = if self
            .held
            .parts
            .first()
            .is_some_and(|part| part.kind == Kind::Token(Token::Ident))
        {
            NamePresence::Present
        } else {
            NamePresence::Absent
        };
        let colon = if self
            .held
            .parts
            .get(1)
            .is_some_and(|part| part.kind == Kind::Token(Token::Colon))
        {
            ColonPresence::Present
        } else {
            ColonPresence::Absent
        };
        let importance = if let [.., bang, word] = self.held.parts.as_slice() {
            self.grammar.is_important_pair(
                word_of(self.text, self.held.text, *bang),
                word_of(self.text, self.held.text, *word),
            )
        } else {
            Importance::Regular
        };
        self.held.roles.clear();
        self.held.roles.resize(self.held.ops.len(), Field::None);
        for (word_idx, part) in self.held.parts.iter().enumerate() {
            if let Some(slot) = self.held.roles.get_mut(part.place.0) {
                *slot = self.grammar.declaration_word_field(
                    WordPosition(word_idx),
                    word_count,
                    name,
                    colon,
                    importance,
                );
            }
        }
    }

    /// Writes what a closed declaration held, each of its parts in its role, and closes it at `at`.
    fn flush(&mut self, at: Offset) {
        self.assign_roles();
        for (place, op) in self.held.ops.iter().enumerate() {
            let field = self
                .grammar
                .field_bits(self.held.roles.get(place).copied().unwrap_or(Field::None));
            match *op {
                HeldOp::Enter(kind, start) => {
                    self.builder.enter_node(kind_bits(kind), field, start);
                }
                HeldOp::Leave(end) => self.builder.leave_node(end),
                HeldOp::Token(kind, from, to, None) => {
                    self.builder.token(kind_bits(kind), field, from, to);
                }
                HeldOp::Token(kind, from, to, Some(range)) => {
                    self.builder.token(kind_bits(kind), field, from, to);
                    if let Some(decoded) = self.held.text.0.get(range.start.0..range.end.0) {
                        self.view
                            .record(self.decodings, from, to, NameText::from(decoded));
                    }
                }
            }
        }
        self.held.ops.clear();
        self.held.text.0.clear();
        self.builder.leave_node(at);
    }
}

impl<I: ryo_language::Instruments, V: FileView, G: Declarations> Out
    for CssTokenWriter<'_, '_, '_, '_, I, V, G>
{
    fn enter(&mut self, kind: Kind, at: Offset) {
        if self.holding == HoldState::Buffering {
            self.held.ops.push(HeldOp::Enter(kind, at));
            self.held_depth = Count::from(usize::from(self.held_depth).saturating_add(1));
            return;
        }
        self.builder
            .enter_node(kind_bits(kind), self.grammar.field_bits(Field::None), at);
        if kind == Kind::Node(Node::Declaration) {
            self.holding = HoldState::Buffering;
            self.held_depth = Count::from(0_usize);
            self.held.ops.clear();
            self.held.text.0.clear();
        }
    }

    fn leave(&mut self, at: Offset) {
        if self.holding == HoldState::Buffering {
            let depth = usize::from(self.held_depth);
            if depth > 0 {
                self.held.ops.push(HeldOp::Leave(at));
                self.held_depth = Count::from(depth.saturating_sub(1));
            } else {
                self.holding = HoldState::Direct;
                self.flush(at);
            }
            return;
        }
        self.builder.leave_node(at);
    }

    fn token(&mut self, kind: Kind, from: Offset, to: Offset, decoded: Option<NameText<'_>>) {
        if self.holding == HoldState::Buffering {
            let range = decoded.map(|text| {
                let start_idx = TextIndex(self.held.text.0.len());
                self.held.text.0.push_str(<&str>::from(text));
                TextRange {
                    start: start_idx,
                    end: TextIndex(self.held.text.0.len()),
                }
            });
            self.held.ops.push(HeldOp::Token(kind, from, to, range));
            return;
        }
        let field = self.grammar.field_bits(Field::None);
        self.builder.token(kind_bits(kind), field, from, to);
        if let Some(text) = decoded {
            self.view.record(self.decodings, from, to, text);
        }
    }

    fn diagnose(&mut self, message: NameText<'_>, from: Offset, to: Offset) {
        self.builder.diagnose(from, to, message);
        self.said = Count::from(usize::from(self.said).saturating_add(1));
    }
}
