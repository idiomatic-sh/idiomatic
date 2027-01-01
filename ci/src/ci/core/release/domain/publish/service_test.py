import pytest

from ci.core.release.domain.publish import service
from ci.core.release.domain.publish.errors import Refused
from ci.core.release.domain.publish.types import Product


def test_sdk_publication_requires_the_library_package():
    sdk = Product("demo", "idiomatic-sh-demo-sdk", "1.0.0", "MIT", "", True, None, ())
    assert service.verified_product([sdk], "refs/tags/idiomatic-sh-demo-v1.0.0") == sdk


def test_command_package_is_not_a_library():
    cmd = Product("demo", "idiomatic-sh-demo", "1.0.0", "MIT", "", True, None, ())
    with pytest.raises(Refused, match="requires the manifest tag"):
        service.verified_product([cmd], "refs/tags/idiomatic-sh-demo-v1.0.0")


def test_standalone_instrumentation_crate_requires_its_own_package_name():
    crate = Product("instrumentation", "idiomatic-instrumentation", "0.1.1", "MIT", "", True, None, ())
    assert service.verified_product([crate], "refs/tags/idiomatic-sh-instrumentation-v0.1.1") == crate
    wrong = Product("instrumentation", "idiomatic-sh-instrumentation-sdk", "0.1.1", "MIT", "", True, None, ())
    with pytest.raises(Refused, match="requires the manifest tag"):
        service.verified_product([wrong], "refs/tags/idiomatic-sh-instrumentation-v0.1.1")


@pytest.mark.parametrize(
    ("publish", "expected"),
    [
        (None, True),
        (True, True),
        (False, False),
        ([], False),
        (["private"], False),
        (["crates-io"], True),
        (["private", "crates-io"], True),
    ],
)
def test_publishable_to_registry_requires_default_or_explicit_registry_membership(publish, expected) -> None:
    assert service.publishable_to_registry(publish, "crates-io") is expected


@pytest.mark.parametrize(
    ("printed", "matches"),
    [
        ("tm 0.1.0 (python 0.1.0)\n", True),
        ("tm 0.1.0 ()\n", True),
        ("tm 0.1.1 (python 0.1.0)\n", False),
        ("tm 0.1.0 (python 0.1.0\n", False),
        ("tm 0.1.0\n", False),
    ],
)
def test_tastemaker_reports_its_version_with_its_provider_catalog(printed, matches) -> None:
    product = Product("tastemaker", "idiomatic-sh-tastemaker", "0.1.0", "MIT", "", False, "tm", (), True)
    assert service.version_matches(product, printed) is matches
