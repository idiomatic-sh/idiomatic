//! Bind content clauses before files run.
use crate::screen::concepts::compile::types::WitnessProgram;

use crate::screen::concepts::clauses::types::{
    BoundShapeClauses, BoundWordClauses, ClauseId, DerivedRequirements, PreparedClauses, RawClause,
    ShapeClauseDedup, WordClauseDedup, WordClauseOrigin,
};
use crate::screen::types::ScreenTarget;
use ryo_programs::bind::types::BoundPrograms;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::NameText;

/// Resolve literals using a single selected interner.
pub trait ClauseBindingServicePort: Send + Sync {
    /// Intern an additional witness literal.
    fn intern(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId;
    /// Intern shape clause.
    fn intern_shape_clause(
        &self,
        raw: &RawClause,
        kinds_vocab: &[NameText<'static>],
        fields_vocab: &[NameText<'static>],
        out: &mut BoundShapeClauses,
        dedup: &mut ShapeClauseDedup,
    ) -> ClauseId;
    /// Intern word clause.
    fn intern_word_clause(
        &self,
        raw: &RawClause,
        origin: WordClauseOrigin,
        words: &mut Dictionary,
        out: &mut BoundWordClauses,
        dedup: &mut WordClauseDedup,
    ) -> ClauseId;
    /// Bind clause atoms.
    fn bind_clause_atoms(
        &self,
        derived: &DerivedRequirements,
        bound: &BoundPrograms,
        target: ScreenTarget<'_>,
        words: &mut Dictionary,
        program: &WitnessProgram,
    ) -> PreparedClauses;
}
