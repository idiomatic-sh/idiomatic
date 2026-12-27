//! Declaration continuation frames for the strictly iterative O(1)-stack Haskell parser.

use crate::fields::HaskellField;
use crate::syntax::HaskellFlag;

/// Match right-hand side delimiter (`=` for functions/binds, `->` for case/multi-way-if).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsMatchDelim {
    /// `=` in function equations and value bindings.
    Equals,
    /// `->` in case alternatives and multi-way `if`.
    Arrow,
}

/// Whether declarations are at top-level module scope (allowing bare Template Haskell splices) or nested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsDeclPlacement {
    /// Top-level module declaration list (bare Template Haskell splices allowed).
    TopLevel,
    /// Local `where`/`let`/`class`/`instance` block (bare splices disallowed).
    NestedBlock,
}

/// Whether top-level module declarations opened an explicit/implicit layout entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsModuleLayoutState {
    /// Active layout entry must be closed on block end.
    Open,
    /// No layout entry was opened.
    Absent,
}

/// Stage of collecting parameter patterns on a function equation head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsFuncHeadStage {
    /// First operand of an infix function was parsed; expect infix operator and second operand.
    ExpectInfixOp,
    /// Collect remaining prefix parameter atoms until `=` or `|`.
    CollectAtoms,
}

/// Kind of class/instance/standalone-deriving head currently being parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsClassOrInstKind {
    /// `class [Context =>] Head [| fundeps] [where class_decls]`.
    Class,
    /// `instance [pragma] [Context =>] Head [where instance_decls]`.
    Instance,
    /// `deriving [strategy] instance [Context =>] Head`.
    StandaloneDeriving,
}

/// Declaration and module continuation frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsDeclFrame {
    /// Parse module pragmas, optional header, imports, and declarations into root `Haskell`.
    ModuleRoot {
        /// Draft index of root `HaskellNodeKind::Haskell`.
        root: u32,
    },
    /// Parse next `import` declaration or pragma inside `imports`, then transition to declarations.
    ModuleImportsLoop {
        /// Draft index of root `HaskellNodeKind::Haskell`.
        root: u32,
        /// Draft index of `HaskellNodeKind::Imports`.
        imports: u32,
        /// Whether a top-level layout block was opened.
        layout_state: HsModuleLayoutState,
    },
    /// Finish parsing top-level declarations inside `HaskellNodeKind::Declarations`.
    ModuleDeclsLoop {
        /// Draft index of `HaskellNodeKind::Declarations`.
        decls: u32,
        /// Whether a top-level layout block was opened.
        layout_state: HsModuleLayoutState,
    },
    /// Parse one declaration and append it to `parent` with `child_field`.
    StartDecl {
        /// Draft container receiving the parsed declaration.
        parent: u32,
        /// `HaskellField` code attached to the parsed declaration.
        child_field: HaskellField,
        /// Top-level vs nested declaration placement.
        placement: HsDeclPlacement,
    },
    /// Parse zero or more declarations inside an open layout block (`LocalBinds`, `ClassDeclarations`, `InstanceDeclarations`).
    DeclBlockLoop {
        /// Draft container (`LocalBinds`, `ClassDeclarations`, `InstanceDeclarations`, `Declarations`).
        container: u32,
        /// `HaskellField` code for each child declaration.
        child_field: HaskellField,
        /// Top-level vs nested declaration placement.
        placement: HsDeclPlacement,
    },
    /// After parsing signature type, attach to `Signature` and finish.
    DeclAfterSigType {
        /// Draft index of `HaskellNodeKind::Signature`.
        sig: u32,
    },
    /// Collect parameter patterns of a `Function` until `=` or `|`.
    FuncPatternsLoop {
        /// Draft index of `HaskellNodeKind::Function`.
        func: u32,
        /// Draft index of `HaskellNodeKind::Patterns` (`NO_NODE` before infix op).
        pats: u32,
        /// Current function-head parsing stage.
        stage: HsFuncHeadStage,
    },
    /// Attach parsed LHS pattern directly to an infix `Function` before its operator `Name`.
    FuncAttachLhsPat {
        /// Draft index of `HaskellNodeKind::Function`.
        func: u32,
    },
    /// After parsing one parameter pattern of `Function`, append to `pats`.
    FuncAppendPat {
        /// Draft index of `HaskellNodeKind::Patterns`.
        pats: u32,
    },
    /// After parsing LHS pattern of `Bind`, proceed to `=`/`|` matches and optional `where`.
    BindAfterLhsPat {
        /// Draft index of `HaskellNodeKind::Bind`.
        bind: u32,
    },
    /// Parse one or more `HaskellNodeKind::Match` branches (`= expr` or `| guards = expr`) then optional `where`.
    MatchesAndWhere {
        /// Draft index of owning `Function`, `Bind`, or `Alternative`.
        owner: u32,
        /// `=` or `->`.
        delim: HsMatchDelim,
    },
    /// Loop parsing guarded `| ...` matches for `owner`.
    MatchBranchLoop {
        /// Draft index of owning `Function`, `Bind`, or `Alternative`.
        owner: u32,
        /// `=` or `->`.
        delim: HsMatchDelim,
    },
    /// After parsing one guard expression or pattern-guard expression, wrap and continue guard list.
    GuardItemDone {
        /// Draft index of `HaskellNodeKind::Guards`.
        guards: u32,
        /// Optional `HaskellNodeKind::PatternGuard` awaiting its RHS expression (`NO_NODE` for boolean guard).
        pat_guard: u32,
    },
    /// Loop comma-separated guards inside `HaskellNodeKind::Guards` until `delim`.
    GuardsLoop {
        /// Draft index of `HaskellNodeKind::Guards`.
        guards: u32,
        /// Draft index of owning `HaskellNodeKind::Match`.
        match_node: u32,
        /// `=` or `->`.
        delim: HsMatchDelim,
    },
    /// After parsing a pattern-guard's LHS pattern, expect `<-` and parse its RHS expression.
    PatGuardAfterPat {
        /// Draft index of `HaskellNodeKind::Guards`.
        guards: u32,
        /// Draft index of `HaskellNodeKind::PatternGuard`.
        pat_guard: u32,
    },
    /// After parsing match RHS expression, attach to `match_node` and expand `owner` span.
    MatchAfterRhs {
        /// Draft index of `HaskellNodeKind::Match`.
        match_node: u32,
        /// Draft index of owning `HaskellNodeKind::Function`, `Bind`, or `Alternative`.
        owner: u32,
    },
    /// Check for optional trailing `where` clause on `owner` (`Function`, `Bind`, `Alternative`).
    OptionalWhere {
        /// Draft index of owning `Function`, `Bind`, or `Alternative`.
        owner: u32,
    },
    /// Finalize `LocalBinds` after its `DeclBlockLoop` completes, updating `owner` span.
    FinishWhere {
        /// Draft index of owning `Function`, `Bind`, or `Alternative`.
        owner: u32,
        /// Draft index of `HaskellNodeKind::LocalBinds`.
        binds: u32,
    },
    /// Finalize a `TopSplice` declaration after its expression completes.
    FinishTopSplice {
        /// Draft index of `HaskellNodeKind::TopSplice`.
        splice: u32,
    },
    /// Finalize `TypeSynonym` or `KindSignature` after its RHS type completes.
    FinishTypeSynonym {
        /// Draft index of `HaskellNodeKind::TypeSynonym` or `KindSignature`.
        syn: u32,
    },
    /// Finalize `Class` or `Instance` after its `where` declaration block completes.
    FinishBlockDecl {
        /// Draft index of `HaskellNodeKind::Class` or `HaskellNodeKind::Instance`.
        decl: u32,
        /// Draft index of `ClassDeclarations` or `InstanceDeclarations`.
        body: u32,
    },
    /// Attach parsed type (`self.result`) to `decl` with `field`.
    AttachDeclType {
        /// Owning declaration draft index.
        decl: u32,
        /// Incoming field role for the parsed type.
        field: HaskellField,
    },
    /// After optional `Context =>` on a `data` / `newtype` head, parse name, params, body, and deriving.
    DataHeadAfterContext {
        /// Draft index of `DataType`, `DataInstance`, or `Newtype`.
        decl: u32,
        /// Whether this is a `newtype` declaration.
        is_newtype: HaskellFlag,
    },
    /// After parsing one `data` / `newtype` head context constraint, expect `=>` and attach `Context`.
    DataHeadAttachConstraint {
        /// Draft index of `DataType`, `DataInstance`, or `Newtype`.
        decl: u32,
    },
    /// Parse next `|`-separated ADT constructor inside `cons`, then trailing `deriving` clauses.
    DataConLoop {
        /// Draft index of `HaskellNodeKind::DataType` or `DataInstance`.
        decl: u32,
        /// Draft index of `HaskellNodeKind::DataConstructors`.
        cons: u32,
    },
    /// After one ADT constructor finishes, continue on `|` or parse `deriving` clauses.
    DataConAfterOne {
        /// Draft index of `HaskellNodeKind::DataType` or `DataInstance`.
        decl: u32,
        /// Draft index of `HaskellNodeKind::DataConstructors`.
        cons: u32,
    },
    /// After a `newtype` constructor finishes, parse trailing `deriving` clauses.
    FinishNewtypeCon {
        /// Draft index of `HaskellNodeKind::Newtype` or `DataInstance`.
        decl: u32,
    },
    /// After parsing existential context constraint on a data constructor, expect `=>` and attach `Context`.
    DataConAttachConstraint {
        /// Draft index of `DataConstructor` or `NewtypeConstructor`.
        dc: u32,
    },
    /// Dispatch record, prefix, or infix body of a data constructor after optional `forall`/`Context =>`.
    DataConBody {
        /// Draft index of `DataConstructor` or `NewtypeConstructor`.
        dc: u32,
    },
    /// Iteratively parse record fields `a, b :: Type` inside `Con { ... }`.
    RecordConFieldsLoop {
        /// Draft index of enclosing `Record`.
        rec: u32,
        /// Draft index of `Fields` container.
        fields: u32,
    },
    /// Attach parsed field type to `FieldDecl` inside a record constructor.
    RecordConFieldAfterType {
        /// Draft index of `FieldDecl`.
        field_decl: u32,
    },
    /// Iteratively parse positional argument types of a prefix ADT constructor.
    PrefixConArgsLoop {
        /// Draft index of `Prefix`.
        prefix: u32,
    },
    /// Attach parsed argument type to `Prefix` constructor.
    PrefixConAppendArg {
        /// Draft index of `Prefix`.
        prefix: u32,
    },
    /// After LHS type operand of infix constructor `T1 :+: T2`, parse constructor op and RHS type.
    InfixConAfterLhs {
        /// Draft index of `Infix`.
        inf: u32,
    },
    /// Attach RHS type operand to infix constructor `Infix`.
    InfixConAfterRhs {
        /// Draft index of `Infix`.
        inf: u32,
    },
    /// Iteratively parse GADT constructors inside `data ... where` block.
    GadtConsLoop {
        /// Draft index of `DataType`, `DataInstance`, or `Newtype`.
        decl: u32,
        /// Draft index of `GadtConstructors`.
        gcons: u32,
    },
    /// After record `{ fields }` in a GADT record constructor `Con :: { ... } -> Res`, parse `-> Res`.
    GadtRecordAfterFields {
        /// Draft index of `GadtConstructor`.
        gc: u32,
    },
    /// Iteratively parse zero or more `deriving [strategy] (Classes) [via Type]` clauses.
    DerivingLoop {
        /// Draft index of owning `DataType`, `DataInstance`, or `Newtype`.
        decl: u32,
    },
    /// Attach derived class/tuple type to `Deriving` and check for optional `via <Type>`.
    DerivingAfterClasses {
        /// Draft index of owning `DataType`, `DataInstance`, or `Newtype`.
        decl: u32,
        /// Draft index of `Deriving`.
        der: u32,
    },
    /// Attach `via` target type to `Via` and continue `DerivingLoop`.
    DerivingAfterVia {
        /// Draft index of owning `DataType`, `DataInstance`, or `Newtype`.
        decl: u32,
        /// Draft index of `Deriving`.
        der: u32,
        /// Draft index of `Via`.
        via: u32,
    },
    /// Parse LHS of `type instance LHS = RHS`, expect `=`, then parse RHS.
    TypeInstanceAfterLhs {
        /// Draft index of `TypeInstance`.
        node: u32,
    },
    /// Iteratively parse equations inside a closed `type family ... where` block.
    TypeFamilyEqsLoop {
        /// Draft index of `TypeFamily`.
        node: u32,
        /// Draft index of `Equations`.
        eqs: u32,
    },
    /// After LHS of a closed type family equation, expect `=` and parse RHS.
    TypeFamilyEqAfterLhs {
        /// Draft index of `Equation`.
        eq: u32,
    },
    /// Parse optional `forall` and `Context =>` constraints on `class`, `instance`, or standalone `deriving`.
    ClassOrInstContextLoop {
        /// Draft index of `Class`, `Instance`, or `DerivingInstance`.
        decl: u32,
        /// Declaration variant.
        kind: HsClassOrInstKind,
    },
    /// After parsing one constraint before `=>`, expect `=>`, attach `Context`, and continue context loop.
    ClassOrInstAfterConstraint {
        /// Draft index of `Class`, `Instance`, or `DerivingInstance`.
        decl: u32,
        /// Declaration variant.
        kind: HsClassOrInstKind,
    },
    /// Iteratively parse head type arguments after class/instance `Name` until `|` / `where` / decl end.
    ClassOrInstHeadArgsLoop {
        /// Draft index of `Class`, `Instance`, or `DerivingInstance`.
        decl: u32,
        /// Declaration variant.
        kind: HsClassOrInstKind,
    },
    /// Iteratively parse comma-separated types inside `default (T1, T2)`.
    DefaultTypesLoop {
        /// Draft index of `DefaultTypes`.
        decl: u32,
    },
    /// After parsing `via <Type>` in standalone `deriving via T instance ...`, continue parsing `instance ...`.
    StandaloneDerivingAfterVia {
        /// Draft index of `DerivingInstance`.
        decl: u32,
        /// Draft index of `Via`.
        via: u32,
    },
    /// After parsing type of `foreign import/export`, attach to `Signature` and expand `decl`.
    ForeignAfterType {
        /// Draft index of `ForeignImport` or `ForeignExport`.
        decl: u32,
        /// Draft index of `Signature`.
        sig: u32,
    },
}
