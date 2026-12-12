"""Make source imports available to both pytest and its REPL/OCR subprocesses."""

import os

import pytest

from .paths import CODE_DIR, REPO_ROOT


@pytest.fixture(autouse=True)
def source_pythonpath(monkeypatch):
    source = str(CODE_DIR)
    paths = [source, *filter(None, os.environ.get("PYTHONPATH", "").split(os.pathsep))]
    monkeypatch.setenv("PYTHONPATH", os.pathsep.join(paths))
    catalogs = REPO_ROOT / "src-tauri/tests/fixtures/catalogs"
    monkeypatch.setenv("MASH_CV_SERVANTS_JSON_PATH", str(catalogs / "servants.json"))


@pytest.fixture
def cv_session():
    from mash_cv.core.session import CvSession

    session = CvSession()
    yield session
    session.close()
