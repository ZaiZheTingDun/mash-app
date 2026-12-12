"""Keep recognition independent of the sidecar's entry points and session."""

import ast
import re
from importlib.util import resolve_name

import pytest

from ..paths import CODE_DIR, TESTS_DIR

PACKAGE = CODE_DIR / "mash_cv"
ENTRY_POINTS = {"__init__", "__main__", "cv"}
CALLERS = {"mash_cv.commands", "mash_cv.protocol"} | {
    f"mash_cv.{module}" for module in ENTRY_POINTS
}
DOMAINS = ("battle", "support", "team", "detection", "quests", "enhancement")


def test_package_root_contains_only_entry_points():
    extra = [path.name for path in PACKAGE.glob("*.py") if path.stem not in ENTRY_POINTS]
    assert not extra, f"Move these mash_cv modules into their owning packages: {sorted(extra)}"


def test_module_names_follow_feature_convention():
    pattern = re.compile(r"test_[a-z][a-z0-9]*(_[a-z0-9]+)*")
    invalid = []
    for path in TESTS_DIR.rglob("*.py"):
        if not (path.name.startswith("test_") or path.name.endswith("_test.py")):
            continue
        if path.name.startswith("test_cv_") or not pattern.fullmatch(path.stem):
            invalid.append(path.relative_to(TESTS_DIR).as_posix())
    assert not invalid, f"Use test_<feature>.py without the redundant cv_ prefix: {sorted(invalid)}"


def imported_names(source, package):
    """Resolve each import at its original line, before any local renaming."""
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.Import):
            for alias in node.names:
                yield alias.lineno, alias.name
        elif isinstance(node, ast.ImportFrom):
            module = resolve_name("." * node.level + (node.module or ""), package)
            for alias in node.names:
                yield alias.lineno, f"{module}.{alias.name}"


def forbidden_imports(source, package):
    for line, name in imported_names(source, package):
        # mash_cv.__init__ re-exports main. Imports of individual subpackages are fine.
        if name in {"mash_cv", "mash_cv.main", "mash_cv.*"} or any(
            name == module or name.startswith(module + ".") for module in CALLERS
        ):
            yield line, name, "keep entry points, protocol and commands outside recognition"
        elif name == "mash_cv.core.session" or name.startswith("mash_cv.core.session."):
            yield line, name, "pass individual resources instead of CvSession"


def test_recognizers_do_not_import_callers_or_session():
    violations = []
    for domain in DOMAINS:
        for path in sorted((PACKAGE / domain).rglob("*.py")):
            relative = path.relative_to(PACKAGE.parent)
            package = ".".join(relative.parent.parts)
            source = path.read_text(encoding="utf-8")
            for line, name, reason in forbidden_imports(source, package):
                violations.append(f"{relative.as_posix()}:{line} imports {name} — {reason}")
    assert not violations, "\n" + "\n".join(violations)


@pytest.mark.parametrize(
    ("statement", "dependency"),
    [
        ("import os, mash_cv.commands.battle as handler", "mash_cv.commands.battle"),
        ("from ... import protocol as wire", "mash_cv.protocol"),
        ("from mash_cv.protocol.repl import _main_repl", "mash_cv.protocol.repl._main_repl"),
        ("from ...cv import main as start", "mash_cv.cv.main"),
        ("import mash_cv.__main__", "mash_cv.__main__"),
        ("import mash_cv as app", "mash_cv"),
        ("from mash_cv import main", "mash_cv.main"),
        ("from mash_cv import *", "mash_cv.*"),
        ("import mash_cv.core.session as state", "mash_cv.core.session"),
        ("from ...core import session as state", "mash_cv.core.session"),
        ("from ...core.session import CvSession as State", "mash_cv.core.session.CvSession"),
    ],
)
def test_import_check_reports_original_dependency_and_line(statement, dependency):
    violations = forbidden_imports(f"\n{statement}", "mash_cv.battle.cards")
    assert [(line, name) for line, name, _ in violations] == [(2, dependency)]


def test_import_check_allows_resources_and_unrelated_names():
    source = """
from mash_cv import core
from ..core.frames import FrameSource
from mash_cv.core.templates import TemplateStore as Store
from . import command_codes
from other.session import CvSession
import mash_cv.core.session_helpers
"""
    assert not list(forbidden_imports(source, "mash_cv.battle"))
