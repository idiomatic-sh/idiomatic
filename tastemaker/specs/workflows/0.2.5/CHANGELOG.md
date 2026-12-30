## 0.2.5

Offer `instrumentation` alongside `ryo`, `tastemaker` and `asymptote` in manual release dispatches.

## 0.2.4

Delegate workflow commands to portable features.

# workflows

## 0.2.3

Offer the SDK and both command line products in manual release dispatches.

## 0.2.2

Require check.yml, nightly.yml and release.yml and reject any additional files.

## 0.2.1

Describe PR checks, manual releases and scheduled nightly jobs.

## 0.2.0

The descriptions state the `ci` spec's 0.2.0 triggers: a workflow starts by hand, and may also start on a pull request to main or a push to main, as `ci/workflows_test.py` allows (0.1.0 said its one trigger was `workflow_dispatch`). The content is unchanged: a workflow still names itself and `workflow_dispatch`.

### Moving up from 0.1.0

Nothing changes in a workflow.

## 0.1.0

The workflows under `.github/workflows/`, moved out of the `ci` spec when the repository root's `tastemaker.toml` opened: it places the `thin-workflow` template as `ci` did, applied at `.github/workflows`, and is closed, so a script among the workflows is a finding.
