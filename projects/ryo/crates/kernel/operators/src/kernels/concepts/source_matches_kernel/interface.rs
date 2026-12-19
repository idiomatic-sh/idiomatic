//! Execute the bound source matches operation.
use crate::operator_catalog::errors::OperatorFault;
use regex::bytes::Regex;
use ryo_table::table::schema::Shape;

/// Search the checked span in each input row and publish matches in physical order.
pub(crate) trait SourceMatchesKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Search the checked span in each input row and publish matches in physical order.
    fn source_matches(
        &mut self,
        arguments: &Self::Arguments,
        pattern: &Result<Regex, OperatorFault>,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
