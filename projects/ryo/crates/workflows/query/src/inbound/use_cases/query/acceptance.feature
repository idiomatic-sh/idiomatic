Feature: query

  @succeeds
  Scenario: valid query emits expected rows
    Given a query harness with two in-memory files
    When query runs the batch
    Then the first report contains 2 emitted rows

  @refuses
  Scenario: mixed batch answers in request order
    Given a batch with one valid request and one unknown source language request
    When query runs the batch
    Then slot 0 succeeds and slot 1 fails with SourceLanguage

  @refuses
  Scenario: refused rule delegates to refusal attribution
    Given a query harness with a broken rule and a spanned refusal callback
    When query runs the batch
    Then slot 0 fails with QueryError Rule

  @succeeds
  Scenario: warm cache hit skips load and scan
    Given a query harness primed with one completed cold run
    When query reruns the unchanged request on a fresh use case sharing the cache
    Then the rerun succeeds with 0 load calls and 0 scan calls

  @succeeds
  Scenario: single file edit invalidates warm cache
    Given a query harness primed with one completed cold run
    When query reruns after editing one file
    Then the rerun recomputes with updated row values

  @succeeds
  Scenario: empty corpus returns an empty report
    Given a query harness with an empty given corpus
    When query runs the batch
    Then the first report contains 0 emitted rows

  @succeeds
  Scenario: syntax skips and partial unknowns are preserved
    Given a query harness configured to report syntax skips and partial unknowns
    When query runs the batch
    Then the first report contains 1 skipped entry and 1 partial unknown

  @succeeds
  Scenario: unreadable cache store degrades to miss and succeeds
    Given a query harness backed by an unreadable cache store
    When query runs the batch
    Then the first report contains 1 emitted rows

  @fails
  Scenario: unavailable scheduler fails runnable requests
    Given a query harness backed by an unavailable scheduler
    When query runs the batch
    Then slot 0 fails with QueryError Execution

  @succeeds
  Scenario: rows within the memory budget
    Given a rows harness within budget emitting 3 rows per file
    When rows runs with limit 2
    Then rows succeeds with total 3 and shown 2

  @refuses
  Scenario: rows exceeding the memory budget
    Given a rows harness whose resident memory exceeds its budget
    When rows runs with limit 20
    Then rows fails with MemoryBudgetExceeded

  @refuses
  Scenario: refused second rows query is numbered from one before reading memory
    Given a rows harness where the second of two queries is refused by headings
    When rows runs with limit 20
    Then rows fails with Query naming rule 2 and never reads memory

  @succeeds
  Scenario: zero rows retains checked headings
    Given a rows harness with zero files and heading line_count
    When rows runs with limit 20
    Then rows succeeds with headings line_count, line, column and total 0

  @fails
  Scenario: memory probe failure returns Io error
    Given a rows harness whose memory probe is unreadable
    When rows runs with limit 20
    Then rows fails with QueryError Io for Memory
