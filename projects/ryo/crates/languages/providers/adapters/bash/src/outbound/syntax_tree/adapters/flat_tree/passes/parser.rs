//! Entry point and main continuation loop for the pure-Rust strictly iterative O(1)-stack Bash parser.

use super::super::schemas;
use super::super::types::{
    BashBytePos, BashBytes, FlatTreeStorage, ItemCount, ParseFailure, SliceIdx, SourcePos,
    SourceText,
};
use super::flatten;
use super::parser_core::BashParser;
use super::parser_frames::{CmdFrame, ParseFrame, StmtListReq, StmtStop};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::settings::Version;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::{EMPTY_KIND_MASK, KindMask};

/// Parse `source` directly into `storage.nodes`, `storage.tokens`, and `storage.comment_spans`.
pub(in super::super) fn parse_into(
    source: SourceText<'_>,
    version: Version,
    storage: &mut FlatTreeStorage<ParseFrame>,
) -> Result<KindMask, ParseFailure> {
    if u32::try_from(source.0.len()).is_err() {
        return Err(ParseFailure::Library);
    }
    let src_len = schemas::to_byte_pos(source.0.len());
    let est_nodes = (source.0.len() / 12_usize).max(16_usize);
    if storage.draft.capacity() < est_nodes {
        storage.draft.reserve(est_nodes);
    }
    if storage.frames.capacity() < 64_usize {
        storage.frames.reserve(64_usize);
    }

    let (root_draft, token_kinds) = {
        let mut parser = BashParser {
            source,
            bytes: BashBytes(source.0.as_bytes()),
            pos: SourcePos(0_usize),
            version,
            draft: &mut storage.draft,
            tokens: &mut storage.tokens,
            comment_spans: &mut storage.comment_spans,
            frames: &mut storage.frames,
            values: Vec::with_capacity(32_usize),
            heredocs: Vec::new(),
            heredoc_floor: SliceIdx(0_usize),
            token_kinds: EMPTY_KIND_MASK,
            non_arith_paren_until: SourcePos(0_usize),
            backtick_depth: ItemCount(0_u32),
            invariant_broken: Flag::Lowered,
        };
        let root = parser.alloc_node(Node::Program, BashBytePos(0_u32), src_len)?;
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: root,
            stop: StmtStop::Eof,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        parser.run_loop()?;
        if parser.invariant_broken == Flag::Raised {
            return Err(ParseFailure::Library);
        }
        (root, parser.token_kinds)
    };

    flatten::flatten_draft(
        &storage.draft,
        root_draft,
        &mut storage.nodes,
        &storage.tokens,
        src_len,
        token_kinds,
    )
}

impl BashParser<'_, '_> {
    /// Drive the strictly iterative continuation loop until `self.frames` is empty.
    fn run_loop(&mut self) -> Result<(), ParseFailure> {
        while let Some(frame) = self.frames.pop() {
            match frame {
                ParseFrame::Cmd(cmd) => self.step_cmd(cmd)?,
                ParseFrame::Compound(comp) => self.step_compound(comp)?,
                ParseFrame::Word(word) => self.step_word(word)?,
                ParseFrame::Arith(arith) => self.step_arith(arith)?,
                ParseFrame::Test(test) => self.step_test(test)?,
            }
        }
        Ok(())
    }
}
