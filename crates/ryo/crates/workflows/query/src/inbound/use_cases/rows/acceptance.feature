Feature: query run table rows

  @succeeds
  Scenario: within the memory budget
    Given a rows harness within budget emitting 3 rows per file
    When rows runs with limit 2
    Then rows succeeds with total 3 and shown 2

  @refuses
  Scenario: exceeding the memory budget
    Given a rows harness whose resident memory exceeds its budget
    When rows runs with limit 20
    Then rows fails with MemoryBudgetExceeded

  @refuses
  Scenario: refused second query is numbered from one before reading memory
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
    Then rows fails with RunError Io for Memory
