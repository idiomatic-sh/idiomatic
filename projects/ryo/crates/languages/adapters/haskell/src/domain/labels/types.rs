//! Haskell grammar field roles matching `tree-sitter-haskell` field IDs `1..=84` in exact order.

use ryo_language::{FieldCode, NameText};

/// Incoming child role under a Haskell AST production.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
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
pub(crate) enum Field {
    /// Edge has no named grammar field (`0`).
    #[default]
    None,
    /// `alias`: import alias module name (`1`).
    Alias,
    /// `alternative`: single case alternative (`2`).
    Alternative,
    /// `alternatives`: alternatives block of `case` or `\case` (`3`).
    Alternatives,
    /// `argument`: argument expression or type of `apply` (`4`).
    Argument,
    /// `arrow`: arrow token or wrapper (`5`).
    Arrow,
    /// `associativity`: fixity keyword (`6`).
    Associativity,
    /// `bind`: bound variable in as-pattern or invisible binder (`7`).
    Bind,
    /// `binds`: `where` or `let` local bindings (`8`).
    Binds,
    /// `body`: quasiquote body (`9`).
    Body,
    /// `calling_convention`: foreign calling convention (`10`).
    CallingConvention,
    /// `children`: sub-items of an export or import name (`11`).
    Children,
    /// `classes`: derived typeclass list (`12`).
    Classes,
    /// `classifier`: group classifier in transform comprehension (`13`).
    Classifier,
    /// `closed_family`: equations of a closed type family (`14`).
    ClosedFamily,
    /// `constraint`: typeclass constraint (`15`).
    Constraint,
    /// `constructor`: data or record constructor (`16`).
    Constructor,
    /// `constructors`: constructor list of a data/newtype declaration (`17`).
    Constructors,
    /// `context`: typeclass context (`18`).
    Context,
    /// `decl`: single declaration in `local_binds` (`19`).
    Decl,
    /// `declaration`: declaration inside class, instance, or quote (`20`).
    Declaration,
    /// `declarations`: declarations container (`21`).
    Declarations,
    /// `deriving`: deriving clause (`22`).
    Deriving,
    /// `determined`: determined variables in fundep or injectivity (`23`).
    Determined,
    /// `element`: element of a list, tuple, or children list (`24`).
    Element,
    /// `else`: false branch of `if ... then ... else` (`25`).
    Else,
    /// `entity`: foreign entity string (`26`).
    Entity,
    /// `equation`: single closed type family equation (`27`).
    Equation,
    /// `export`: single export entry (`28`).
    Export,
    /// `exports`: module export list (`29`).
    Exports,
    /// `expression`: child expression (`30`).
    Expression,
    /// `field`: single record field (`31`).
    #[strum(serialize = "field")]
    RecordSlot,
    /// `fields`: record fields container (`32`).
    Fields,
    /// `forall`: universal quantification prefix (`33`).
    Forall,
    /// `from`: lower bound of arithmetic sequence (`34`).
    From,
    /// `function`: function expression or type of `apply` (`35`).
    Function,
    /// `fundep`: single functional dependency (`36`).
    Fundep,
    /// `fundeps`: functional dependencies list (`37`).
    Fundeps,
    /// `guard`: single guard expression (`38`).
    Guard,
    /// `guards`: guards block on a match (`39`).
    Guards,
    /// `id`: unqualified identifier inside `qualified` or `do_module` (`40`).
    Id,
    /// `if`: condition expression of `if ... then ... else` (`41`).
    If,
    /// `implicit`: implicit parameter name (`42`).
    Implicit,
    /// `import`: single import declaration (`43`).
    Import,
    /// `imports`: module import block (`44`).
    Imports,
    /// `key`: key expression in transform comprehension (`45`).
    Key,
    /// `kind`: kind annotation (`46`).
    Kind,
    /// `left_operand`: left operand of `infix` or `left_section` (`47`).
    LeftOperand,
    /// `match`: right-hand side match of a function, bind, or alternative (`48`).
    Match,
    /// `matched`: matched variables in fundep (`49`).
    Matched,
    /// `minus`: unary minus operator in `negation` (`50`).
    Minus,
    /// `module`: module name (`51`).
    Module,
    /// `multiplicity`: linear arrow multiplicity (`52`).
    Multiplicity,
    /// `name`: declared or referenced name (`53`).
    Name,
    /// `names`: name list in signature or import (`54`).
    Names,
    /// `namespace`: namespace keyword (`type` / `pattern`) (`55`).
    Namespace,
    /// `number`: negated numeric literal (`56`).
    Number,
    /// `operator`: infix operator or section operator (`57`).
    Operator,
    /// `package`: package import string (`58`).
    Package,
    /// `parameter`: parameter type of function arrow or field (`59`).
    Parameter,
    /// `parens`: parenthesized function head (`60`).
    Parens,
    /// `pattern`: single pattern (`61`).
    Pattern,
    /// `patterns`: pattern sequence (`62`).
    Patterns,
    /// `precedence`: fixity precedence integer (`63`).
    Precedence,
    /// `qualifier`: single list comprehension qualifier (`64`).
    Qualifier,
    /// `qualifiers`: list comprehension qualifiers block (`65`).
    Qualifiers,
    /// `quantifier`: `forall` quantifier (`66`).
    Quantifier,
    /// `quoter`: quasiquote or quote identifier (`67`).
    Quoter,
    /// `result`: result type of function arrow or type family (`68`).
    Result,
    /// `right_operand`: right operand of `infix` or `right_section` (`69`).
    RightOperand,
    /// `role`: type role list (`70`).
    Role,
    /// `safety`: foreign safety specifier (`71`).
    Safety,
    /// `signature`: foreign or default signature (`72`).
    Signature,
    /// `statement`: single statement in `do` or `rec` (`73`).
    Statement,
    /// `step`: second element of arithmetic sequence (`74`).
    Step,
    /// `strategy`: deriving strategy (`75`).
    Strategy,
    /// `subfield`: nested field in `field_path` (`76`).
    Subfield,
    /// `synonym`: pattern synonym name (`77`).
    Synonym,
    /// `then`: true branch of `if ... then ... else` (`78`).
    Then,
    /// `to`: upper bound of arithmetic sequence (`79`).
    To,
    /// `transformation`: transformation expression in comprehension (`80`).
    Transformation,
    /// `type`: type expression (`81`).
    Type,
    /// `variable`: exported or imported variable (`82`).
    Variable,
    /// `variables`: quantified type variables (`83`).
    Variables,
    /// `via`: `deriving via` clause (`84`).
    Via,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        let raw: u16 = match field {
            Field::None => 0_u16,
            Field::Alias => 1_u16,
            Field::Alternative => 2_u16,
            Field::Alternatives => 3_u16,
            Field::Argument => 4_u16,
            Field::Arrow => 5_u16,
            Field::Associativity => 6_u16,
            Field::Bind => 7_u16,
            Field::Binds => 8_u16,
            Field::Body => 9_u16,
            Field::CallingConvention => 10_u16,
            Field::Children => 11_u16,
            Field::Classes => 12_u16,
            Field::Classifier => 13_u16,
            Field::ClosedFamily => 14_u16,
            Field::Constraint => 15_u16,
            Field::Constructor => 16_u16,
            Field::Constructors => 17_u16,
            Field::Context => 18_u16,
            Field::Decl => 19_u16,
            Field::Declaration => 20_u16,
            Field::Declarations => 21_u16,
            Field::Deriving => 22_u16,
            Field::Determined => 23_u16,
            Field::Element => 24_u16,
            Field::Else => 25_u16,
            Field::Entity => 26_u16,
            Field::Equation => 27_u16,
            Field::Export => 28_u16,
            Field::Exports => 29_u16,
            Field::Expression => 30_u16,
            Field::RecordSlot => 31_u16,
            Field::Fields => 32_u16,
            Field::Forall => 33_u16,
            Field::From => 34_u16,
            Field::Function => 35_u16,
            Field::Fundep => 36_u16,
            Field::Fundeps => 37_u16,
            Field::Guard => 38_u16,
            Field::Guards => 39_u16,
            Field::Id => 40_u16,
            Field::If => 41_u16,
            Field::Implicit => 42_u16,
            Field::Import => 43_u16,
            Field::Imports => 44_u16,
            Field::Key => 45_u16,
            Field::Kind => 46_u16,
            Field::LeftOperand => 47_u16,
            Field::Match => 48_u16,
            Field::Matched => 49_u16,
            Field::Minus => 50_u16,
            Field::Module => 51_u16,
            Field::Multiplicity => 52_u16,
            Field::Name => 53_u16,
            Field::Names => 54_u16,
            Field::Namespace => 55_u16,
            Field::Number => 56_u16,
            Field::Operator => 57_u16,
            Field::Package => 58_u16,
            Field::Parameter => 59_u16,
            Field::Parens => 60_u16,
            Field::Pattern => 61_u16,
            Field::Patterns => 62_u16,
            Field::Precedence => 63_u16,
            Field::Qualifier => 64_u16,
            Field::Qualifiers => 65_u16,
            Field::Quantifier => 66_u16,
            Field::Quoter => 67_u16,
            Field::Result => 68_u16,
            Field::RightOperand => 69_u16,
            Field::Role => 70_u16,
            Field::Safety => 71_u16,
            Field::Signature => 72_u16,
            Field::Statement => 73_u16,
            Field::Step => 74_u16,
            Field::Strategy => 75_u16,
            Field::Subfield => 76_u16,
            Field::Synonym => 77_u16,
            Field::Then => 78_u16,
            Field::To => 79_u16,
            Field::Transformation => 80_u16,
            Field::Type => 81_u16,
            Field::Variable => 82_u16,
            Field::Variables => 83_u16,
            Field::Via => 84_u16,
        };
        Self(raw)
    }
}

impl From<Field> for NameText<'static> {
    fn from(field: Field) -> Self {
        let text: &'static str = field.into();
        Self::from(text)
    }
}
