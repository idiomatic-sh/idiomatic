Feature: validate

  @succeeds
  Scenario: a valid query
    Given a check port that accepts the query and a judge port that answers 3 steps
    When validate is called with the query
    Then the answer is a ValidateReport with the success summary relations and operators
    And steps is 3

  @refuses
  Scenario: the text is refused by the checks
    Given a check port that answers a CheckError
    When validate is called
    Then the answer is ValidateError::Refused with the RefusedQuery made from that CheckError

  @refuses
  Scenario: the typed checks inside the judge refuse
    Given a judge port that answers PlanError::Refused
    When validate is called
    Then the answer is ValidateError::Refused through the same From<CheckError> for RefusedQuery

  @fails
  Scenario Outline: the plan cannot be built
    Given a judge port that answers <plan_error>
    When validate is called
    Then the answer is ValidateError::Uncompilable
    And its span runs from byte 0 to the end of the root text

    Examples:
      | plan_error             |
      | PlanError::Unplanned   |
      | PlanError::MissingEmit |

  @refuses
  Scenario Outline: an unknown kind
    Given a judge port that answers PlanError::UnknownKind for a word
    And the local check port supplies <origin> for <where>
    When validate is called
    Then the answer is ValidateError::UnknownKind with origin <origin>

    Examples:
      | where                            | origin    |
      | in exactly one place in a module | Located   |
      | in exactly one place in the root | Located   |
      | nowhere                          | Unlocated |
      | more than once                   | Unlocated |

  @succeeds
  Scenario: no language linked
    Given a language port with empty kind vocabularies
    When validate is called with a query that compares a kind
    Then the judge is given the empty vocabularies
    And a successful judge response gives a valid report

  @refuses
  Scenario: a query with more than one fault
    Given a query with both a typed fault and an unknown kind
    When validate is called
    Then the answer is ValidateError::Refused with the supplied reason and origin

  @succeeds
  Scenario: a query with observations and a linked language
    Given a request with observations and a language port with kinds
    When validate is called
    Then the judge is given the checked query and the linked vocabularies
    And the report steps are the judge steps

  @succeeds
  Scenario: each collaborator method runs only on the paths that need it
    When validate is called once
    Then kind_vocabularies runs first, then connections, and check runs once
    And judge is called at most once, only when the check passes
    And summary is called once on judge success and locate once on UnknownKind only
