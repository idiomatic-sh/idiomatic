//! Wire names observed at the run boundary and closed point mapping for operators.
use crate::compare::types::Function;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::schema::collection;
use crate::run::types::OperatorsPoint;
use instrumentation::{CountName, PointName, count_literal, point_literal};

/// Execution of a requested node.
pub(crate) const RUN: OperatorsPoint = OperatorsPoint::Run;

/// Materialization of a supplied relation.
pub(crate) const FILL: OperatorsPoint = OperatorsPoint::Fill;

/// Rows read by one kernel invocation.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Rows returned by a kernel or a provider.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");

/// Map every operator measurement point to its closed wire spelling.
macro_rules! operators_point_from {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        impl From<OperatorsPoint> for PointName {
            fn from(point: OperatorsPoint) -> Self {
                match point {
                    OperatorsPoint::Prepare => point_literal(b"operators.prepare"),
                    OperatorsPoint::PrepareStep(name) => match name {
                        $(OperatorName::$variant => const { point_literal(concat!("operators.prepare.", $word).as_bytes()) },)+
                        OperatorName::Join => const { point_literal(b"operators.prepare.select") },
                    },
                    OperatorsPoint::Bind(function) => match function {
                        Function::Camel => point_literal(b"operators.compare.bind.camel"),
                        Function::Concat => point_literal(b"operators.compare.bind.concat"),
                        Function::EndsWith => point_literal(b"operators.compare.bind.ends_with"),
                        Function::FloatTextGreaterOrEqual => {
                            point_literal(b"operators.compare.bind.float_text_gte")
                        }
                        Function::GlobAny => point_literal(b"operators.compare.bind.glob_any"),
                        Function::IntegerSuccessor => {
                            point_literal(b"operators.compare.bind.integer_successor")
                        }
                        Function::Kebab => point_literal(b"operators.compare.bind.kebab"),
                        Function::Lower => point_literal(b"operators.compare.bind.lower"),
                        Function::Matches => point_literal(b"operators.compare.bind.matches"),
                        Function::NaturalLess => point_literal(b"operators.compare.bind.natural_lt"),
                        Function::NumericGreaterOrEqual => {
                            point_literal(b"operators.compare.bind.numeric_gte")
                        }
                        Function::Pascal => point_literal(b"operators.compare.bind.pascal"),
                        Function::Snake => point_literal(b"operators.compare.bind.snake"),
                        Function::StartsWith => point_literal(b"operators.compare.bind.starts_with"),
                    },
                    OperatorsPoint::Shape => point_literal(b"operators.catalog.shape"),
                    OperatorsPoint::Run => point_literal(b"operators.run"),
                    OperatorsPoint::Stop => point_literal(b"operators.stop"),
                    OperatorsPoint::Fill => point_literal(b"operators.fill"),
                    OperatorsPoint::Kernel(name) => match name {
                        $(OperatorName::$variant => const { point_literal(concat!("operators.kernel.", $word).as_bytes()) },)+
                        OperatorName::Join => const { point_literal(b"operators.kernel.select") },
                    },
                    OperatorsPoint::Probe => point_literal(b"operators.kernel.antijoin.probe"),
                    OperatorsPoint::Band => point_literal(b"operators.kernel.select.band"),
                    OperatorsPoint::Adjacency => point_literal(b"operators.kernel.closure.adjacency"),
                    OperatorsPoint::Render => point_literal(b"operators.render"),
                }
            }
        }
    };
}
collection!(operators_point_from);
