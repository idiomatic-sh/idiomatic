//! The `key_facts` concept's interface.

use super::types::{KeyBuild, KeyOutcome};
use crate::domain::model_view::types::PartState;
use crate::domain::node_projection::types::SyntaxFile;
use ruff_python_ast::{AnyNodeRef, ExprBinOp, ExprUnaryOp};

/// The `key_facts` concept interface.
pub(crate) trait KeyFacts {
    /// Both whole and keyed requests share one attempt per file, including partial results.
    /// Finds the class of every constant of `file`, by node id: one pass from the last node to the first, so an element's class is
    /// known before its tuple's is asked. A class is named by its last member in the file.
    fn keyed(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        state: &mut PartState,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
    );

    /// Writes the key of a signed number: the operand's number, negated under a minus.
    fn signed(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        operation: &ExprUnaryOp,
    ) -> KeyOutcome;

    /// Writes the key of `real ± imaginary`: a real number and an imaginary literal folded into one complex number.
    fn folded(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        operation: &ExprBinOp,
    ) -> KeyOutcome;

    /// Writes the key of `node` into the key in hand and answers the number it stands for, if any;
    /// `KeyOutcome::NotConstant` for a node that is no constant Python compares by value.
    fn key_words(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        node: AnyNodeRef<'_>,
    ) -> KeyOutcome;
}
