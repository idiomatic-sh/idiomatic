# idiomatic-sh-ryo-symbols

Ryo dictionaries give byte spellings dense IDs and preserve their meanings across worker snapshots.

## Domains

### history

Share immutable membership pages across retained snapshots and preserve each worker’s visible ID range.

### intern

Assign ordinary and reserved IDs in a writable layer, freeze its contents and seed an independent worker.

### lookup

Find an ordinary spelling, borrow the bytes at an ID and compare the identity of frozen snapshots.
