//! Concrete named AST production kinds for Haskell (`tree-sitter-haskell`).

/// Every concrete named AST production in the Haskell grammar.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Node {
    /// Root module file (`haskell`).
    Haskell,
    /// Module header (`module Foo (...) where`).
    Header,
    /// Export list container (`exports`).
    Exports,
    /// Single export item (`export`).
    Export,
    /// Re-exported module item (`module Foo`).
    ModuleExport,
    /// Import section container (`imports`).
    Imports,
    /// Single `import` declaration (`import`).
    Import,
    /// Explicit or hiding import item list (`import_list`).
    ImportList,
    /// Single named import item (`import_name`).
    ImportName,
    /// Package import qualifier (`import_package`).
    ImportPackage,
    /// Module name chain (`module`).
    Module,
    /// Single module segment identifier (`module_id`).
    ModuleId,
    /// Top-level declarations container (`declarations`).
    Declarations,
    /// Function equation declaration (`function`).
    Function,
    /// Parenthesized function head (`function_head_parens`).
    FunctionHeadParens,
    /// Pattern binding or `do` bind (`bind`).
    Bind,
    /// Right-hand side match with optional guards (`match`).
    Match,
    /// Guard sequence (`guards`).
    Guards,
    /// Pattern guard (`pattern_guard`).
    PatternGuard,
    /// Local `where` or `let` binding container (`local_binds`).
    LocalBinds,
    /// Type or kind signature (`signature`).
    Signature,
    /// Fixity declaration (`infix`, `infixl`, `infixr`).
    Fixity,
    /// `default` type list declaration (`default_types`).
    DefaultTypes,
    /// `data` type declaration (`data_type`).
    DataType,
    /// Data constructors container (`data_constructors`).
    DataConstructors,
    /// Single data constructor (`data_constructor`).
    DataConstructor,
    /// GADT constructors container (`gadt_constructors`).
    GadtConstructors,
    /// Single GADT constructor (`gadt_constructor`).
    GadtConstructor,
    /// `newtype` declaration (`newtype`).
    Newtype,
    /// Single `newtype` constructor (`newtype_constructor`).
    NewtypeConstructor,
    /// `type` synonym declaration (`type_synomym` in grammar).
    TypeSynonym,
    /// `data family` declaration (`data_family`).
    DataFamily,
    /// `data instance` declaration (`data_instance`).
    DataInstance,
    /// `type family` declaration (`type_family`).
    TypeFamily,
    /// `type instance` declaration (`type_instance`).
    TypeInstance,
    /// Closed type family equations container (`equations`).
    Equations,
    /// Single closed type family equation (`equation`).
    Equation,
    /// Type family result signature (`type_family_result`).
    TypeFamilyResult,
    /// Type family injectivity annotation (`type_family_injectivity`).
    TypeFamilyInjectivity,
    /// Abstract associated family marker (`abstract_family`).
    AbstractFamily,
    /// Associated type declaration (`associated_type`).
    AssociatedType,
    /// `class` declaration (`class`).
    Class,
    /// Class method declarations container (`class_declarations`).
    ClassDeclarations,
    /// Functional dependencies container (`fundeps`).
    Fundeps,
    /// Single functional dependency (`fundep`).
    Fundep,
    /// `default` method signature (`default_signature`).
    DefaultSignature,
    /// `instance` declaration (`instance`).
    Instance,
    /// Instance method declarations container (`instance_declarations`).
    InstanceDeclarations,
    /// Standalone `deriving instance` declaration (`deriving_instance`).
    DerivingInstance,
    /// `deriving` clause on data or newtype (`deriving`).
    Deriving,
    /// Deriving strategy (`stock`, `newtype`, `anyclass`).
    DerivingStrategy,
    /// `via` clause in deriving (`via`).
    Via,
    /// Pattern synonym declaration (`pattern_synonym`).
    PatternSynonym,
    /// Constructor synonym list (`constructor_synonyms`).
    ConstructorSynonyms,
    /// Single constructor synonym (`constructor_synonym`).
    ConstructorSynonym,
    /// Foreign import declaration (`foreign_import`).
    ForeignImport,
    /// Foreign export declaration (`foreign_export`).
    ForeignExport,
    /// Foreign calling convention (`calling_convention`).
    CallingConvention,
    /// Foreign safety modifier (`safety`).
    Safety,
    /// Foreign entity descriptor (`entity`).
    Entity,
    /// Role annotation declaration (`role_annotation`).
    RoleAnnotation,
    /// Single type role (`type_role`).
    TypeRole,
    /// Standalone kind signature (`kind_signature`).
    KindSignature,
    /// Top-level Template Haskell splice (`top_splice`).
    TopSplice,
    /// Pragma node (`{-# ... #-}`).
    Pragma,
    /// Record field declarations container (`fields`).
    Fields,
    /// Single record field declaration (`field`).
    FieldDecl,
    /// Record field name (`field_name`).
    FieldName,
    /// Record dot field path (`field_path`).
    FieldPath,
    /// Record field pattern (`field_pattern`).
    FieldPattern,
    /// Record field update (`field_update`).
    FieldUpdate,
    /// Record construction or update expression/pattern/constructor (`record`).
    Record,
    /// Strict field type (`strict_field`).
    StrictField,
    /// Lazy field type (`lazy_field`).
    LazyField,
    /// Function application expression or type (`apply`).
    Apply,
    /// Infix operator application (`infix`).
    Infix,
    /// Left operator section (`left_section`).
    LeftSection,
    /// Right operator section (`right_section`).
    RightSection,
    /// Unary negation (`negation`).
    Negation,
    /// Lambda expression (`lambda`).
    Lambda,
    /// `\case` expression (`lambda_case`).
    LambdaCase,
    /// `\cases` expression (`lambda_cases`).
    LambdaCases,
    /// `if ... then ... else ...` expression (`conditional`).
    Conditional,
    /// Multi-way `if | ...` expression (`multi_way_if`).
    MultiWayIf,
    /// `case ... of ...` expression (`case`).
    Case,
    /// Case alternatives container (`alternatives`).
    Alternatives,
    /// Single case alternative (`alternative`).
    Alternative,
    /// `do` block (`do`).
    Do,
    /// Qualified `do` module prefix (`do_module`).
    DoModule,
    /// `rec` block inside `do` (`rec`).
    Rec,
    /// `let ... in ...` expression (`let_in`).
    LetIn,
    /// `let` statement in `do` or comprehension (`let`).
    Let,
    /// List expression or pattern (`list`).
    List,
    /// Empty list `[]` (`empty_list`).
    EmptyList,
    /// List comprehension (`list_comprehension`).
    ListComprehension,
    /// Qualifiers container (`qualifiers`).
    Qualifiers,
    /// Comprehension generator `p <- e` (`generator`).
    Generator,
    /// Transform list comprehension clause (`transform`).
    Transform,
    /// Group clause in transform comprehension (`group`).
    Group,
    /// Arithmetic sequence `[a..b]` (`arithmetic_sequence`).
    ArithmeticSequence,
    /// Tuple expression, pattern, or type (`tuple`).
    Tuple,
    /// Unit `()` (`unit`).
    Unit,
    /// Unboxed tuple `(# ... #)` (`unboxed_tuple`).
    UnboxedTuple,
    /// Unboxed unit `(# #)` (`unboxed_unit`).
    UnboxedUnit,
    /// Unboxed sum `(# | #)` (`unboxed_sum`).
    UnboxedSum,
    /// Parenthesized expression, pattern, or type (`parens`).
    Parens,
    /// Record dot projection `e.f` (`projection`).
    Projection,
    /// Record dot selector `.f` (`projection_selector`).
    ProjectionSelector,
    /// Overloaded label `#foo` (`label`).
    Label,
    /// Type application `@T` (`type_application`).
    TypeApplication,
    /// Kind application (`kind_application`).
    KindApplication,
    /// Explicit type annotation (`explicit_type`).
    ExplicitType,
    /// Annotated kind/type node (`annotated`).
    Annotated,
    /// Context constraint `C => T` (`context`).
    Context,
    /// Universal quantification `forall a. T` (`forall`).
    Forall,
    /// Required universal quantification `forall a -> T` (`forall_required`).
    ForallRequired,
    /// Quantified variables list (`quantified_variables`).
    QuantifiedVariables,
    /// Type binder (`type_binder`).
    TypeBinder,
    /// Type parameter container (`type_params`).
    TypeParams,
    /// Type pattern container (`type_patterns`).
    TypePatterns,
    /// Linear function arrow (`linear_function`).
    LinearFunction,
    /// Implicit parameter constraint (`implicit_parameter`).
    ImplicitParameter,
    /// Implicit variable `?x` (`implicit_variable`).
    ImplicitVariable,
    /// Promoted data constructor `'Foo` (`promoted`).
    Promoted,
    /// Type-level star `*` (`star`).
    Star,
    /// Inferred type variable `{a}` (`inferred`).
    Inferred,
    /// Invisible binder `@a` (`invisible`).
    Invisible,
    /// Pattern sequence (`patterns`).
    Patterns,
    /// As-pattern `x@p` (`as`).
    AsPattern,
    /// Irrefutable pattern `~p` (`irrefutable`).
    Irrefutable,
    /// Strict pattern `!p` (`strict`).
    Strict,
    /// View pattern `f -> p` (`view_pattern`).
    ViewPattern,
    /// Wildcard pattern `_` (`wildcard`).
    Wildcard,
    /// Qualified identifier `M.x` (`qualified`).
    Qualified,
    /// Variable identifier (`variable`).
    Variable,
    /// Constructor identifier (`constructor`).
    Constructor,
    /// Symbolic operator (`operator`).
    Operator,
    /// Symbolic constructor operator (`constructor_operator`).
    ConstructorOperator,
    /// Generic name leaf (`name`).
    Name,
    /// Export/import namespace specifier (`namespace`).
    Namespace,
    /// Prefix operator expression `(+)` (`prefix_id`).
    PrefixId,
    /// Infix backtick identifier `` `f` `` (`infix_id`).
    InfixId,
    /// Prefix constructor/data declaration (`prefix`).
    Prefix,
    /// Prefix list constructor `[]` (`prefix_list`).
    PrefixList,
    /// Prefix tuple constructor `(,)` (`prefix_tuple`).
    PrefixTuple,
    /// Prefix unboxed tuple constructor `(#,#)` (`prefix_unboxed_tuple`).
    PrefixUnboxedTuple,
    /// Prefix unboxed sum constructor (`prefix_unboxed_sum`).
    PrefixUnboxedSum,
    /// Export/import children list `(..)` (`children`).
    Children,
    /// Wildcard export/import children `..` (`all_names`).
    AllNames,
    /// Binding list (`binding_list`).
    BindingList,
    /// Literal wrapper (`literal`).
    Literal,
    /// Boolean literal wrapper (`boolean`).
    Boolean,
    /// Integer literal (`integer`).
    Integer,
    /// Floating-point literal (`float`).
    Float,
    /// Character literal (`char`).
    Char,
    /// String literal (`string`).
    String,
    /// Template Haskell splice (`splice`).
    Splice,
    /// Template Haskell quote (`quote`).
    Quote,
    /// Typed Template Haskell quote (`typed_quote`).
    TypedQuote,
    /// Quoted expression (`quoted_expression`).
    QuotedExpression,
    /// Quoted pattern (`quoted_pattern`).
    QuotedPattern,
    /// Quoted type (`quoted_type`).
    QuotedType,
    /// Quoted declarations (`quoted_decls`).
    QuotedDecls,
    /// Template Haskell quoted name `'f` / `''T` (`th_quoted_name`).
    ThQuotedName,
    /// Quasiquote `[q|...|]` (`quasiquote`).
    Quasiquote,
    /// Quasiquoter identifier (`quoter`).
    Quoter,
    /// Quasiquote body text (`quasiquote_body`).
    QuasiquoteBody,
    /// Special grammar wrapper (`special`).
    Special,
    /// Modifier wrapper (`modifier`).
    Modifier,
    /// Expression wrapper (`exp`).
    Exp,
}
