Feature: query
  @succeeds
  Scenario: Evaluates a source file batch and records findings
    When a batch of source files is queried with profiling enabled
    Then batch querying returns findings and a recorded execution profile

  @refuses
  Scenario: Refuses an empty source file batch
    When an empty batch of source files is queried
    Then batch querying refuses the empty batch
