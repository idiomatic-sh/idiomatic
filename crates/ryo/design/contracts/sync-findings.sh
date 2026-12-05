#!/bin/bash
# sync-findings.sh "MESSAGE": copies the contract findings from the evidence repository into the findings worktree
# (branch claude/ryo-contract-sheets, off the perf tip 2a207464c), commits and pushes; the draft PR into
# claude/tm-one-path updates itself. Destination in the tree: crates/ryo/design/contracts/.
set -euo pipefail
SRC=/workspaces/ryo-poc-evidence/next/build/ports/stage2
W=/workspaces/ryo-contract-findings
DST=$W/crates/ryo/design/contracts
# .vale/ is the evidence folder's own copy of the repository's style; the tree reads the root's .vale/styles.
# The discovery inputs and the mapping stay in the evidence repository ($SRC/discovery-inputs, $SRC/mapping); they are
# not synced.
rsync -a --delete --exclude __pycache__ --exclude /.vale/ "$SRC/contracts/" "$DST/"
# The owner (2026-11-28): quotes are fine in the public PR, vulgarities are not. Scrub the copy, never the record.
grep -rlZ -i -E '[…]|[…]|[…]|\bwtf\b' "$DST" 2>/dev/null | xargs -0 -r sed -i -E \
  -e 's/[Ff]ucking //g; s/[Ff]ucking/[…]/g; s/[Ff]uck/[…]/g' \
  -e 's/[Dd]og ?[Ss]hit/[…]/g; s/[Bb]ull[…]/[…]/g; s/[Ss]hit/[…]/g' \
  -e 's/ \b[Ww][Tt][Ff]\b//g; s/\b[Ww][Tt][Ff]\b/[…]/g'
if grep -rqi -E '[…]|[…]|\bwtf\b' "$DST"; then echo "vulgarity left in the copy; not committing" >&2; exit 1; fi
git -C "$W" add crates/ryo/design/contracts
if git -C "$W" diff --cached --quiet; then echo "nothing new"; exit 0; fi
git -C "$W" commit -q -m "$1

Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>"
git -C "$W" push -q origin claude/ryo-contract-sheets
git -C "$W" log -1 --format='%h %s'
