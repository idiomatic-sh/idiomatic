//! Explicit heap continuation frames for the strictly iterative O(1)-stack Haskell parser.

use crate::decl_frames::HsDeclFrame;
use crate::schema::HsDraftNodeId;
use crate::syntax::HaskellNodeKind;
use ryo_parser::SourceOffset;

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
    /// Build `HaskellNodeKind::ExplicitType` after its type finishes.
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
    /// Combine `lhs`, `op_node`, and `self.result` (`rhs`) into right-associative `HaskellNodeKind::Infix`.
    BuildInfix {
        /// Draft index of left operand.
        lhs: HsDraftNodeId,
        /// Draft index of operator node (`Operator`, `ConstructorOperator`, `InfixId`, `Qualified`).
        op_node: HsDraftNodeId,
    },
    /// Wrap `self.result` in `HaskellNodeKind::Negation`.
    BuildNegation {
        /// Start byte offset of `-`.
        minus_start: SourceOffset,
    },
    /// After parsing head/callee of `Apply`, check for next argument atom (or `@Type` / block arg).
    AppLoop,
    /// Combine `func` and `self.result` (`arg`) into `HaskellNodeKind::Apply`, then continue `AppLoop`.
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
    /// Loop record field updates inside `HaskellNodeKind::Record`.
    RecordFieldsLoop {
        /// Draft index of `HaskellNodeKind::Record`.
        rec: HsDraftNodeId,
        /// Start byte offset of `{`.
        lbrace_start: SourceOffset,
    },
    /// Finish one `HaskellNodeKind::FieldUpdate` after its RHS expression completes.
    RecordFieldAfterExpr {
        /// Draft index of `HaskellNodeKind::FieldUpdate`.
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
        /// Draft index of `HaskellNodeKind::Tuple` or `HaskellNodeKind::UnboxedTuple`.
        tuple: HsDraftNodeId,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Append `self.result` as `HaskellField::Element` to `tuple` and continue `TupleLoop`.
    TupleAppendElem {
        /// Draft index of `HaskellNodeKind::Tuple` or `HaskellNodeKind::UnboxedTuple`.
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
    /// Loop remaining elements of `HaskellNodeKind::List` until `]`.
    ListLoop {
        /// Draft index of `HaskellNodeKind::List`.
        list: HsDraftNodeId,
    },
    /// Append `self.result` as `HaskellField::Element` to `list`.
    ListAppendElem {
        /// Draft index of `HaskellNodeKind::List`.
        list: HsDraftNodeId,
    },
    /// Finish `ArithmeticSequence` after optional `to` expression.
    FinishArithSeq {
        /// Draft index of `HaskellNodeKind::ArithmeticSequence`.
        seq: HsDraftNodeId,
    },
    /// After parsing `$(expr)` splice body, expect `)` and finish `HaskellNodeKind::Splice`.
    FinishParenSplice {
        /// Draft index of `HaskellNodeKind::Splice`.
        splice: HsDraftNodeId,
    },
}

/// Block-expression continuation frames (`\`, `if`, `case`, `let`, `do`, comprehensions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsExprBlockFrame {
    /// Loop qualifiers of `ListComprehension` until `]`.
    CompQualsLoop {
        /// Draft index of `HaskellNodeKind::ListComprehension`.
        comp: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::Qualifiers`.
        quals: HsDraftNodeId,
    },
    /// After parsing generator LHS pattern, expect `<-` and parse RHS expression.
    CompGenAfterPat {
        /// Draft index of `HaskellNodeKind::Qualifiers`.
        quals: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::Generator`.
        gen_node: HsDraftNodeId,
    },
    /// After parsing qualifier expression (generator RHS or boolean guard), attach to `quals`.
    CompQualAfterExpr {
        /// Draft index of `HaskellNodeKind::Qualifiers`.
        quals: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::Generator` (`HsDraftNodeId::NONE` for boolean qualifier).
        gen_node: HsDraftNodeId,
    },
    /// Collect patterns of a `Lambda` (`\p1 p2 -> body`).
    LambdaPatsLoop {
        /// Draft index of `HaskellNodeKind::Lambda`.
        lam: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// Append parsed pattern to `Lambda`'s `Patterns`.
    LambdaAppendPat {
        /// Draft index of `HaskellNodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// Attach parsed body expression to `HaskellNodeKind::Lambda`.
    FinishLambda {
        /// Draft index of `HaskellNodeKind::Lambda`.
        lam: HsDraftNodeId,
    },
    /// After `if cond`, expect `then` and parse `then` branch.
    IfAfterCond {
        /// Draft index of `HaskellNodeKind::Conditional`.
        cond_node: HsDraftNodeId,
    },
    /// After `then expr`, expect `else` and parse `else` branch.
    IfAfterThen {
        /// Draft index of `HaskellNodeKind::Conditional`.
        cond_node: HsDraftNodeId,
    },
    /// After `else expr`, finish `HaskellNodeKind::Conditional`.
    IfAfterElse {
        /// Draft index of `HaskellNodeKind::Conditional`.
        cond_node: HsDraftNodeId,
    },
    /// Loop `| guards -> expr` branches of `MultiWayIf`.
    MultiWayIfLoop {
        /// Draft index of `HaskellNodeKind::MultiWayIf`.
        node: HsDraftNodeId,
    },
    /// After `case scrut`, expect `of` and open alternatives layout block.
    CaseAfterScrutinee {
        /// Draft index of `HaskellNodeKind::Case`.
        case_node: HsDraftNodeId,
    },
    /// Loop alternatives inside `HaskellNodeKind::Alternatives` (for `case`, `\case`, `\cases`).
    CaseAltsLoop {
        /// Draft index of owning `Case`, `LambdaCase`, or `LambdaCases`.
        owner: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::Alternatives`.
        alts: HsDraftNodeId,
        /// Single-pattern vs multi-pattern alternative arity.
        arity: HsAltArity,
    },
    /// After parsing alternative pattern(s), parse `-> expr` or `| guards -> expr` and optional `where`.
    AltAfterPat {
        /// Draft index of `HaskellNodeKind::Alternative`.
        alt: HsDraftNodeId,
    },
    /// Loop patterns for one `\cases` alternative until `->` or `|`.
    AltMultiPatsLoop {
        /// Draft index of `HaskellNodeKind::Alternative`.
        alt: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// Append one pattern to `\cases` alternative `Patterns`.
    AltAppendPat {
        /// Draft index of `HaskellNodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// After parsing `let` `LocalBinds`: if `LetIn`, expect `in expr`; if `Stmt`, finish `HaskellNodeKind::Let`.
    LetAfterBinds {
        /// Draft index of `HaskellNodeKind::LetIn` or `HaskellNodeKind::Let`.
        let_node: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::LocalBinds`.
        binds: HsDraftNodeId,
        /// Whether `in expr` is expected.
        ctx: HsLetContext,
    },
    /// After parsing `in expr`, finish `HaskellNodeKind::LetIn`.
    LetAfterBody {
        /// Draft index of `HaskellNodeKind::LetIn`.
        let_node: HsDraftNodeId,
    },
    /// Loop statements inside `HaskellNodeKind::Do` or `HaskellNodeKind::Rec`.
    DoStmtsLoop {
        /// Draft index of `HaskellNodeKind::Do` or `HaskellNodeKind::Rec`.
        do_node: HsDraftNodeId,
    },
    /// After parsing `do` bind LHS pattern, expect `<-` and parse RHS expression.
    DoBindAfterPat {
        /// Draft index of `HaskellNodeKind::Bind`.
        bind: HsDraftNodeId,
    },
    /// After parsing `do` bind RHS expression, finish `HaskellNodeKind::Bind`.
    DoBindAfterExpr {
        /// Draft index of `HaskellNodeKind::Bind`.
        bind: HsDraftNodeId,
    },
    /// After parsing `do` expression statement, wrap in `HaskellNodeKind::Exp` and append to `do_node`.
    DoExpStmtDone {
        /// Draft index of `HaskellNodeKind::Do` or `HaskellNodeKind::Rec`.
        do_node: HsDraftNodeId,
    },
    /// After parsing `do` `let` binds: check if `in` immediately follows (`LetIn` inside `Exp`) or standalone `HaskellNodeKind::Let`.
    DoLetAfterBinds {
        /// Draft index of `HaskellNodeKind::Do` or `HaskellNodeKind::Rec`.
        do_node: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::LocalBinds`.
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
    /// Build `HaskellNodeKind::ExplicitType` around a pattern.
    BuildPatExplicitType {
        /// Draft index of pattern.
        pat: HsDraftNodeId,
    },
    /// Check for infix pattern operator (`x : xs`) after a constructor-app pattern.
    PatAfterInfixLhs,
    /// Build right-associative `HaskellNodeKind::Infix` pattern.
    BuildPatInfix {
        /// Draft index of left pattern.
        lhs: HsDraftNodeId,
        /// Draft index of operator node.
        op_node: HsDraftNodeId,
    },
    /// Loop constructor application pattern arguments (`Just x y`).
    PatAppLoop,
    /// Combine constructor/callee pattern and argument pattern into `HaskellNodeKind::Apply`.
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
        /// `HaskellNodeKind::Strict` or `HaskellNodeKind::Irrefutable`.
        kind: HaskellNodeKind,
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
        /// Draft index of `HaskellNodeKind::Tuple` or `HaskellNodeKind::UnboxedTuple`.
        tuple: HsDraftNodeId,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Append `self.result` as `HaskellField::Element` to tuple pattern.
    PatTupleAppend {
        /// Draft index of tuple pattern.
        tuple: HsDraftNodeId,
    },
    /// Loop elements of list pattern `[p1, p2]`.
    PatListLoop {
        /// Draft index of `HaskellNodeKind::List`.
        list: HsDraftNodeId,
    },
    /// Append `self.result` as `HaskellField::Element` to list pattern.
    PatListAppend {
        /// Draft index of list pattern.
        list: HsDraftNodeId,
    },
    /// Loop record field patterns `Con { a = p, b, .. }`.
    PatRecordLoop {
        /// Draft index of `HaskellNodeKind::Record`.
        rec: HsDraftNodeId,
    },
    /// Finish `HaskellNodeKind::FieldPattern` after its pattern completes.
    PatRecordFieldDone {
        /// Draft index of `HaskellNodeKind::FieldPattern`.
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
        /// Draft index of `HaskellNodeKind::Forall`.
        forall: HsDraftNodeId,
    },
    /// After parsing LHS of `=>`, `->`, `::`, or infix type op, attach trailing binary operator if present.
    TypeAfterApp,
    /// Combine `lhs` and `self.result` (`rhs`) into `HaskellNodeKind::Context`, `Function`, `Infix`, or `Annotated`.
    BuildTypeBinary {
        /// Draft index of left type.
        lhs: HsDraftNodeId,
        /// Optional operator node (`HsDraftNodeId::NONE` for `=>` / `->` / `::`).
        op_node: HsDraftNodeId,
        /// Resulting node kind (`Context`, `Function`, `Infix`, or `Annotated`).
        kind: HaskellNodeKind,
    },
    /// Loop left-associative type application (`Maybe Int`, `Either a b`).
    TypeAppLoop,
    /// Combine `func` and `self.result` into `HaskellNodeKind::Apply` type, then continue `TypeAppLoop`.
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
        /// Draft index of `HaskellNodeKind::Tuple` or `HaskellNodeKind::UnboxedTuple`.
        tuple: HsDraftNodeId,
        /// Boxed `(...)` vs unboxed `(# ... #)` delimiter style.
        form: HsTupleForm,
    },
    /// Append `self.result` as `HaskellField::Element` to tuple type.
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
        /// Draft index of `HaskellNodeKind::List`.
        list: HsDraftNodeId,
    },
    /// Finish `StrictField` (`!T`) or `LazyField` (`~T`) after inner type completes.
    FinishFieldModType {
        /// `HaskellNodeKind::StrictField` or `HaskellNodeKind::LazyField`.
        kind: HaskellNodeKind,
        /// Start byte offset of `!` or `~`.
        prefix_start: SourceOffset,
    },
    /// Finish `Promoted` (`'T`) after inner type completes.
    FinishPromotedType {
        /// Start byte offset of `'`.
        tick_start: SourceOffset,
    },
}
