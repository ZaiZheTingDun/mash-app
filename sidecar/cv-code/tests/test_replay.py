"""Verify code selection through the same launcher used by frozen runtimes."""

import sys
from pathlib import Path

import pytest

from . import replay

LAUNCHER = Path(__file__).resolve().parents[2] / "cv-runtime" / "runtime_launcher.py"


def _write_package(folder):
    package = folder / "mash_cv"
    package.mkdir(parents=True)
    (package / "__init__.py").write_text(
        """import json
import sys
from pathlib import Path

def main():
    for line in sys.stdin:
        if json.loads(line)["cmd"] == "quit":
            return
        print(json.dumps({"source": Path(__file__).parents[1].name}), flush=True)
""",
        encoding="utf-8",
    )


@pytest.mark.parametrize("inherited", [False, True])
def test_runtime_loads_requested_relative_source(tmp_path, monkeypatch, inherited):
    _write_package(tmp_path / "candidate")
    if inherited:
        _write_package(tmp_path / "other")
        monkeypatch.setenv("MASH_CV_CODE_DIR", str(tmp_path / "other"))
    else:
        monkeypatch.delenv("MASH_CV_CODE_DIR", raising=False)
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(replay, "CASES", {})

    result = replay.replay([sys.executable, str(LAUNCHER)], Path("candidate"))

    assert result["ping"] == {"source": "candidate"}


def test_empty_source_cannot_fall_back_to_another_package(tmp_path, monkeypatch):
    _write_package(tmp_path / "other")
    monkeypatch.setenv("MASH_CV_CODE_DIR", str(tmp_path / "other"))
    monkeypatch.setenv("PYTHONPATH", str(tmp_path / "other"))
    monkeypatch.setattr(replay, "CASES", {})
    empty = tmp_path / "empty"
    empty.mkdir()

    with pytest.raises(FileNotFoundError, match="mash_cv"):
        replay.replay([sys.executable, str(LAUNCHER)], empty)
