# idiomatic-sh-ryo-operators

Typed relational calls, their schemas and worker-local query execution.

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
