//! The `shape_facts` concept's interface.

use super::types::ShapeBuild;
use crate::domain::node_projection::types::SyntaxFile;

/// The `shape_facts` concept interface.
pub(crate) trait ShapeFacts {
    /// Finds the shape of every node of `file`, by node id: one pass from the last node to the first, so a child's class is known
    /// before the shape of what holds it is asked.
    fn shapes(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        build: &mut ShapeBuild<'_, impl ryo_language::Instruments>,
    );
}
