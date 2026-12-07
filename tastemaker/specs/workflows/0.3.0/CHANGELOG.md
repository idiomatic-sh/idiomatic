# workflows

## 0.3.0

The repository calls `check-product.yml`, `check-and-release.yml` and `release-verified.yml` through `workflow_call`. These workflows receive the selected rows or verified publication from their caller. Every other named workflow retains its manual dispatch entry point.

### Moving up from 0.2.0

Use the reusable trigger for the three reusable files. The caller conditions, permissions and triggers are verified in `ci/workflows_test.py`.

## 0.2.0

The descriptions state the `ci` spec's 0.2.0 triggers: a workflow starts by hand, and may also start on a pull request to main or a push to main, as `ci/workflows_test.py` allows (0.1.0 said its one trigger was `workflow_dispatch`). The content is unchanged: a workflow still names itself and `workflow_dispatch`.

### Moving up from 0.1.0

Nothing changes in a workflow.

## 0.1.0

The workflows under `.github/workflows/`, moved out of the `ci` spec when the repository root's `tastemaker.toml` opened: it places the `thin-workflow` template as `ci` did, applied at `.github/workflows`, and is closed, so a script among the workflows is a finding.
