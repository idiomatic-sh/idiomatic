//! Explicit O(1)-stack iterative parser continuation frames and policies for Elixir.

use crate::schema::{BindingPower, ExDraftNodeId};
use crate::syntax::ElixirNodeKind;

/// Whether a trailing `do ... end` block attaches to the current call or defers to an outer call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirDoBlockPolicy {
    /// A trailing `do ... end` block attaches directly to this call.
    Allow,
    /// Inside parenless call arguments: defer `do ... end` to the enclosing outer call.
    DeferToOuter,
}

/// Whether a parenless call may consume comma-separated arguments, a single arg, or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirCommaPolicy {
    /// Statement / block / assignment RHS: parenless calls may take comma-separated arguments.
    AllowCommas,
    /// Inside lists, tuples, maps, parenthesized calls, or outer parenless args: max one arg.
    SingleArgOnly,
    /// Inside `%StructMod{...}` header: disallow parenless calls so `{` opens the struct map.
    NoParenless,
}

/// Enclosing block container kind for [`ElixirParseFrame::BlockSeq`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirBlockKind {
    /// Root `source` file ending at `Eof`.
    Source,
    /// Main body of `do ... end` (may transition to `else`/`rescue`/`catch`/`after` before `end`).
    DoBlock,
    /// `else`, `rescue`, `catch`, or `after` clause block inside a `do_block`.
    SubBlock,
    /// `fn ... end` anonymous function body.
    AnonFn,
    /// Parenthesized `(...)` block expression.
    ParenBlock,
    /// String/charlist/sigil `#{...}` interpolation body.
    Interpolation,
    /// Right-hand body of a `stab_clause` stopping at the next stab clause or block terminator.
    StabBody(ElixirStabOwner),
}

/// Statement-separator state inside [`ElixirParseFrame::BlockSeq`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirSepState {
    /// Beginning of a block sequence (no prior item has completed yet).
    Start,
    /// Immediately after one statement or clause completed; next item requires `;` or newline.
    AfterItem,
}

/// Whether a `stab_clause` argument list was written bare (`a, b ->`) or parenthesized (`(a, b) ->`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirStabArgsForm {
    /// Unparenthesized stab arguments (`a, b [when guard] ->`).
    Bare,
    /// Parenthesized stab arguments (`(a, b) [when guard] ->`).
    Parenthesized,
}

/// Enclosing construct owning a `stab_clause` body (determines which tokens end the body).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirStabOwner {
    /// Inside `do_block` or `else`/`rescue`/`catch`/`after` sub-block.
    DoOrSub,
    /// Inside `fn ... end`.
    AnonFn,
    /// Inside parenthesized `(...)`.
    ParenBlock,
}

/// Enclosing container kind for comma-separated item lists ([`ElixirParseFrame::ItemList`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirListKind {
    /// List literal `[...]`.
    List,
    /// Tuple literal `{...}`.
    Tuple,
    /// Bitstring literal `<<...>>`.
    Bitstring,
    /// Map or struct content `%{...}` / `%Mod{...}`.
    MapContent,
    /// Parenthesized call arguments `foo(...)`.
    ParenArgs,
    /// Parenless call arguments `foo a, b`.
    ParenlessArgs,
    /// Single-argument parenless call inside comma-delimited containers (`[foo 1, bar 2]`).
    ParenlessSingleArg,
    /// Trailing keyword pairs after `|` in `[h | a: 1, b: 2]` or `%{m | a: 1, b: 2}`.
    BarKeywords,
    /// Unparenthesized stab-clause LHS arguments `a, b ->`.
    StabArgs,
    /// Parenthesized stab-clause LHS arguments `(a, b) ->`.
    StabParenArgs,
}

/// Active item-list cursor state bundled on `ItemList` / `ItemListAfter` frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElixirListCursor {
    /// Draft index of the enclosing container.
    pub(crate) container: ExDraftNodeId,
    /// Draft index of the last direct child linked onto `container`, or `ExDraftNodeId::NONE`.
    pub(crate) last_child: ExDraftNodeId,
    /// Active trailing `ElixirNodeKind::Keywords` container, or `ExDraftNodeId::NONE`.
    pub(crate) kw_node: ExDraftNodeId,
    /// Last `ElixirNodeKind::Pair` linked onto `kw_node`, or `ExDraftNodeId::NONE`.
    pub(crate) kw_last: ExDraftNodeId,
    /// Container kind and delimiter rules.
    pub(crate) kind: ElixirListKind,
}

/// Whether a quoted literal is a string, charlist, quoted atom, or sigil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirQuotedLitKind {
    /// Double-quoted `ElixirNodeKind::String` (may upgrade to `ElixirNodeKind::QuotedKeyword`).
    String,
    /// Single-quoted `ElixirNodeKind::Charlist` (may upgrade to `ElixirNodeKind::QuotedKeyword`).
    Charlist,
    /// `ElixirNodeKind::QuotedAtom` (`:"..."` or `:'...'`).
    QuotedAtom,
    /// `ElixirNodeKind::Sigil` (`~x/.../`).
    Sigil,
}

/// One iterative continuation frame on `ElixirParserStorage::frames` (strictly O(1) Rust call stack).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirParseFrame {
    /// Parse the next statement or stab clause into `container`.
    BlockSeq {
        /// Draft index of the container node (`Source`, `DoBlock`, `Body`, etc.).
        container: ExDraftNodeId,
        /// Draft index of the most recently linked child, or `ExDraftNodeId::NONE`.
        last_child: ExDraftNodeId,
        /// Sequence termination and stab-clause container kind.
        kind: ElixirBlockKind,
        /// Whether a statement separator (`;` or newline) is required before the next item.
        sep: ElixirSepState,
    },
    /// Resume `BlockSeq` after one child statement or clause pushed onto `values`.
    BlockSeqAfter {
        /// Draft index of the container node (`Source`, `DoBlock`, `Body`, etc.).
        container: ExDraftNodeId,
        /// Draft index of the most recently linked child, or `ExDraftNodeId::NONE`.
        last_child: ExDraftNodeId,
        /// Sequence termination and stab-clause container kind.
        kind: ElixirBlockKind,
    },
    /// Parse a `stab_clause` after its LHS `arguments` node completes on `values`.
    StabAfterArgs {
        /// Draft index of the `ElixirNodeKind::StabClause`.
        stab: ExDraftNodeId,
        /// Enclosing construct owning this stab clause.
        owner: ElixirStabOwner,
        /// Whether the LHS argument list was bare or parenthesized.
        form: ElixirStabArgsForm,
    },
    /// Parse a parameterless `stab_clause` (`-> body`) directly into its body.
    StabAfterEmptyArgs {
        /// Draft index of the `ElixirNodeKind::StabClause`.
        stab: ExDraftNodeId,
        /// Enclosing construct owning this stab clause.
        owner: ElixirStabOwner,
    },
    /// Finish `BinaryOperator(When)` on a `stab_clause` LHS after its guard expression completes.
    StabAfterGuard {
        /// Draft index of the `ElixirNodeKind::StabClause`.
        stab: ExDraftNodeId,
        /// Draft index of the `ElixirNodeKind::Arguments` left operand of `when`.
        args: ExDraftNodeId,
        /// Enclosing construct owning this stab clause.
        owner: ElixirStabOwner,
    },
    /// Finish a `stab_clause` after its `ElixirNodeKind::Body` completes.
    StabFinish {
        /// Draft index of the `ElixirNodeKind::StabClause`.
        stab: ExDraftNodeId,
        /// Draft index of the `ElixirNodeKind::Body`.
        body: ExDraftNodeId,
    },
    /// Start parsing a Pratt expression at minimum binding power `min_bp`.
    ExprStart {
        /// Minimum left binding power for binary operators.
        min_bp: BindingPower,
        /// Whether a trailing `do ... end` block attaches to this expression.
        do_policy: ElixirDoBlockPolicy,
        /// Whether a parenless call may consume comma-separated arguments.
        comma_policy: ElixirCommaPolicy,
    },
    /// Continue parsing postfix and binary operators onto the expression on top of `values`.
    ExprLoop {
        /// Minimum left binding power for binary operators.
        min_bp: BindingPower,
        /// Whether a trailing `do ... end` block attaches to this expression.
        do_policy: ElixirDoBlockPolicy,
        /// Whether a parenless call may consume comma-separated arguments.
        comma_policy: ElixirCommaPolicy,
    },
    /// Attach completed operand to `ElixirNodeKind::UnaryOperator`.
    UnaryFinish {
        /// Draft index of the `ElixirNodeKind::UnaryOperator`.
        node: ExDraftNodeId,
    },
    /// Attach completed right operand to `ElixirNodeKind::BinaryOperator`.
    BinaryFinish {
        /// Draft index of the `ElixirNodeKind::BinaryOperator`.
        node: ExDraftNodeId,
    },
    /// Attach completed subscript key expression to `ElixirNodeKind::AccessCall` and expect `]`.
    AccessFinish {
        /// Draft index of the `ElixirNodeKind::AccessCall`.
        node: ExDraftNodeId,
    },
    /// Attach completed tuple (`A.B.{C, D}`) to `ElixirNodeKind::Dot`.
    DotTupleFinish {
        /// Draft index of the `ElixirNodeKind::Dot`.
        dot: ExDraftNodeId,
    },
    /// Attach completed quoted method name (`a."foo"`) to `ElixirNodeKind::Dot` and wrap in `Call`.
    DotQuotedFinish {
        /// Draft index of the `ElixirNodeKind::Dot`.
        dot: ExDraftNodeId,
        /// Draft index of the enclosing `ElixirNodeKind::Call`.
        call: ExDraftNodeId,
    },
    /// Attach completed `ElixirNodeKind::Arguments` to `ElixirNodeKind::Call`.
    CallArgsFinish {
        /// Draft index of the `ElixirNodeKind::Call`.
        call: ExDraftNodeId,
    },
    /// Attach completed `ElixirNodeKind::DoBlock` to `ElixirNodeKind::Call`.
    DoBlockFinish {
        /// Draft index of the `ElixirNodeKind::Call`.
        call: ExDraftNodeId,
    },
    /// Attach completed `ElixirNodeKind::Struct` expression to `ElixirNodeKind::Map` and parse `{ ... }`.
    StructAfterMod {
        /// Draft index of the `ElixirNodeKind::Map`.
        map: ExDraftNodeId,
        /// Draft index of the `ElixirNodeKind::Struct`.
        struct_node: ExDraftNodeId,
    },
    /// Finish an `ElixirNodeKind::Map` after its `ElixirNodeKind::MapContent` completes and expect `}`.
    MapFinish {
        /// Draft index of the `ElixirNodeKind::Map`.
        map: ExDraftNodeId,
    },
    /// Parse the next item of a comma-separated list (collections, call arguments, keyword pairs).
    ItemList {
        /// Active list container and keyword-grouping cursor.
        cursor: ElixirListCursor,
    },
    /// Resume an item list after one item expression pushed onto `values`.
    ItemListAfter {
        /// Active list container and keyword-grouping cursor.
        cursor: ElixirListCursor,
    },
    /// Finish an `ElixirNodeKind::Pair` after its value expression completes and push `pair` onto `values`.
    PairFinish {
        /// Draft index of the `ElixirNodeKind::Pair`.
        pair: ExDraftNodeId,
    },
    /// Finish `BinaryOperator(|, left, keywords)` inside `[h | a: 1]` or `%{m | a: 1}`.
    BarKeywordsFinish {
        /// Draft index of the `ElixirNodeKind::BinaryOperator`.
        bar: ExDraftNodeId,
    },
    /// Parse a quoted literal (`String`, `Charlist`, `QuotedAtom`, `Sigil`) with iterative `#{...}`.
    QuotedLit {
        /// Draft index of the quoted literal node.
        node: ExDraftNodeId,
        /// Draft index of the last direct child linked onto `node`, or `ExDraftNodeId::NONE`.
        last_child: ExDraftNodeId,
        /// Quoted literal kind.
        kind: ElixirQuotedLitKind,
    },
    /// Resume a quoted literal after an `ElixirNodeKind::Interpolation` completed on `values`.
    QuotedLitAfterInterp {
        /// Draft index of the quoted literal node.
        node: ExDraftNodeId,
        /// Draft index of the last direct child linked onto `node`, or `ExDraftNodeId::NONE`.
        last_child: ExDraftNodeId,
        /// Quoted literal kind.
        kind: ElixirQuotedLitKind,
    },
}

/// Target node kind for `else`/`rescue`/`catch`/`after` sub-blocks inside `do_block`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirSubBlockMatch {
    /// Keyword begins a new sub-block with this `ElixirNodeKind`.
    Start(ElixirNodeKind),
    /// Token is not a sub-block keyword.
    None,
}

/// Active Pratt expression loop policy context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElixirExprCtx {
    /// Active expression minimum binding power.
    pub(crate) min_bp: BindingPower,
    /// Active `do..end` attachment policy.
    pub(crate) do_policy: ElixirDoBlockPolicy,
    /// Active parenless comma policy.
    pub(crate) comma_policy: ElixirCommaPolicy,
}
