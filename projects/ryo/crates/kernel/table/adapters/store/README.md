# idiomatic-sh-ryo-store

In-memory columnar table storage, worker size-class column pools and sendable packed populations for Ryo.

## Domains

### column_pool

Recycles column vectors and column lists per worker thread within bounded size classes and active-worker shares.

### tables

Implements `ryo_table` storage, lending cursors, lazy column indexes, packed transport blocks, populations and answer rows.
