# idiomatic-sh-ryo-operators

Typed relational calls, their schemas and worker-local query execution. The [capture recipe](../../../design/contracts/domain/operators/qa.md#reproduce-the-django-operator-capture) reproduces the original operator inputs, outputs and measurements.

## Domains

### compare

Compare typed expressions and bound row values.

### kernels

Execute prepared relational operators against table readers and writers.

### operator_catalog

Resolve operators, arguments and output schemas.

### prepare

Prepare an operator graph and its storage requirements.

### run

Run the graph with worker-local buffers and the caller’s store.

### stops

Resolve the graph nodes required for a requested result.
