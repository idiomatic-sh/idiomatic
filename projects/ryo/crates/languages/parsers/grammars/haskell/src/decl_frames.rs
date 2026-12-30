//! Declaration continuation frames for the strictly iterative O(1)-stack Haskell parser.

use crate::fields::HaskellField;
use crate::schema::HsDraftNodeId;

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

/// Kind of algebraic type declaration (`data` vs `newtype`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsDataDeclFlavor {
    /// `data` / `data instance` declaration with zero or more constructors.
    Data,
    /// `newtype` / `newtype instance` declaration with a single constructor.
    Newtype,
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
        root: HsDraftNodeId,
    },
    /// Parse next `import` declaration or pragma inside `imports`, then transition to declarations.
    ModuleImportsLoop {
        /// Draft index of root `HaskellNodeKind::Haskell`.
        root: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::Imports`.
        imports: HsDraftNodeId,
        /// Whether a top-level layout block was opened.
        layout_state: HsModuleLayoutState,
    },
    /// Finish parsing top-level declarations inside `HaskellNodeKind::Declarations`.
    ModuleDeclsLoop {
        /// Draft index of `HaskellNodeKind::Declarations`.
        decls: HsDraftNodeId,
        /// Whether a top-level layout block was opened.
        layout_state: HsModuleLayoutState,
    },
    /// Parse one declaration and append it to `parent` with `child_field`.
    StartDecl {
        /// Draft container receiving the parsed declaration.
        parent: HsDraftNodeId,
        /// `HaskellField` code attached to the parsed declaration.
        child_field: HaskellField,
        /// Top-level vs nested declaration placement.
        placement: HsDeclPlacement,
    },
    /// Parse zero or more declarations inside an open layout block (`LocalBinds`, `ClassDeclarations`, `InstanceDeclarations`).
    DeclBlockLoop {
        /// Draft container (`LocalBinds`, `ClassDeclarations`, `InstanceDeclarations`, `Declarations`).
        container: HsDraftNodeId,
        /// `HaskellField` code for each child declaration.
        child_field: HaskellField,
        /// Top-level vs nested declaration placement.
        placement: HsDeclPlacement,
    },
    /// After parsing signature type, attach to `Signature` and finish.
    DeclAfterSigType {
        /// Draft index of `HaskellNodeKind::Signature`.
        sig: HsDraftNodeId,
    },
    /// Collect parameter patterns of a `Function` until `=` or `|`.
    FuncPatternsLoop {
        /// Draft index of `HaskellNodeKind::Function`.
        func: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::Patterns` (`HsDraftNodeId::NONE` before infix op).
        pats: HsDraftNodeId,
        /// Current function-head parsing stage.
        stage: HsFuncHeadStage,
    },
    /// Attach parsed LHS pattern directly to an infix `Function` before its operator `Name`.
    FuncAttachLhsPat {
        /// Draft index of `HaskellNodeKind::Function`.
        func: HsDraftNodeId,
    },
    /// After parsing one parameter pattern of `Function`, append to `pats`.
    FuncAppendPat {
        /// Draft index of `HaskellNodeKind::Patterns`.
        pats: HsDraftNodeId,
    },
    /// After parsing LHS pattern of `Bind`, proceed to `=`/`|` matches and optional `where`.
    BindAfterLhsPat {
        /// Draft index of `HaskellNodeKind::Bind`.
        bind: HsDraftNodeId,
    },
    /// Parse one or more `HaskellNodeKind::Match` branches (`= expr` or `| guards = expr`) then optional `where`.
    MatchesAndWhere {
        /// Draft index of owning `Function`, `Bind`, or `Alternative`.
        owner: HsDraftNodeId,
        /// `=` or `->`.
        delim: HsMatchDelim,
    },
    /// Loop parsing guarded `| ...` matches for `owner`.
    MatchBranchLoop {
        /// Draft index of owning `Function`, `Bind`, or `Alternative`.
        owner: HsDraftNodeId,
        /// `=` or `->`.
        delim: HsMatchDelim,
    },
    /// After parsing one guard expression or pattern-guard expression, wrap and continue guard list.
    GuardItemDone {
        /// Draft index of `HaskellNodeKind::Guards`.
        guards: HsDraftNodeId,
        /// Optional `HaskellNodeKind::PatternGuard` awaiting its RHS expression (`HsDraftNodeId::NONE` for boolean guard).
        pat_guard: HsDraftNodeId,
    },
    /// Loop comma-separated guards inside `HaskellNodeKind::Guards` until `delim`.
    GuardsLoop {
        /// Draft index of `HaskellNodeKind::Guards`.
        guards: HsDraftNodeId,
        /// Draft index of owning `HaskellNodeKind::Match`.
        match_node: HsDraftNodeId,
        /// `=` or `->`.
        delim: HsMatchDelim,
    },
    /// After parsing a pattern-guard's LHS pattern, expect `<-` and parse its RHS expression.
    PatGuardAfterPat {
        /// Draft index of `HaskellNodeKind::Guards`.
        guards: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::PatternGuard`.
        pat_guard: HsDraftNodeId,
    },
    /// After parsing match RHS expression, attach to `match_node` and expand `owner` span.
    MatchAfterRhs {
        /// Draft index of `HaskellNodeKind::Match`.
        match_node: HsDraftNodeId,
        /// Draft index of owning `HaskellNodeKind::Function`, `Bind`, or `Alternative`.
        owner: HsDraftNodeId,
    },
    /// Check for optional trailing `where` clause on `owner` (`Function`, `Bind`, `Alternative`).
    OptionalWhere {
        /// Draft index of owning `Function`, `Bind`, or `Alternative`.
        owner: HsDraftNodeId,
    },
    /// Finalize `LocalBinds` after its `DeclBlockLoop` completes, updating `owner` span.
    FinishWhere {
        /// Draft index of owning `Function`, `Bind`, or `Alternative`.
        owner: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::LocalBinds`.
        binds: HsDraftNodeId,
    },
    /// Finalize a `TopSplice` declaration after its expression completes.
    FinishTopSplice {
        /// Draft index of `HaskellNodeKind::TopSplice`.
        splice: HsDraftNodeId,
    },
    /// Finalize `TypeSynonym` or `KindSignature` after its RHS type completes.
    FinishTypeSynonym {
        /// Draft index of `HaskellNodeKind::TypeSynonym` or `KindSignature`.
        syn: HsDraftNodeId,
    },
    /// Finalize `Class` or `Instance` after its `where` declaration block completes.
    FinishBlockDecl {
        /// Draft index of `HaskellNodeKind::Class` or `HaskellNodeKind::Instance`.
        decl: HsDraftNodeId,
        /// Draft index of `ClassDeclarations` or `InstanceDeclarations`.
        body: HsDraftNodeId,
    },
    /// Attach parsed type (`self.result`) to `decl` with `field`.
    AttachDeclType {
        /// Owning declaration draft index.
        decl: HsDraftNodeId,
        /// Incoming field role for the parsed type.
        field: HaskellField,
    },
    /// After optional `Context =>` on a `data` / `newtype` head, parse name, params, body, and deriving.
    DataHeadAfterContext {
        /// Draft index of `DataType`, `DataInstance`, or `Newtype`.
        decl: HsDraftNodeId,
        /// Algebraic declaration flavor (`Data` vs `Newtype`).
        flavor: HsDataDeclFlavor,
    },
    /// After parsing one `data` / `newtype` head context constraint, expect `=>` and attach `Context`.
    DataHeadAttachConstraint {
        /// Draft index of `DataType`, `DataInstance`, or `Newtype`.
        decl: HsDraftNodeId,
    },
    /// Parse next `|`-separated ADT constructor inside `cons`, then trailing `deriving` clauses.
    DataConLoop {
        /// Draft index of `HaskellNodeKind::DataType` or `DataInstance`.
        decl: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::DataConstructors`.
        cons: HsDraftNodeId,
    },
    /// After one ADT constructor finishes, continue on `|` or parse `deriving` clauses.
    DataConAfterOne {
        /// Draft index of `HaskellNodeKind::DataType` or `DataInstance`.
        decl: HsDraftNodeId,
        /// Draft index of `HaskellNodeKind::DataConstructors`.
        cons: HsDraftNodeId,
    },
    /// After a `newtype` constructor finishes, parse trailing `deriving` clauses.
    FinishNewtypeCon {
        /// Draft index of `HaskellNodeKind::Newtype` or `DataInstance`.
        decl: HsDraftNodeId,
    },
    /// After parsing existential context constraint on a data constructor, expect `=>` and attach `Context`.
    DataConAttachConstraint {
        /// Draft index of `DataConstructor` or `NewtypeConstructor`.
        dc: HsDraftNodeId,
    },
    /// Dispatch record, prefix, or infix body of a data constructor after optional `forall`/`Context =>`.
    DataConBody {
        /// Draft index of `DataConstructor` or `NewtypeConstructor`.
        dc: HsDraftNodeId,
    },
    /// Iteratively parse record fields `a, b :: Type` inside `Con { ... }`.
    RecordConFieldsLoop {
        /// Draft index of enclosing `Record`.
        rec: HsDraftNodeId,
        /// Draft index of `Fields` container.
        fields: HsDraftNodeId,
    },
    /// Attach parsed field type to `FieldDecl` inside a record constructor.
    RecordConFieldAfterType {
        /// Draft index of `FieldDecl`.
        field_decl: HsDraftNodeId,
    },
    /// Iteratively parse positional argument types of a prefix ADT constructor.
    PrefixConArgsLoop {
        /// Draft index of `Prefix`.
        prefix: HsDraftNodeId,
    },
    /// Attach parsed argument type to `Prefix` constructor.
    PrefixConAppendArg {
        /// Draft index of `Prefix`.
        prefix: HsDraftNodeId,
    },
    /// After LHS type operand of infix constructor `T1 :+: T2`, parse constructor op and RHS type.
    InfixConAfterLhs {
        /// Draft index of `Infix`.
        inf: HsDraftNodeId,
    },
    /// Attach RHS type operand to infix constructor `Infix`.
    InfixConAfterRhs {
        /// Draft index of `Infix`.
        inf: HsDraftNodeId,
    },
    /// Iteratively parse GADT constructors inside `data ... where` block.
    GadtConsLoop {
        /// Draft index of `DataType`, `DataInstance`, or `Newtype`.
        decl: HsDraftNodeId,
        /// Draft index of `GadtConstructors`.
        gcons: HsDraftNodeId,
    },
    /// After record `{ fields }` in a GADT record constructor `Con :: { ... } -> Res`, parse `-> Res`.
    GadtRecordAfterFields {
        /// Draft index of `GadtConstructor`.
        gc: HsDraftNodeId,
    },
    /// Iteratively parse zero or more `deriving [strategy] (Classes) [via Type]` clauses.
    DerivingLoop {
        /// Draft index of owning `DataType`, `DataInstance`, or `Newtype`.
        decl: HsDraftNodeId,
    },
    /// Attach derived class/tuple type to `Deriving` and check for optional `via <Type>`.
    DerivingAfterClasses {
        /// Draft index of owning `DataType`, `DataInstance`, or `Newtype`.
        decl: HsDraftNodeId,
        /// Draft index of `Deriving`.
        der: HsDraftNodeId,
    },
    /// Attach `via` target type to `Via` and continue `DerivingLoop`.
    DerivingAfterVia {
        /// Draft index of owning `DataType`, `DataInstance`, or `Newtype`.
        decl: HsDraftNodeId,
        /// Draft index of `Deriving`.
        der: HsDraftNodeId,
        /// Draft index of `Via`.
        via: HsDraftNodeId,
    },
    /// Parse LHS of `type instance LHS = RHS`, expect `=`, then parse RHS.
    TypeInstanceAfterLhs {
        /// Draft index of `TypeInstance`.
        node: HsDraftNodeId,
    },
    /// Iteratively parse equations inside a closed `type family ... where` block.
    TypeFamilyEqsLoop {
        /// Draft index of `TypeFamily`.
        node: HsDraftNodeId,
        /// Draft index of `Equations`.
        eqs: HsDraftNodeId,
    },
    /// After LHS of a closed type family equation, expect `=` and parse RHS.
    TypeFamilyEqAfterLhs {
        /// Draft index of `Equation`.
        eq: HsDraftNodeId,
    },
    /// Parse optional `forall` and `Context =>` constraints on `class`, `instance`, or standalone `deriving`.
    ClassOrInstContextLoop {
        /// Draft index of `Class`, `Instance`, or `DerivingInstance`.
        decl: HsDraftNodeId,
        /// Declaration variant.
        kind: HsClassOrInstKind,
    },
    /// After parsing one constraint before `=>`, expect `=>`, attach `Context`, and continue context loop.
    ClassOrInstAfterConstraint {
        /// Draft index of `Class`, `Instance`, or `DerivingInstance`.
        decl: HsDraftNodeId,
    },
    /// Iteratively parse head type arguments after class/instance `Name` until `|` / `where` / decl end.
    ClassOrInstHeadArgsLoop {
        /// Draft index of `Class`, `Instance`, or `DerivingInstance`.
        decl: HsDraftNodeId,
        /// Declaration variant.
        kind: HsClassOrInstKind,
    },
    /// Iteratively parse comma-separated types inside `default (T1, T2)`.
    DefaultTypesLoop {
        /// Draft index of `DefaultTypes`.
        decl: HsDraftNodeId,
    },
    /// After parsing `via <Type>` in standalone `deriving via T instance ...`, continue parsing `instance ...`.
    StandaloneDerivingAfterVia {
        /// Draft index of `DerivingInstance`.
        decl: HsDraftNodeId,
        /// Draft index of `Via`.
        via: HsDraftNodeId,
    },
    /// After parsing type of `foreign import/export`, attach to `Signature` and expand `decl`.
    ForeignAfterType {
        /// Draft index of `ForeignImport` or `ForeignExport`.
        decl: HsDraftNodeId,
        /// Draft index of `Signature`.
        sig: HsDraftNodeId,
    },
}
