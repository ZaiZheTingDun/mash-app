"""Make source imports available to both pytest and its REPL/OCR subprocesses."""

import os
from pathlib import Path

import pytest


@pytest.fixture(autouse=True)
def source_pythonpath(monkeypatch):
    source = str(Path(__file__).resolve().parents[1])
    paths = [source, *filter(None, os.environ.get("PYTHONPATH", "").split(os.pathsep))]
    monkeypatch.setenv("PYTHONPATH", os.pathsep.join(paths))
    catalogs = Path(__file__).resolve().parents[3] / "src-tauri/tests/fixtures/catalogs"
    monkeypatch.setenv("MASH_CV_SERVANTS_JSON_PATH", str(catalogs / "servants.json"))


@pytest.fixture
def clean_cv():
    """Isolate cached assets and workers for direct recognition tests."""
    from mash_cv import cv

    def reset():
        cv._release_ocr()
        cv._current_server = "JP"
        cv.config = {"screens": {}}
        cv.templates_dir = None
        cv._servant_catalog_cache = None
        for cache in (
            cv.templates, cv.template_masks, cv.static_template_keys,
            cv.template_dirs, cv._template_source_paths, cv._face_cache,
            cv._icon_color_sig, cv._ce_template_cache,
        ):
            cache.clear()

    reset()
    yield
    reset()
