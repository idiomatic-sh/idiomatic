# idiomatic-sh-ryo-relations

The catalog of built-in relations, their row schemas and their table encodings.

## Domains

### catalog

The catalog resolves relation and column identities from their declared names.

### cells

The fixed cell codec translates typed values, source spans and file positions to and from table words.

### description

Descriptions identify the origin, owner, vocabulary and language obligations of each relation.

### form

Relation forms determine how rows are filled, indexed or read directly from a tree.

### row_writer

Language adapters supply a typed writer for rows and partial reports.

### terms

The term vocabulary assigns stable symbol numbers to closed words and unknown reasons.
