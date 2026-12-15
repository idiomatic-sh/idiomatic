//! Construct the model lexical component for one worker.

use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::service::ModelNamesService;
use crate::types::ModelLookups;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::Instruments;
/// Bind a single set of lookups for all consumers on the worker.
pub(crate) fn new<I, L, D, F, R>(
    lexical: L,
    instruments: I,
    declare: D,
    define: F,
    resolve: R,
) -> ModelLookups<I, L>
where
    D: FnOnce(L, I) -> <PythonSemantics as SemanticProvider<I>>::Declarations<L>,
    F: FnOnce(
        L,
        <PythonSemantics as SemanticProvider<I>>::Declarations<L>,
        I,
    ) -> <PythonSemantics as SemanticProvider<I>>::Definitions<L>,
    R: FnOnce(
        L,
        <PythonSemantics as SemanticProvider<I>>::Declarations<L>,
        <PythonSemantics as SemanticProvider<I>>::Definitions<L>,
        <PythonSemantics as SemanticProvider<I>>::Names,
        I,
    ) -> <PythonSemantics as SemanticProvider<I>>::ModelResolution<L>,
    I: Instruments,
    L: ModelLexical + Clone,
{
    let names = ModelNamesService;
    let declarations = declare(lexical.clone(), instruments.clone());
    let definitions = define(lexical.clone(), declarations.clone(), instruments.clone());
    let resolution = resolve(
        lexical.clone(),
        declarations.clone(),
        definitions.clone(),
        names,
        instruments.clone(),
    );
    ModelLookups {
        lexical,
        names,
        declarations,
        definitions,
        resolution,
        instruments,
    }
}
