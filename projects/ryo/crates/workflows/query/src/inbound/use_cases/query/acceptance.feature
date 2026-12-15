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
  Scenario: refused rule delegates to RefusalOutboundPort
    Given a query harness with a broken rule and a spanned RefusalOutboundPort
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
