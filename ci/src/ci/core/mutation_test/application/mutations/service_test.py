from ci.core.mutation_test.application.mutations.service import Service
from ci.core.mutation_test.domain.requests.types import Mutations
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Mutations("projects/demo", "mutations/cli", True, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
