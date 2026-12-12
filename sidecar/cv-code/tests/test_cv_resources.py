import json
import cv2
import numpy as np
import pytest
import mash_cv
from mash_cv.cv import TemplateLoadError
from .cv_helpers import (
    _make_bgr_image,
)

pytestmark = pytest.mark.usefixtures("clean_cv")


class TestLoadTemplates:
    @pytest.mark.parametrize("append", [False, True])
    def test_unreadable_png_returns_template_key_and_path(self, tmp_path, append):
        nested = tmp_path / "battle"
        nested.mkdir()
        broken = nested / "attack.png"
        broken.write_bytes(b"not a PNG")

        with pytest.raises(TemplateLoadError) as caught:
            mash_cv._load_templates(str(tmp_path), append=append, key_prefix="shared")
        result = caught.value.response
        assert result["errorCode"] == "template_load_failed"
        assert result["templateKey"] == "shared/battle/attack"
        assert result["templatePath"] == str(broken)
        assert "shared/battle/attack" in result["error"]
        assert str(broken) in result["error"]

    def test_missing_directory(self):
        with pytest.raises(TemplateLoadError) as caught:
            mash_cv._load_templates("/nonexistent/path")
        assert caught.value.response["templatePath"] == "/nonexistent/path"


class TestOcrRegion:
    def test_returns_fragments_and_joined_text(self, monkeypatch):
        img = _make_bgr_image(200, 100, bgr=(255, 255, 255))

        class FakeOcr:
            def __call__(self, _crop):
                return (
                    [
                        (
                            [[10, 10], [50, 10], [50, 30], [10, 30]],
                            "MENU",
                            0.98,
                        ),
                        (
                            [[60, 10], [120, 10], [120, 30], [60, 30]],
                            "強化",
                            0.97,
                        ),
                    ],
                    None,
                )

        from mash_cv import cv as _cv_module

        monkeypatch.setattr(_cv_module, "_get_ocr", lambda: FakeOcr())
        result = mash_cv._ocr_region(
            img, {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}
        )
        assert result["fullText"] == "MENU\n強化"
        assert len(result["fragments"]) == 2
        assert result["fragments"][0]["text"] == "MENU"

    def test_loads_png_files(self, tmp_path):
        tmpl = np.zeros((20, 30), dtype=np.uint8)
        cv2.imwrite(str(tmp_path / "btn_ok.png"), tmpl)
        cv2.imwrite(str(tmp_path / "btn_cancel.png"), tmpl)

        result = mash_cv._load_templates(str(tmp_path))
        assert result == {"ok": True, "count": 2}
        assert "btn_ok" in mash_cv.templates
        assert "btn_cancel" in mash_cv.templates

    def test_ignores_non_png(self, tmp_path):
        (tmp_path / "readme.txt").write_text("hello")
        tmpl = np.zeros((20, 30), dtype=np.uint8)
        cv2.imwrite(str(tmp_path / "icon.png"), tmpl)

        result = mash_cv._load_templates(str(tmp_path))
        assert result["count"] == 1

    def test_loads_subdirectory_templates_by_configured_relative_key(self, tmp_path):
        sub = tmp_path / "sub"
        sub.mkdir()
        tmpl = np.zeros((10, 10), dtype=np.uint8)
        cv2.imwrite(str(sub / "deep.png"), tmpl)

        result = mash_cv._load_templates(str(tmp_path))
        assert result["count"] == 1
        assert "deep" not in mash_cv.templates
        assert "sub/deep" in mash_cv.templates

        loaded = mash_cv._get_template("sub/deep")
        assert loaded is not None
        assert "sub/deep" in mash_cv.templates


class TestLoadConfig:
    def test_missing_file(self):
        result = mash_cv._load_config("/nonexistent/cv.json")
        assert result["ok"] is False
        assert "failed to load config" in result["error"]

    def test_loads_valid_config(self, tmp_path):
        cfg = {
            "screens": {
                "Foo": {"detect": {"template": "t"}},
                "Bar": {"detect": {"template": "t"}},
            }
        }
        path = tmp_path / "cv.json"
        path.write_text(json.dumps(cfg))

        result = mash_cv._load_config(str(path))
        assert result == {"ok": True, "screens": 2}
        assert mash_cv._get_config() == cfg


def test_crop_template_uses_normalized_template_region():
    tmpl = np.arange(100, dtype=np.uint8).reshape((10, 10))
    cropped = mash_cv._crop_template(
        tmpl,
        {"x": 0.2, "y": 0.3, "w": 0.4, "h": 0.5},
    )
    assert cropped.shape == (5, 4)
    assert cropped[0, 0] == tmpl[3, 2]
    assert cropped[-1, -1] == tmpl[7, 5]


def test_resize_template_uses_requested_size():
    tmpl = np.arange(100, dtype=np.uint8).reshape((10, 10))
    resized = mash_cv._resize_template(tmpl, {"w": 22, "h": 17})
    assert resized.shape == (17, 22)


class TestSetServer:
    """Direct unit tests for ``_set_server`` — no subprocess, no OCR.

    These cover the contract the Rust side relies on: response shape,
    case normalization, JP-default for unknown values, and the
    invariant that flipping the server invalidates the cached OCR
    engine so the next ``find_supports`` rebuilds against the right
    rec model.
    """

    def setup_method(self):
        from mash_cv import cv as _cv_module
        # Pin to JP at the top of every test so case-by-case
        # transitions are easy to reason about.
        _cv_module._current_server = "JP"
        _cv_module._ocr_engine = None

    def test_set_server_to_cn_normalizes_and_resets_ocr(self):
        from mash_cv import cv as _cv_module

        # Pretend an OCR engine was already built — flipping servers
        # must drop it so the next call rebuilds against the new model.
        sentinel = object()
        _cv_module._ocr_engine = sentinel

        resp = _cv_module._set_server("cn")
        assert resp == {"ok": True, "server": "CN", "ocrReset": True}
        assert _cv_module._current_server == "CN"
        assert _cv_module._ocr_engine is None

    def test_set_server_no_op_keeps_ocr_cache(self):
        from mash_cv import cv as _cv_module
        sentinel = object()
        _cv_module._ocr_engine = sentinel

        # Same server -> ocrReset=False, cached engine survives.
        resp = _cv_module._set_server("JP")
        assert resp == {"ok": True, "server": "JP", "ocrReset": False}
        assert _cv_module._ocr_engine is sentinel

    def test_set_server_unknown_value_falls_back_to_jp(self):
        from mash_cv import cv as _cv_module
        # An older Rust build that sends "us" should not crash the
        # sidecar; we coerce to JP and keep going.
        resp = _cv_module._set_server("us")
        assert resp["ok"] is True
        assert resp["server"] == "JP"
        assert _cv_module._current_server == "JP"

    def test_set_server_closes_worker_before_reset(self):
        from mash_cv import cv as _cv_module

        class Worker:
            reason = None

            def close(self, reason):
                self.reason = reason

        worker = Worker()
        _cv_module._ocr_engine = worker

        _cv_module._set_server("CN")

        assert worker.reason == "server-changed"
        assert _cv_module._ocr_engine is None
