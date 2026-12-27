//! Compact 1-byte Haskell AST production kinds and binary flags.

use crate::fields::HaskellField;
use crate::tokens::HaskellTokenKind;
use ryo_parser::FlatNode;

/// Closed 1-byte binary flag avoiding bare `bool` in production parser APIs and internals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HaskellFlag {
    /// Condition is absent or false.
    No,
    /// Condition is present or true.
    Yes,
}

/// Whether any whitespace or UTF-8 BOM appeared while lexing a Haskell source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HaskellWhitespacePresence {
    /// No whitespace or BOM bytes appeared in the source text.
    Absent,
    /// At least one whitespace or BOM byte appeared in the source text.
    Present,
}

/// Compact 1-byte Haskell 2010 + GHC AST production kind (`170` variants).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HaskellNodeKind {
    /// Root module file (`haskell`).
    Haskell = 0,
    /// Module header (`module Foo (...) where`).
    Header = 1,
    /// Export list container (`exports`).
    Exports = 2,
    /// Single export item (`export`).
    Export = 3,
    /// Re-exported module item (`module Foo`).
    ModuleExport = 4,
    /// Import section container (`imports`).
    Imports = 5,
    /// Single `import` declaration (`import`).
    Import = 6,
    /// Explicit or hiding import item list (`import_list`).
    ImportList = 7,
    /// Single named import item (`import_name`).
    ImportName = 8,
    /// Package import qualifier (`import_package`).
    ImportPackage = 9,
    /// Module name chain (`module`).
    Module = 10,
    /// Single module segment identifier (`module_id`).
    ModuleId = 11,
    /// Top-level declarations container (`declarations`).
    Declarations = 12,
    /// Function equation declaration (`function`).
    Function = 13,
    /// Parenthesized function head (`function_head_parens`).
    FunctionHeadParens = 14,
    /// Pattern binding or `do` bind (`bind`).
    Bind = 15,
    /// Right-hand side match with optional guards (`match`).
    Match = 16,
    /// Guard sequence (`guards`).
    Guards = 17,
    /// Pattern guard (`pattern_guard`).
    PatternGuard = 18,
    /// Local `where` or `let` binding container (`local_binds`).
    LocalBinds = 19,
    /// Type or kind signature (`signature`).
    Signature = 20,
    /// Fixity declaration (`infix`, `infixl`, `infixr`).
    Fixity = 21,
    /// `default` type list declaration (`default_types`).
    DefaultTypes = 22,
    /// `data` type declaration (`data_type`).
    DataType = 23,
    /// Data constructors container (`data_constructors`).
    DataConstructors = 24,
    /// Single data constructor (`data_constructor`).
    DataConstructor = 25,
    /// GADT constructors container (`gadt_constructors`).
    GadtConstructors = 26,
    /// Single GADT constructor (`gadt_constructor`).
    GadtConstructor = 27,
    /// `newtype` declaration (`newtype`).
    Newtype = 28,
    /// Single `newtype` constructor (`newtype_constructor`).
    NewtypeConstructor = 29,
    /// `type` synonym declaration (`type_synonym`).
    TypeSynonym = 30,
    /// `data family` declaration (`data_family`).
    DataFamily = 31,
    /// `data instance` declaration (`data_instance`).
    DataInstance = 32,
    /// `type family` declaration (`type_family`).
    TypeFamily = 33,
    /// `type instance` declaration (`type_instance`).
    TypeInstance = 34,
    /// Closed type family equations container (`equations`).
    Equations = 35,
    /// Single closed type family equation (`equation`).
    Equation = 36,
    /// Type family result signature (`type_family_result`).
    TypeFamilyResult = 37,
    /// Type family injectivity annotation (`type_family_injectivity`).
    TypeFamilyInjectivity = 38,
    /// Abstract associated family marker (`abstract_family`).
    AbstractFamily = 39,
    /// Associated type declaration (`associated_type`).
    AssociatedType = 40,
    /// `class` declaration (`class`).
    Class = 41,
    /// Class method declarations container (`class_declarations`).
    ClassDeclarations = 42,
    /// Functional dependencies container (`fundeps`).
    Fundeps = 43,
    /// Single functional dependency (`fundep`).
    Fundep = 44,
    /// `default` method signature (`default_signature`).
    DefaultSignature = 45,
    /// `instance` declaration (`instance`).
    Instance = 46,
    /// Instance method declarations container (`instance_declarations`).
    InstanceDeclarations = 47,
    /// Standalone `deriving instance` declaration (`deriving_instance`).
    DerivingInstance = 48,
    /// `deriving` clause on data or newtype (`deriving`).
    Deriving = 49,
    /// Deriving strategy (`stock`, `newtype`, `anyclass`).
    DerivingStrategy = 50,
    /// `via` clause in deriving (`via`).
    Via = 51,
    /// Pattern synonym declaration (`pattern_synonym`).
    PatternSynonym = 52,
    /// Constructor synonym list (`constructor_synonyms`).
    ConstructorSynonyms = 53,
    /// Single constructor synonym (`constructor_synonym`).
    ConstructorSynonym = 54,
    /// Foreign import declaration (`foreign_import`).
    ForeignImport = 55,
    /// Foreign export declaration (`foreign_export`).
    ForeignExport = 56,
    /// Foreign calling convention (`calling_convention`).
    CallingConvention = 57,
    /// Foreign safety modifier (`safety`).
    Safety = 58,
    /// Foreign entity descriptor (`entity`).
    Entity = 59,
    /// Role annotation declaration (`role_annotation`).
    RoleAnnotation = 60,
    /// Single type role (`type_role`).
    TypeRole = 61,
    /// Standalone kind signature (`kind_signature`).
    KindSignature = 62,
    /// Top-level Template Haskell splice (`top_splice`).
    TopSplice = 63,
    /// Pragma node (`{-# ... #-}`).
    Pragma = 64,
    /// Record field declarations container (`fields`).
    Fields = 65,
    /// Single record field declaration (`field`).
    FieldDecl = 66,
    /// Record field name (`field_name`).
    FieldName = 67,
    /// Record dot field path (`field_path`).
    FieldPath = 68,
    /// Record field pattern (`field_pattern`).
    FieldPattern = 69,
    /// Record field update (`field_update`).
    FieldUpdate = 70,
    /// Record construction or update expression/pattern/constructor (`record`).
    Record = 71,
    /// Strict field type (`strict_field`).
    StrictField = 72,
    /// Lazy field type (`lazy_field`).
    LazyField = 73,
    /// Function application expression or type (`apply`).
    Apply = 74,
    /// Infix operator application (`infix`).
    Infix = 75,
    /// Left operator section (`left_section`).
    LeftSection = 76,
    /// Right operator section (`right_section`).
    RightSection = 77,
    /// Unary negation (`negation`).
    Negation = 78,
    /// Lambda expression (`lambda`).
    Lambda = 79,
    /// `\case` expression (`lambda_case`).
    LambdaCase = 80,
    /// `\cases` expression (`lambda_cases`).
    LambdaCases = 81,
    /// `if ... then ... else ...` expression (`conditional`).
    Conditional = 82,
    /// Multi-way `if | ...` expression (`multi_way_if`).
    MultiWayIf = 83,
    /// `case ... of ...` expression (`case`).
    Case = 84,
    /// Case alternatives container (`alternatives`).
    Alternatives = 85,
    /// Single case alternative (`alternative`).
    Alternative = 86,
    /// `do` block (`do`).
    Do = 87,
    /// Qualified `do` module prefix (`do_module`).
    DoModule = 88,
    /// `rec` block inside `do` (`rec`).
    Rec = 89,
    /// `let ... in ...` expression (`let_in`).
    LetIn = 90,
    /// `let` statement in `do` or comprehension (`let`).
    Let = 91,
    /// List expression or pattern (`list`).
    List = 92,
    /// Empty list `[]` (`empty_list`).
    EmptyList = 93,
    /// List comprehension (`list_comprehension`).
    ListComprehension = 94,
    /// Qualifiers container (`qualifiers`).
    Qualifiers = 95,
    /// Comprehension generator `p <- e` (`generator`).
    Generator = 96,
    /// Transform list comprehension clause (`transform`).
    Transform = 97,
    /// Group clause in transform comprehension (`group`).
    Group = 98,
    /// Arithmetic sequence `[a..b]` (`arithmetic_sequence`).
    ArithmeticSequence = 99,
    /// Tuple expression, pattern, or type (`tuple`).
    Tuple = 100,
    /// Unit `()` (`unit`).
    Unit = 101,
    /// Unboxed tuple `(# ... #)` (`unboxed_tuple`).
    UnboxedTuple = 102,
    /// Unboxed unit `(# #)` (`unboxed_unit`).
    UnboxedUnit = 103,
    /// Unboxed sum `(# | #)` (`unboxed_sum`).
    UnboxedSum = 104,
    /// Parenthesized expression, pattern, or type (`parens`).
    Parens = 105,
    /// Record dot projection `e.f` (`projection`).
    Projection = 106,
    /// Record dot selector `.f` (`projection_selector`).
    ProjectionSelector = 107,
    /// Overloaded label `#foo` (`label`).
    Label = 108,
    /// Type application `@T` (`type_application`).
    TypeApplication = 109,
    /// Kind application (`kind_application`).
    KindApplication = 110,
    /// Explicit type annotation (`explicit_type`).
    ExplicitType = 111,
    /// Annotated kind/type node (`annotated`).
    Annotated = 112,
    /// Context constraint `C => T` (`context`).
    Context = 113,
    /// Universal quantification `forall a. T` (`forall`).
    Forall = 114,
    /// Required universal quantification `forall a -> T` (`forall_required`).
    ForallRequired = 115,
    /// Quantified variables list (`quantified_variables`).
    QuantifiedVariables = 116,
    /// Type binder (`type_binder`).
    TypeBinder = 117,
    /// Type parameter container (`type_params`).
    TypeParams = 118,
    /// Type pattern container (`type_patterns`).
    TypePatterns = 119,
    /// Linear function arrow (`linear_function`).
    LinearFunction = 120,
    /// Implicit parameter constraint (`implicit_parameter`).
    ImplicitParameter = 121,
    /// Implicit variable `?x` (`implicit_variable`).
    ImplicitVariable = 122,
    /// Promoted data constructor `'Foo` (`promoted`).
    Promoted = 123,
    /// Type-level star `*` (`star`).
    Star = 124,
    /// Inferred type variable `{a}` (`inferred`).
    Inferred = 125,
    /// Invisible binder `@a` (`invisible`).
    Invisible = 126,
    /// Pattern sequence (`patterns`).
    Patterns = 127,
    /// As-pattern `x@p` (`as`).
    AsPattern = 128,
    /// Irrefutable pattern `~p` (`irrefutable`).
    Irrefutable = 129,
    /// Strict pattern `!p` (`strict`).
    Strict = 130,
    /// View pattern `f -> p` (`view_pattern`).
    ViewPattern = 131,
    /// Wildcard pattern `_` (`wildcard`).
    Wildcard = 132,
    /// Qualified identifier `M.x` (`qualified`).
    Qualified = 133,
    /// Variable identifier (`variable`).
    Variable = 134,
    /// Constructor identifier (`constructor`).
    Constructor = 135,
    /// Symbolic operator (`operator`).
    Operator = 136,
    /// Symbolic constructor operator (`constructor_operator`).
    ConstructorOperator = 137,
    /// Generic name leaf (`name`).
    Name = 138,
    /// Export/import namespace specifier (`namespace`).
    Namespace = 139,
    /// Prefix operator expression `(+)` (`prefix_id`).
    PrefixId = 140,
    /// Infix backtick identifier `` `f` `` (`infix_id`).
    InfixId = 141,
    /// Prefix constructor/data declaration (`prefix`).
    Prefix = 142,
    /// Prefix list constructor `[]` (`prefix_list`).
    PrefixList = 143,
    /// Prefix tuple constructor `(,)` (`prefix_tuple`).
    PrefixTuple = 144,
    /// Prefix unboxed tuple constructor `(#,#)` (`prefix_unboxed_tuple`).
    PrefixUnboxedTuple = 145,
    /// Prefix unboxed sum constructor (`prefix_unboxed_sum`).
    PrefixUnboxedSum = 146,
    /// Export/import children list `(..)` (`children`).
    Children = 147,
    /// Wildcard export/import children `..` (`all_names`).
    AllNames = 148,
    /// Binding list (`binding_list`).
    BindingList = 149,
    /// Literal wrapper (`literal`).
    Literal = 150,
    /// Boolean literal wrapper (`boolean`).
    Boolean = 151,
    /// Integer literal (`integer`).
    Integer = 152,
    /// Floating-point literal (`float`).
    Float = 153,
    /// Character literal (`char`).
    Char = 154,
    /// String literal (`string`).
    String = 155,
    /// Template Haskell splice (`splice`).
    Splice = 156,
    /// Template Haskell quote (`quote`).
    Quote = 157,
    /// Typed Template Haskell quote (`typed_quote`).
    TypedQuote = 158,
    /// Quoted expression (`quoted_expression`).
    QuotedExpression = 159,
    /// Quoted pattern (`quoted_pattern`).
    QuotedPattern = 160,
    /// Quoted type (`quoted_type`).
    QuotedType = 161,
    /// Quoted declarations (`quoted_decls`).
    QuotedDecls = 162,
    /// Template Haskell quoted name `'f` / `''T` (`th_quoted_name`).
    ThQuotedName = 163,
    /// Quasiquote `[q|...|]` (`quasiquote`).
    Quasiquote = 164,
    /// Quasiquoter identifier (`quoter`).
    Quoter = 165,
    /// Quasiquote body text (`quasiquote_body`).
    QuasiquoteBody = 166,
    /// Special grammar wrapper (`special`).
    Special = 167,
    /// Modifier wrapper (`modifier`).
    Modifier = 168,
    /// Expression wrapper (`exp`).
    Exp = 169,
}

impl HaskellNodeKind {
    /// Total number of Haskell AST production kinds.
    pub const COUNT: usize = 170_usize;

    /// Whether `self` is guaranteed to own zero direct child AST productions.
    #[must_use = "returns whether this Haskell node kind is always a leaf"]
    #[inline]
    pub const fn is_leaf(self) -> HaskellFlag {
        if matches!(
            self,
            Self::AbstractFamily
                | Self::AllNames
                | Self::CallingConvention
                | Self::Char
                | Self::Constructor
                | Self::ConstructorOperator
                | Self::DerivingStrategy
                | Self::EmptyList
                | Self::Float
                | Self::ImplicitVariable
                | Self::ImportPackage
                | Self::Integer
                | Self::Label
                | Self::ModuleId
                | Self::Name
                | Self::Namespace
                | Self::Operator
                | Self::Pragma
                | Self::PrefixList
                | Self::PrefixTuple
                | Self::PrefixUnboxedSum
                | Self::PrefixUnboxedTuple
                | Self::QuasiquoteBody
                | Self::Safety
                | Self::Star
                | Self::String
                | Self::TypeRole
                | Self::UnboxedUnit
                | Self::Unit
                | Self::Variable
                | Self::Wildcard
        ) {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        }
    }
}

const _: () = assert!(
    size_of::<HaskellNodeKind>() == 1_usize,
    "HaskellNodeKind must be 1 byte"
);
const _: () = assert!(
    size_of::<HaskellField>() == 1_usize,
    "HaskellField must be 1 byte"
);
const _: () = assert!(
    size_of::<HaskellTokenKind>() == 1_usize,
    "HaskellTokenKind must be 1 byte"
);
const _: () = assert!(
    size_of::<FlatNode<HaskellNodeKind, HaskellField>>() == 16_usize,
    "FlatNode<HaskellNodeKind, HaskellField> must be exactly 16 bytes"
);
