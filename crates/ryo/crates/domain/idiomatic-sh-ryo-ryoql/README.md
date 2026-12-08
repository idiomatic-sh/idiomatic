# idiomatic-sh-ryo-ryoql

Read, link and validate RyoQL rule and fragment documents. Callers construct the reader, batch parser and checker with their instruments and catalogs. The [package specification](../../../design/contracts/domain/ryoql/spec.md#package-suites-and-migration) lists every replay and public-method measurement, with links to the independent build-139 capture.

## Domains

### binding

Bind a fragment’s required inputs at each call site.

### check

Link and validate source documents against the injected language and operation catalogs.

### checking

Check fragment contracts, relation names and expressions in the linked program.

### conditions

Locate a kind word in a linked expression and retain its source attribution.

### expanding

Expand module calls while preserving scope, step identity and provenance.

### linking

Resolve source imports and reject missing modules or import cycles.

### observation_inputs

Check the caller’s observation bindings for duplicates and conflicts with existing sources.

### operation_shapes

Interpret an operation’s argument roles when tracking relation reads and scoped references.

### parse

Read batches of rule roots or shared module catalogs using the injected syntax reader.

### program

Represent root programs, fragment programs and their ordered step records.

### program_line

Read declarations, calls and result clauses from located statements.

### program_text

Read complete programs and fragments with byte ranges for each source statement.

### query_syntax

Read SELECT clauses, calls, predicates and their ordered arguments.

### query_tokens

Read names, literals, punctuation and other source tokens.

### remapping

Rewrite a fragment’s internal step identities to the caller’s scope.

### rooting

Associate root steps and expanded steps with their lexical scope and source trace.

### syntax

Read individual RyoQL documents and complete bundles while preserving source identity.

### validation

Reject invalid sources, arguments, steps and observation declarations.
