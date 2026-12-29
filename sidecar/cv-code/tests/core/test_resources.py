import json

import cv2
import mash_cv.core.geometry as cv_geometry
import mash_cv.core.matching as cv_matching
import mash_cv.core.text as cv_text
import numpy as np
import pytest
from mash_cv.core.templates import TemplateLoadError, ce_artwork_paths

from ..cv_helpers import _make_bgr_image


def test_ce_artwork_uses_only_the_installed_variants_for_the_same_card(tmp_path):
    card = tmp_path / "ces/2401/card_ce.png"
    card.parent.mkdir(parents=True)
    card.touch()
    assert ce_artwork_paths(str(card)) == (str(card),)

    male = card.with_name("card_ce_male.png")
    male.touch()
    assert ce_artwork_paths(str(card)) == (str(card), str(male))
    for other in (tmp_path / "ces/12401/card_ce.png", card.with_name("custom.png")):
        assert ce_artwork_paths(str(other)) == (str(other),)


class TestLoadTemplates:
    @pytest.mark.parametrize("append", [False, True])
    def test_unreadable_png_returns_template_key_and_path(self, cv_session, tmp_path, append):
        nested = tmp_path / "battle"
        nested.mkdir()
        broken = nested / "attack.png"
        broken.write_bytes(b"not a PNG")

        with pytest.raises(TemplateLoadError) as caught:
            cv_session.store.load_templates(str(tmp_path), append=append, key_prefix="shared")
        result = caught.value.response
        assert result["errorCode"] == "template_load_failed"
        assert result["templateKey"] == "shared/battle/attack"
        assert result["templatePath"] == str(broken)
        assert "shared/battle/attack" in result["error"]
        assert str(broken) in result["error"]

    def test_missing_directory(self, cv_session):
        with pytest.raises(TemplateLoadError) as caught:
            cv_session.store.load_templates("/nonexistent/path")
        assert caught.value.response["templatePath"] == "/nonexistent/path"


class TestOcrRegion:
    def test_returns_fragments_and_joined_text(self, cv_session, monkeypatch):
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

        monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: FakeOcr())
        result = cv_text._ocr_region(cv_session.ocr_service, img, {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0})
        assert result["fullText"] == "MENU\n強化"
        assert len(result["fragments"]) == 2
        assert result["fragments"][0]["text"] == "MENU"

    def test_loads_png_files(self, cv_session, tmp_path):
        tmpl = np.zeros((20, 30), dtype=np.uint8)
        cv2.imwrite(str(tmp_path / "btn_ok.png"), tmpl)
        cv2.imwrite(str(tmp_path / "btn_cancel.png"), tmpl)

        result = cv_session.store.load_templates(str(tmp_path))
        assert result == {"ok": True, "count": 2}
        assert "btn_ok" in cv_session.store.templates
        assert "btn_cancel" in cv_session.store.templates

    def test_ignores_non_png(self, cv_session, tmp_path):
        (tmp_path / "readme.txt").write_text("hello")
        tmpl = np.zeros((20, 30), dtype=np.uint8)
        cv2.imwrite(str(tmp_path / "icon.png"), tmpl)

        result = cv_session.store.load_templates(str(tmp_path))
        assert result["count"] == 1

    def test_loads_subdirectory_templates_by_configured_relative_key(self, cv_session, tmp_path):
        sub = tmp_path / "sub"
        sub.mkdir()
        tmpl = np.zeros((10, 10), dtype=np.uint8)
        cv2.imwrite(str(sub / "deep.png"), tmpl)

        result = cv_session.store.load_templates(str(tmp_path))
        assert result["count"] == 1
        assert "deep" not in cv_session.store.templates
        assert "sub/deep" in cv_session.store.templates

        loaded = cv_session.store.get_template("sub/deep")
        assert loaded is not None
        assert "sub/deep" in cv_session.store.templates


class TestLoadConfig:
    def test_missing_file(self, cv_session):
        result = cv_session.settings.load_config("/nonexistent/cv.json")
        assert result["ok"] is False
        assert "failed to load config" in result["error"]

    def test_loads_valid_config(self, cv_session, tmp_path):
        cfg = {
            "screens": {
                "Foo": {"detect": {"template": "t"}},
                "Bar": {"detect": {"template": "t"}},
            }
        }
        path = tmp_path / "cv.json"
        path.write_text(json.dumps(cfg))

        result = cv_session.settings.load_config(str(path))
        assert result == {"ok": True, "screens": 2}
        assert cv_session.settings.config == cfg


def test_crop_template_uses_normalized_template_region():
    tmpl = np.arange(100, dtype=np.uint8).reshape((10, 10))
    cropped = cv_geometry._crop_template(
        tmpl,
        {"x": 0.2, "y": 0.3, "w": 0.4, "h": 0.5},
    )
    assert cropped.shape == (5, 4)
    assert cropped[0, 0] == tmpl[3, 2]
    assert cropped[-1, -1] == tmpl[7, 5]


def test_resize_template_uses_requested_size():
    tmpl = np.arange(100, dtype=np.uint8).reshape((10, 10))
    resized = cv_matching._resize_template(tmpl, {"w": 22, "h": 17})
    assert resized.shape == (17, 22)


class TestSetServer:
    """Direct unit tests for ``_set_server`` — no subprocess, no OCR.

    These cover the contract the Rust side relies on: response shape,
    case normalization, JP-default for unknown values, and the
    invariant that flipping the server invalidates the cached OCR
    engine so the next ``find_supports`` rebuilds against the right
    rec model.
    """

    def test_set_server_to_cn_normalizes_and_resets_ocr(self, cv_session):

        # Pretend an OCR engine was already built — flipping servers
        # must drop it so the next call rebuilds against the new model.
        sentinel = object()
        cv_session.ocr_service.ocr_engine = sentinel

        resp = cv_session.ocr_service.set_server("cn")
        assert resp == {"ok": True, "server": "CN", "ocrReset": True}
        assert cv_session.ocr_service.current_server == "CN"
        assert cv_session.ocr_service.ocr_engine is None

    def test_set_server_no_op_keeps_ocr_cache(self, cv_session):

        sentinel = object()
        cv_session.ocr_service.ocr_engine = sentinel

        # Same server -> ocrReset=False, cached engine survives.
        resp = cv_session.ocr_service.set_server("JP")
        assert resp == {"ok": True, "server": "JP", "ocrReset": False}
        assert cv_session.ocr_service.ocr_engine is sentinel

    def test_set_server_unknown_value_falls_back_to_jp(self, cv_session):

        # An older Rust build that sends "us" should not crash the
        # sidecar; we coerce to JP and keep going.
        resp = cv_session.ocr_service.set_server("us")
        assert resp["ok"] is True
        assert resp["server"] == "JP"
        assert cv_session.ocr_service.current_server == "JP"

    def test_set_server_closes_worker_before_reset(self, cv_session):

        class Worker:
            reason = None

            def close(self, reason):
                self.reason = reason

        worker = Worker()
        cv_session.ocr_service.ocr_engine = worker

        cv_session.ocr_service.set_server("CN")

        assert worker.reason == "server-changed"
        assert cv_session.ocr_service.ocr_engine is None
