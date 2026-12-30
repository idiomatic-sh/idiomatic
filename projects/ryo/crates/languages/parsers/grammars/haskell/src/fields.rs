//! Compact 1-byte Haskell grammar field roles, comment trivia spans, and parse summary schemas.

use crate::syntax::{HaskellNodeKind, HaskellWhitespacePresence};
use crate::tokens::HaskellTokenMask;
use ryo_parser::{FlatNode, SourceOffset, SourceSpan};

/// Compact 1-byte incoming structural field role for a Haskell AST child edge (`85` variants, `0..=84`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HaskellField {
    /// Edge has no named grammar field (`0`).
    None = 0,
    /// `alias`: import alias module name (`1`).
    Alias = 1,
    /// `alternative`: single case alternative (`2`).
    Alternative = 2,
    /// `alternatives`: alternatives block of `case` or `\case` (`3`).
    Alternatives = 3,
    /// `argument`: argument expression or type of `apply` (`4`).
    Argument = 4,
    /// `arrow`: arrow token or wrapper (`5`).
    Arrow = 5,
    /// `associativity`: fixity keyword (`6`).
    Associativity = 6,
    /// `bind`: bound variable in as-pattern or invisible binder (`7`).
    Bind = 7,
    /// `binds`: `where` or `let` local bindings (`8`).
    Binds = 8,
    /// `body`: quasiquote body (`9`).
    Body = 9,
    /// `calling_convention`: foreign calling convention (`10`).
    CallingConvention = 10,
    /// `children`: sub-items of an export or import name (`11`).
    Children = 11,
    /// `classes`: derived typeclass list (`12`).
    Classes = 12,
    /// `classifier`: group classifier in transform comprehension (`13`).
    Classifier = 13,
    /// `closed_family`: equations of a closed type family (`14`).
    ClosedFamily = 14,
    /// `constraint`: typeclass constraint (`15`).
    Constraint = 15,
    /// `constructor`: data or record constructor (`16`).
    Constructor = 16,
    /// `constructors`: constructor list of a data/newtype declaration (`17`).
    Constructors = 17,
    /// `context`: typeclass context (`18`).
    Context = 18,
    /// `decl`: single declaration in `local_binds` (`19`).
    Decl = 19,
    /// `declaration`: declaration inside class, instance, or quote (`20`).
    Declaration = 20,
    /// `declarations`: declarations container (`21`).
    Declarations = 21,
    /// `deriving`: deriving clause (`22`).
    Deriving = 22,
    /// `determined`: determined variables in fundep or injectivity (`23`).
    Determined = 23,
    /// `element`: element of a list, tuple, or children list (`24`).
    Element = 24,
    /// `else`: false branch of `if ... then ... else` (`25`).
    Else = 25,
    /// `entity`: foreign entity string (`26`).
    Entity = 26,
    /// `equation`: single closed type family equation (`27`).
    Equation = 27,
    /// `export`: single export entry (`28`).
    Export = 28,
    /// `exports`: module export list (`29`).
    Exports = 29,
    /// `expression`: child expression (`30`).
    Expression = 30,
    /// `field`: single record field (`31`).
    RecordSlot = 31,
    /// `fields`: record fields container (`32`).
    Fields = 32,
    /// `forall`: universal quantification prefix (`33`).
    Forall = 33,
    /// `from`: lower bound of arithmetic sequence (`34`).
    From = 34,
    /// `function`: function expression or type of `apply` (`35`).
    Function = 35,
    /// `fundep`: single functional dependency (`36`).
    Fundep = 36,
    /// `fundeps`: functional dependencies list (`37`).
    Fundeps = 37,
    /// `guard`: single guard expression (`38`).
    Guard = 38,
    /// `guards`: guards block on a match (`39`).
    Guards = 39,
    /// `id`: unqualified identifier inside `qualified` or `do_module` (`40`).
    Id = 40,
    /// `if`: condition expression of `if ... then ... else` (`41`).
    If = 41,
    /// `implicit`: implicit parameter name (`42`).
    Implicit = 42,
    /// `import`: single import declaration (`43`).
    Import = 43,
    /// `imports`: module import block (`44`).
    Imports = 44,
    /// `key`: key expression in transform comprehension (`45`).
    Key = 45,
    /// `kind`: kind annotation (`46`).
    Kind = 46,
    /// `left_operand`: left operand of `infix` or `left_section` (`47`).
    LeftOperand = 47,
    /// `match`: right-hand side match of a function, bind, or alternative (`48`).
    Match = 48,
    /// `matched`: matched variables in fundep (`49`).
    Matched = 49,
    /// `minus`: unary minus operator in `negation` (`50`).
    Minus = 50,
    /// `module`: module name (`51`).
    Module = 51,
    /// `multiplicity`: linear arrow multiplicity (`52`).
    Multiplicity = 52,
    /// `name`: declared or referenced name (`53`).
    Name = 53,
    /// `names`: name list in signature or import (`54`).
    Names = 54,
    /// `namespace`: namespace keyword (`type` / `pattern`) (`55`).
    Namespace = 55,
    /// `number`: negated numeric literal (`56`).
    Number = 56,
    /// `operator`: infix operator or section operator (`57`).
    Operator = 57,
    /// `package`: package import string (`58`).
    Package = 58,
    /// `parameter`: parameter type of function arrow or field (`59`).
    Parameter = 59,
    /// `parens`: parenthesized function head (`60`).
    Parens = 60,
    /// `pattern`: single pattern (`61`).
    Pattern = 61,
    /// `patterns`: pattern sequence (`62`).
    Patterns = 62,
    /// `precedence`: fixity precedence integer (`63`).
    Precedence = 63,
    /// `qualifier`: single list comprehension qualifier (`64`).
    Qualifier = 64,
    /// `qualifiers`: list comprehension qualifiers block (`65`).
    Qualifiers = 65,
    /// `quantifier`: `forall` quantifier (`66`).
    Quantifier = 66,
    /// `quoter`: quasiquote or quote identifier (`67`).
    Quoter = 67,
    /// `result`: result type of function arrow or type family (`68`).
    Result = 68,
    /// `right_operand`: right operand of `infix` or `right_section` (`69`).
    RightOperand = 69,
    /// `role`: type role list (`70`).
    Role = 70,
    /// `safety`: foreign safety specifier (`71`).
    Safety = 71,
    /// `signature`: foreign or default signature (`72`).
    Signature = 72,
    /// `statement`: single statement in `do` or `rec` (`73`).
    Statement = 73,
    /// `step`: second element of arithmetic sequence (`74`).
    Step = 74,
    /// `strategy`: deriving strategy (`75`).
    Strategy = 75,
    /// `subfield`: nested field in `field_path` (`76`).
    Subfield = 76,
    /// `synonym`: pattern synonym name (`77`).
    Synonym = 77,
    /// `then`: true branch of `if ... then ... else` (`78`).
    Then = 78,
    /// `to`: upper bound of arithmetic sequence (`79`).
    To = 79,
    /// `transformation`: transformation expression in comprehension (`80`).
    Transformation = 80,
    /// `type`: type expression (`81`).
    Type = 81,
    /// `variable`: exported or imported variable (`82`).
    Variable = 82,
    /// `variables`: quantified type variables (`83`).
    Variables = 83,
    /// `via`: `deriving via` clause (`84`).
    Via = 84,
}

impl HaskellField {
    /// Total number of Haskell structural field roles.
    pub const COUNT: usize = 85_usize;
}

/// Classification of Haskell trivia recorded alongside the token stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HaskellCommentKind {
    /// Line (`-- ...`) or nested block (`{- ... -}`) comment.
    Comment,
    /// Haddock documentation comment (`-- |`, `-- ^`, `{-|`, `{-^`).
    Haddock,
    /// C preprocessor directive line (`#ifdef`, `#if`, `#else`, `#endif`, etc.) or `#!` shebang.
    Cpp,
    /// GHC pragma (`{-# ... #-}`), also exposed as `HaskellNodeKind::Pragma` and in `comment_spans()`.
    Pragma,
}

/// Byte span and kind of one Haskell comment, haddock, pragma, or CPP directive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HaskellCommentSpan {
    /// Inclusive UTF-8 start byte offset.
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub end: SourceOffset,
    /// Trivia classification.
    pub kind: HaskellCommentKind,
}

impl HaskellCommentSpan {
    /// Construct a half-open [`SourceSpan`] for this comment or trivia slice.
    #[must_use = "returns the comment byte span"]
    #[inline]
    pub const fn span(self) -> SourceSpan {
        SourceSpan::new(self.start, self.end)
    }
}

/// Copyable lexical summary returned in `ParsedTree::extra` after parsing one Haskell file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HaskellParseSummary {
    /// Exact 128-bit bitset of Haskell lexical token kinds observed while lexing and flattening.
    pub tokens: HaskellTokenMask,
    /// Whether any whitespace or UTF-8 BOM appeared in this source file.
    pub whitespace: HaskellWhitespacePresence,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    pub bom_len: SourceOffset,
}

const _: () = assert!(
    size_of::<HaskellField>() == 1_usize,
    "HaskellField must be 1 byte"
);
const _: () = assert!(
    size_of::<FlatNode<HaskellNodeKind, HaskellField>>() == 16_usize,
    "FlatNode<HaskellNodeKind, HaskellField> must be exactly 16 bytes"
);
