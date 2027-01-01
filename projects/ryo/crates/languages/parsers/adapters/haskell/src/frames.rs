//! Explicit heap continuation frames for the strictly iterative O(1)-stack Haskell parser.

use crate::decl_frames::HsDeclFrame;
use crate::schema::HsDraftNodeId;
use crate::syntax::NodeKind;
use ryo_parser::tree::schema::SourceOffset;

/// Whether `let` bindings occur inside `let ... in ...` or standalone (`do`/guard/comprehension).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsLetContext {
    /// Expression `let binds in expr`.
    LetIn,
    /// Standalone `let binds` statement inside `do`, guard, or comprehension.
    Stmt,
}

/// Kind of paren/bracket-delimited expression list currently open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsParenContext {
    /// Inside `(...)` where a trailing operator before `)` forms a `LeftSection`.
    AllowSection,
    /// Normal expression context.
    Plain,
}

/// Boxed `(...)` vs unboxed `(# ... #)` paren/tuple delimiter style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsTupleForm {
    /// Standard boxed `(...)`.
    Boxed,
    /// Unboxed `(# ... #)`.
    Unboxed,
}

/// Single-pattern (`case`, `\case`) vs multi-pattern (`\cases`) alternative arity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsAltArity {
    /// One pattern before `->` or `|`.
    SinglePattern,
    /// Multiple space-separated patterns before `->` or `|`.
    MultiPattern,
}

/// Unified strictly-iterative continuation frame for the O(1)-stack Haskell parser.
///
/// No parsing function ever recurses directly or mutually; every nested expression, pattern,
/// type, or declaration pushes a continuation frame onto `HsScratch::frames`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsParseFrame {
    /// Module, import, and declaration frame.
    Decl(HsDeclFrame),
    /// Core expression, application, infix, record, paren, and bracket frame.
    Expr(HsExprFrame),
    /// Block-expression frame (`\`, `if`, `case`, `let`, `do`, comprehensions).
    ExprBlock(HsExprBlockFrame),
    /// Pattern frame.
    Pat(HsPatFrame),
    /// Type expression frame.
    Type(HsTypeFrame),
}

/// Core expression, infix, application, postfix, record, paren, and bracket continuation frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsExprFrame {
    /// Start parsing a full expression (infix + optional `:: Type`).
    StartExpr {
        /// Whether trailing operator before `)` stops infix parsing for `LeftSection`.
        paren_ctx: HsParenContext,
    },
    /// Check for optional `:: Type` after an infix expression completes.
    ExprMaybeTypeSig,
    /// Build `NodeKind::ExplicitType` after its type finishes.
    BuildExplicitType {
        /// Draft index of the annotated expression.
        expr: HsDraftNodeId,
    },
    /// Start parsing an infix expression chain (right-associative).
    StartInfixExpr {
        /// Whether trailing operator before `)` stops infix parsing.
        paren_ctx: HsParenContext,
    },
    /// After parsing left operand of a potential infix expression, check for infix operator.
    ExprAfterInfixLhs {
        /// Whether trailing operator before `)` stops infix parsing.
        paren_ctx: HsParenContext,
    },
    /// Combine `lhs`, `op_node`, and `self.result` (`rhs`) into right-associative `NodeKind::Infix`.
    BuildInfix {
        /// Draft index of left operand.
        lhs: HsDraftNodeId,
        /// Draft index of operator node (`Operator`, `ConstructorOperator`, `InfixId`, `Qualified`).
        op_node: HsDraftNodeId,
    },
    /// Wrap `self.result` in `NodeKind::Negation`.
    BuildNegation {
        /// Start byte offset of `-`.
        minus_start: SourceOffset,
    },
    /// After parsing head/callee of `Apply`, check for next argument atom (or `@Type` / block arg).
    AppLoop,
    /// Combine `func` and `self.result` (`arg`) into `NodeKind::Apply`, then continue `AppLoop`.
    BuildApply {
        /// Draft index of function expression.
        func: HsDraftNodeId,
    },
    /// Finish `@Type` type application argument, then continue `AppLoop`.
    BuildTypeApp {
        /// Draft index of function expression.
        func: HsDraftNodeId,
        /// Start byte offset of `@`.
        at_start: SourceOffset,
    },
    /// Postfix loop for record construction/update `e { f = v }` and record dot projection `e.f`.
    PostfixLoop,
    /// Loop record field updates inside `NodeKind::Record`.
    RecordFieldsLoop {
        /// Draft index of `NodeKind::Record`.
        rec: HsDraftNodeId,
        /// Start byte offset of `{`.
        lbrace_start: SourceOffset,
    },
    /// Finish one `NodeKind::FieldUpdate` after its RHS expression completes.
    RecordFieldAfterExpr {
        /// Draft index of `NodeKind::FieldUpdate`.
        update: HsDraftNodeId,
    },
    /// Finish `Parens`, `Tuple`, or `LeftSection` after parsing the first expression inside `(...)`.
    ParenAfterFirst {
        /// Start byte offset of `(`.
        lparen_start: SourceOffset,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Loop remaining comma-separated elements of `Tuple` or `UnboxedTuple`.
    TupleLoop {
        /// Draft index of `NodeKind::Tuple` or `NodeKind::UnboxedTuple`.
        tuple: HsDraftNodeId,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Append `self.result` as `Field::Element` to `tuple` and continue `TupleLoop`.
    TupleAppendElem {
        /// Draft index of `NodeKind::Tuple` or `NodeKind::UnboxedTuple`.
        tuple: HsDraftNodeId,
    },
    /// Finish `RightSection` `(+ e)` after its right operand finishes.
    FinishRightSection {
        /// Start byte offset of `(`.
        lparen_start: SourceOffset,
        /// Draft index of operator node.
        op_node: HsDraftNodeId,
    },
    /// Finish `List`, `ListComprehension`, or `ArithmeticSequence` after first element inside `[...]`.
    BracketAfterFirst {
        /// Start byte offset of `[`.
        lbrack_start: SourceOffset,
    },
    /// After parsing second element after `[e1,`, check if `..` follows (`ArithmeticSequence`) or `List`.
    BracketAfterSecond {
        /// Start byte offset of `[`.
        lbrack_start: SourceOffset,
        /// Draft index of first element.
        first: HsDraftNodeId,
    },
    /// Loop remaining elements of `NodeKind::List` until `]`.
    ListLoop {
        /// Draft index of `NodeKind::List`.
        list: HsDraftNodeId,
    },
    /// Append `self.result` as `Field::Element` to `list`.
    ListAppendElem {
        /// Draft index of `NodeKind::List`.
        list: HsDraftNodeId,
    },
    /// Finish `ArithmeticSequence` after optional `to` expression.
    FinishArithSeq {
        /// Draft index of `NodeKind::ArithmeticSequence`.
        seq: HsDraftNodeId,
    },
    /// After parsing `$(expr)` splice body, expect `)` and finish `NodeKind::Splice`.
    FinishParenSplice {
        /// Draft index of `NodeKind::Splice`.
        splice: HsDraftNodeId,
    },
}

/// Block-expression continuation frames (`\`, `if`, `case`, `let`, `do`, comprehensions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsExprBlockFrame {
    /// Loop qualifiers of `ListComprehension` until `]`.
    CompQualsLoop {
        /// Draft index of `NodeKind::ListComprehension`.
        comp: HsDraftNodeId,
        /// Draft index of `NodeKind::Qualifiers`.
        quals: HsDraftNodeId,
    },
    /// After parsing generator LHS pattern, expect `<-` and parse RHS expression.
    CompGenAfterPat {
        /// Draft index of `NodeKind::Qualifiers`.
        quals: HsDraftNodeId,
        /// Draft index of `NodeKind::Generator`.
        gen_node: HsDraftNodeId,
    },
    /// After parsing qualifier expression (generator RHS or boolean guard), attach to `quals`.
    CompQualAfterExpr {
        /// Draft index of `NodeKind::Qualifiers`.
        quals: HsDraftNodeId,
        /// Draft index of `NodeKind::Generator` (`HsDraftNodeId::NONE` for boolean qualifier).
        gen_node: HsDraftNodeId,
    },
    /// Collect patterns of a `Lambda` (`\p1 p2 -> body`).
    LambdaPatsLoop {
        /// Draft index of `NodeKind::Lambda`.
        lam: HsDraftNodeId,
        /// Draft index of `NodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// Append parsed pattern to `Lambda`'s `Patterns`.
    LambdaAppendPat {
        /// Draft index of `NodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// Attach parsed body expression to `NodeKind::Lambda`.
    FinishLambda {
        /// Draft index of `NodeKind::Lambda`.
        lam: HsDraftNodeId,
    },
    /// After `if cond`, expect `then` and parse `then` branch.
    IfAfterCond {
        /// Draft index of `NodeKind::Conditional`.
        cond_node: HsDraftNodeId,
    },
    /// After `then expr`, expect `else` and parse `else` branch.
    IfAfterThen {
        /// Draft index of `NodeKind::Conditional`.
        cond_node: HsDraftNodeId,
    },
    /// After `else expr`, finish `NodeKind::Conditional`.
    IfAfterElse {
        /// Draft index of `NodeKind::Conditional`.
        cond_node: HsDraftNodeId,
    },
    /// Loop `| guards -> expr` branches of `MultiWayIf`.
    MultiWayIfLoop {
        /// Draft index of `NodeKind::MultiWayIf`.
        node: HsDraftNodeId,
    },
    /// After `case scrut`, expect `of` and open alternatives layout block.
    CaseAfterScrutinee {
        /// Draft index of `NodeKind::Case`.
        case_node: HsDraftNodeId,
    },
    /// Loop alternatives inside `NodeKind::Alternatives` (for `case`, `\case`, `\cases`).
    CaseAltsLoop {
        /// Draft index of owning `Case`, `LambdaCase`, or `LambdaCases`.
        owner: HsDraftNodeId,
        /// Draft index of `NodeKind::Alternatives`.
        alts: HsDraftNodeId,
        /// Single-pattern vs multi-pattern alternative arity.
        arity: HsAltArity,
    },
    /// After parsing alternative pattern(s), parse `-> expr` or `| guards -> expr` and optional `where`.
    AltAfterPat {
        /// Draft index of `NodeKind::Alternative`.
        alt: HsDraftNodeId,
    },
    /// Loop patterns for one `\cases` alternative until `->` or `|`.
    AltMultiPatsLoop {
        /// Draft index of `NodeKind::Alternative`.
        alt: HsDraftNodeId,
        /// Draft index of `NodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// Append one pattern to `\cases` alternative `Patterns`.
    AltAppendPat {
        /// Draft index of `NodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// After parsing `let` `LocalBinds`: if `LetIn`, expect `in expr`; if `Stmt`, finish `NodeKind::Let`.
    LetAfterBinds {
        /// Draft index of `NodeKind::LetIn` or `NodeKind::Let`.
        let_node: HsDraftNodeId,
        /// Draft index of `NodeKind::LocalBinds`.
        binds: HsDraftNodeId,
        /// Whether `in expr` is expected.
        ctx: HsLetContext,
    },
    /// After parsing `in expr`, finish `NodeKind::LetIn`.
    LetAfterBody {
        /// Draft index of `NodeKind::LetIn`.
        let_node: HsDraftNodeId,
    },
    /// Loop statements inside `NodeKind::Do` or `NodeKind::Rec`.
    DoStmtsLoop {
        /// Draft index of `NodeKind::Do` or `NodeKind::Rec`.
        do_node: HsDraftNodeId,
    },
    /// After parsing `do` bind LHS pattern, expect `<-` and parse RHS expression.
    DoBindAfterPat {
        /// Draft index of `NodeKind::Bind`.
        bind: HsDraftNodeId,
    },
    /// After parsing `do` bind RHS expression, finish `NodeKind::Bind`.
    DoBindAfterExpr {
        /// Draft index of `NodeKind::Bind`.
        bind: HsDraftNodeId,
    },
    /// After parsing `do` expression statement, wrap in `NodeKind::Exp` and append to `do_node`.
    DoExpStmtDone {
        /// Draft index of `NodeKind::Do` or `NodeKind::Rec`.
        do_node: HsDraftNodeId,
    },
    /// After parsing `do` `let` binds: check if `in` immediately follows (`LetIn` inside `Exp`) or standalone `NodeKind::Let`.
    DoLetAfterBinds {
        /// Draft index of `NodeKind::Do` or `NodeKind::Rec`.
        do_node: HsDraftNodeId,
        /// Draft index of `NodeKind::LocalBinds`.
        binds: HsDraftNodeId,
        /// Start byte offset of `let`.
        let_start: SourceOffset,
    },
}

/// Pattern continuation frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsPatFrame {
    /// Start parsing a full pattern (infix ops, constructor apps, `:: Type`; no bare view `->`).
    StartPatFull,
    /// Start parsing a full pattern inside parens/tuples/lists/records where view patterns (`expr -> pat`) are permitted.
    StartPatViewAllowed,
    /// Start parsing a single atomic pattern (used for function/lambda parameters).
    StartPatAtom,
    /// Check for optional `:: Type` on a full pattern.
    PatMaybeSuffix,
    /// Build `NodeKind::ExplicitType` around a pattern.
    BuildPatExplicitType {
        /// Draft index of pattern.
        pat: HsDraftNodeId,
    },
    /// Check for infix pattern operator (`x : xs`) after a constructor-app pattern.
    PatAfterInfixLhs,
    /// Build right-associative `NodeKind::Infix` pattern.
    BuildPatInfix {
        /// Draft index of left pattern.
        lhs: HsDraftNodeId,
        /// Draft index of operator node.
        op_node: HsDraftNodeId,
    },
    /// Loop constructor application pattern arguments (`Just x y`).
    PatAppLoop,
    /// Combine constructor/callee pattern and argument pattern into `NodeKind::Apply`.
    BuildPatApply {
        /// Draft index of callee pattern.
        func: HsDraftNodeId,
    },
    /// Finish `AsPattern` `x@pat` after inner pattern completes.
    BuildAsPat {
        /// Draft index of bound `Variable` node.
        var_node: HsDraftNodeId,
    },
    /// Finish `Strict` (`!pat`) or `Irrefutable` (`~pat`) after inner pattern completes.
    BuildPrefixPat {
        /// `NodeKind::Strict` or `NodeKind::Irrefutable`.
        kind: NodeKind,
        /// Start byte offset of `!` or `~`.
        prefix_start: SourceOffset,
    },
    /// Finish `ViewPattern` `expr -> pat` after RHS pattern completes.
    BuildViewPat {
        /// Draft index of view expression.
        expr: HsDraftNodeId,
    },
    /// After first pattern inside `(...)`, build `Parens` or `Tuple`.
    PatParenAfterFirst {
        /// Start byte offset of `(`.
        lparen_start: SourceOffset,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Loop remaining comma-separated elements of tuple pattern.
    PatTupleLoop {
        /// Draft index of `NodeKind::Tuple` or `NodeKind::UnboxedTuple`.
        tuple: HsDraftNodeId,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Append `self.result` as `Field::Element` to tuple pattern.
    PatTupleAppend {
        /// Draft index of tuple pattern.
        tuple: HsDraftNodeId,
    },
    /// Loop elements of list pattern `[p1, p2]`.
    PatListLoop {
        /// Draft index of `NodeKind::List`.
        list: HsDraftNodeId,
    },
    /// Append `self.result` as `Field::Element` to list pattern.
    PatListAppend {
        /// Draft index of list pattern.
        list: HsDraftNodeId,
    },
    /// Loop record field patterns `Con { a = p, b, .. }`.
    PatRecordLoop {
        /// Draft index of `NodeKind::Record`.
        rec: HsDraftNodeId,
    },
    /// Finish `NodeKind::FieldPattern` after its pattern completes.
    PatRecordFieldDone {
        /// Draft index of `NodeKind::FieldPattern`.
        field_pat: HsDraftNodeId,
    },
}

/// Type expression continuation frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsTypeFrame {
    /// Start parsing a full type expression (`forall a. C a => a -> b`).
    StartTypeFull,
    /// Start parsing one constraint before `=>` (type app, infix `~`, implicit param; stops before `=>` and `->`).
    StartTypeConstraint,
    /// After parsing LHS of a constraint, check for infix type op (`~`) or kind annotation (`::`), stopping before `=>`/`->`.
    TypeConstraintAfterApp,
    /// Start parsing a type application without arrows/context (`Maybe Int`).
    StartTypeApp,
    /// Start parsing a single atomic type (`Int`, `a`, `(a, b)`, `[a]`).
    StartTypeAtom,
    /// After parsing a type prefix (`forall a.`), parse remainder and attach to `Forall`.
    FinishForallType {
        /// Draft index of `NodeKind::Forall`.
        forall: HsDraftNodeId,
    },
    /// After parsing LHS of `=>`, `->`, `::`, or infix type op, attach trailing binary operator if present.
    TypeAfterApp,
    /// Combine `lhs` and `self.result` (`rhs`) into `NodeKind::Context`, `Function`, `Infix`, or `Annotated`.
    BuildTypeBinary {
        /// Draft index of left type.
        lhs: HsDraftNodeId,
        /// Optional operator node (`HsDraftNodeId::NONE` for `=>` / `->` / `::`).
        op_node: HsDraftNodeId,
        /// Resulting node kind (`Context`, `Function`, `Infix`, or `Annotated`).
        kind: NodeKind,
    },
    /// Loop left-associative type application (`Maybe Int`, `Either a b`).
    TypeAppLoop,
    /// Combine `func` and `self.result` into `NodeKind::Apply` type, then continue `TypeAppLoop`.
    BuildTypeApply {
        /// Draft index of type constructor/callee.
        func: HsDraftNodeId,
    },
    /// After first type inside `(...)`, build `Parens` or `Tuple`.
    TypeParenAfterFirst {
        /// Start byte offset of `(`.
        lparen_start: SourceOffset,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Loop comma-separated elements of tuple/constraint type.
    TypeTupleLoop {
        /// Draft index of `NodeKind::Tuple` or `NodeKind::UnboxedTuple`.
        tuple: HsDraftNodeId,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Append `self.result` as `Field::Element` to tuple type.
    TypeTupleAppend {
        /// Draft index of tuple type.
        tuple: HsDraftNodeId,
    },
    /// Finish `[T]` list type after inner type completes.
    FinishListType {
        /// Start byte offset of `[`.
        lbrack_start: SourceOffset,
    },
    /// Loop remaining comma-separated elements of a promoted type-level list `'[a, b]`.
    TypeListLoop {
        /// Draft index of `NodeKind::List`.
        list: HsDraftNodeId,
    },
    /// Finish `StrictField` (`!T`) or `LazyField` (`~T`) after inner type completes.
    FinishFieldModType {
        /// `NodeKind::StrictField` or `NodeKind::LazyField`.
        kind: NodeKind,
        /// Start byte offset of `!` or `~`.
        prefix_start: SourceOffset,
    },
    /// Finish `Promoted` (`'T`) after inner type completes.
    FinishPromotedType {
        /// Start byte offset of `'`.
        tick_start: SourceOffset,
    },
}
