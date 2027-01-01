Feature: load
  @succeeds
  Scenario: Evaluates a valid Starlark query script into a typed rule
    When a valid Starlark query pack is loaded
    Then loading returns the compiled query rule

  @refuses
  Scenario: Refuses an empty Starlark load request
    When an empty Starlark load request is loaded
    Then loading refuses the empty request
