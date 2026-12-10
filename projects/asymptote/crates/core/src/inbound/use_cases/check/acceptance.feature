Feature: check

  Rule: independent cache connections preserve complete results and rebuild invalid cache entries

    @succeeds
    Scenario Outline: a selected check runs after every session and preserves its report
      When the production cache is reopened after "<change>"
      Then every complete check report matches its expected lifecycle outcome

      Examples:
        | change |
        | no change |
        | source and tool output edit |
        | corrupted store |

  Rule: actual subprocess SARIF controls the product verdict

    @succeeds
    Scenario Outline: successful tool reports keep their SARIF meaning
      Given the check input "<input>"
      When the real SARIF tool is checked
      Then check answers "<expected>"

      Examples:
        | input | expected |
        | indexed | Changed, 1 new |
        | default-indices | Changed, 1 new |
        | pass | Pass, 0 new |

    @fails
    Scenario: unsuccessful SARIF execution cannot become a clean product
      Given the check input "unsuccessful"
      When the real SARIF tool is checked
      Then check answers "Undetermined, 0 new"

  Rule: check judges what the tools report against the lock, and executes all selected runs

    @succeeds
    Scenario Outline: check succeeds
      Given the check input "<input>"
      When check runs
      Then check answers "<expected>"

      Examples:
        | name  | input | expected            |
        | first | first | 2 new, ran          |
        | warm  | warm  | 2 new, ran       |
        | since | since | 2 introduced, ran   |
        | fix fails, check still runs | fix-fails | 2 new, ran; lint fix exited 2: cannot fix |
        | fix times out | fix-times-out | 2 new, ran; lint fix timed out after 60 s |
        | fix succeeds, nothing said | fix-succeeds | 2 new, ran |

    @refuses
    Scenario Outline: check refuses
      Given the check input "<input>"
      When check runs
      Then check answers "<expected>"

      Examples:
        | name    | input   | expected                          |
        | nowhere | nowhere | no asymptote.toml at or above `/elsewhere` |

  Rule: one literal manifest entry always produces one actual invocation

    @succeeds
    Scenario: two checks of an unchanged product each pass the literal argument through
      When the literal product is checked twice
      Then check answers "{fix}+{area}+{fix}+{area}"

  Rule: a perf tool is judged against the lock's best for each measure

    @succeeds
    Scenario Outline: perf judging succeeds
      When the measured product "<input>" is checked
      Then check answers "<expected>"

      Examples:
        | input       | expected |
        | held        | Pass; ran lint+bench+unit; regressed 0 unseeded 0 improved 0 resolved 0; best 100; operations 1 |
        | tolerated   | Pass; ran lint+bench+unit; regressed 0 unseeded 0 improved 0 resolved 0; best 100; operations 1 |
        | improved    | Pass; ran lint+bench+unit; regressed 0 unseeded 0 improved 1 resolved 0; best 70; operations 2 |
        | improved-fixing | Pass; ran lint+bench+unit; regressed 0 unseeded 0 improved 1 resolved 0; best 100; operations 1 |

    @refuses
    Scenario Outline: perf judging refuses
      When the measured product "<input>" is checked
      Then check answers "<expected>"

      Examples:
        | input     | expected |
        | regressed | Changed; ran lint+bench+unit; regressed 1 unseeded 0 improved 0 resolved 0; best 100; operations 1 |
        | beyond-tolerance | Changed; ran lint+bench+unit; regressed 1 unseeded 0 improved 0 resolved 0; best 100; operations 1 |
        | unseeded  | Changed; ran lint+bench+unit; regressed 0 unseeded 1 improved 0 resolved 0; best -; operations 0 |
        | resolved  | Changed; ran lint+bench+unit; regressed 0 unseeded 0 improved 0 resolved 1; best 100; operations 1 |

  Rule: check --groups runs only the tools of those groups and judges no record of the others

    @succeeds
    Scenario Outline: groups select the tools that run
      When the measured product "<input>" is checked
      Then check answers "<expected>"

      Examples:
        | input      | expected |
        | lint-group | Pass; ran lint; regressed 0 unseeded 0 improved 0 resolved 0; best 100; operations 1 |
        | perf-group | Changed; ran bench; regressed 1 unseeded 0 improved 0 resolved 0; best 100; operations 1 |
        | two-groups | Changed; ran lint+bench; regressed 0 unseeded 1 improved 0 resolved 0; best -; operations 0 |

    @succeeds
    Scenario Outline: a check of some groups keeps the runs of the others for the next check
      When the measured product "<input>" is checked
      Then check answers "<expected>"

      Examples:
        | input         | expected |
        | all-then-lint | Changed; ran lint+bench+unit; regressed 0 unseeded 1 improved 0 resolved 0; best -; operations 0; reused none |

    @fails
    Scenario Outline: a failing test tool fails the run and writes nothing to the lock
      When the measured product "<input>" is checked
      Then check answers "<expected>"

      Examples:
        | input        | expected |
        | failing-test | Undetermined; ran lint+bench+unit; regressed 0 unseeded 0 improved 0 resolved 0; best 100; operations 1 |
        | test-group   | Undetermined; ran unit; regressed 0 unseeded 0 improved 0 resolved 0; best -; operations 0 |

  Rule: check --diff <ref> scopes runs to changed targets or lock records and judges against the working-tree lock

    @succeeds
    Scenario Outline: diff checks respect working-tree ratchets and lockfile edits
      When the diff product "<input>" is checked against "main"
      Then check answers "<expected>"

      Examples:
        | input            | expected                                 |
        | target-scoped    | Pass; ran alpha; 0 new 0 resolved        |
        | unratcheted      | Changed; ran alpha; 1 new 0 resolved     |
        | ratcheted-up     | Pass; ran alpha; 0 new 0 resolved        |
        | unresolved-stale | Changed; ran alpha; 0 new 1 resolved     |
        | ratcheted-down   | Pass; ran alpha; 0 new 0 resolved        |
        | lock-only-edit   | Changed; ran alpha; 0 new 1 resolved     |
