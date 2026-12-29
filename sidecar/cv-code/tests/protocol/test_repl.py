import json
import subprocess
import sys

import cv2
import numpy as np
import pytest

from ..cv_helpers import (
    _build_template_png,
    _ce_target_pixel_size,
    _gradient_patch,
    _make_bgr_image,
    _save_image,
)
from ..paths import SCREENSHOTS, SUPPORT_FIXTURES


class TestREPL:
    """Spin up mash_cv as a subprocess and exercise the JSON-line protocol."""

    def _run(self, commands: list[dict]) -> list[dict]:
        input_text = "\n".join(json.dumps(c) for c in commands) + "\n"
        proc = subprocess.run(
            [sys.executable, "-m", "mash_cv"],
            input=input_text,
            capture_output=True,
            text=True,
            timeout=10,
        )
        lines = [l for l in proc.stdout.strip().splitlines() if l]
        return [json.loads(l) for l in lines]

    def test_quit(self):
        responses = self._run([{"cmd": "quit"}])
        assert responses == []

    def test_template_failure_code_is_shared_by_loading_and_matching_commands(self, tmp_path):
        image = tmp_path / "frame.png"
        _save_image(_make_bgr_image(200, 200), str(image))
        templates = tmp_path / "templates"
        templates.mkdir()
        broken = templates / "broken.png"
        broken.write_bytes(b"not a PNG")
        responses = self._run(
            [
                {"cmd": "load_templates", "dir": str(templates), "id": 1},
                {"cmd": "find_element", "templateKey": "missing", "imagePath": str(image), "id": 2},
                {"cmd": "find_region", "templatePath": str(broken), "imagePath": str(image), "id": 3},
                {
                    "cmd": "verify_support_ce",
                    "templatePath": str(broken),
                    "imagePath": str(image),
                    "region": {"x": 0, "y": 0, "w": 1, "h": 1},
                    "id": 4,
                },
                {"cmd": "quit"},
            ]
        )
        assert len(responses) == 4
        for req_id, response in enumerate(responses, start=1):
            assert response["id"] == req_id
            assert response["errorCode"] == "template_load_failed"
            assert response["error"].startswith("template load failed: ")
        assert responses[0]["templateKey"] == "broken"
        assert responses[0]["templatePath"] == str(broken)
        assert responses[1]["templateKey"] == "missing"
        assert responses[2]["templatePath"] == str(broken)
        assert responses[3]["templatePath"] == str(broken)

    def test_runtime_missing_template_error_preserves_request_id(self, tmp_path):
        path = tmp_path / "cv.json"
        path.write_text(json.dumps({"screens": {"Battle": {"detect": {"template": "missing"}}}}))
        image = tmp_path / "frame.png"
        _save_image(_make_bgr_image(200, 200), str(image))
        responses = self._run(
            [
                {"cmd": "load_config", "path": str(path), "id": 1},
                {"cmd": "detect", "imagePath": str(image), "screenNames": ["Battle"], "id": 2},
                {"cmd": "quit"},
            ]
        )
        assert responses[1]["id"] == 2
        assert responses[1]["errorCode"] == "template_load_failed"
        assert responses[1]["templateKey"] == "missing"

    def test_runtime_probe_does_not_hide_missing_template_as_empty_rows(self, tmp_path):
        image = tmp_path / "frame.png"
        _save_image(_make_bgr_image(200, 200), str(image))
        responses = self._run(
            [
                {"cmd": "find_rank_up_quest_rows", "imagePath": str(image), "id": 3},
                {"cmd": "ping", "id": 4},
                {"cmd": "quit"},
            ]
        )
        assert responses[0]["id"] == 3
        assert responses[0]["errorCode"] == "template_load_failed"
        assert responses[0]["templateKey"]
        assert "rows" not in responses[0]
        assert responses[1] == {"id": 4, "ok": True, "recognitionDiagnosticsVersion": 1}

    def test_unknown_command(self):
        responses = self._run([{"cmd": "nope"}, {"cmd": "quit"}])
        assert len(responses) == 1
        assert "error" in responses[0]

    def test_ping_does_not_load_pyav(self):
        input_text = json.dumps({"cmd": "ping"}) + "\n" + json.dumps({"cmd": "quit"}) + "\n"
        proc = subprocess.run(
            [
                sys.executable,
                "-c",
                (
                    "import json, sys; "
                    "from mash_cv import main; "
                    "main(); "
                    "print(json.dumps({'avLoaded': 'av' in sys.modules}))"
                ),
            ],
            input=input_text,
            capture_output=True,
            text=True,
            timeout=10,
        )
        lines = [l for l in proc.stdout.strip().splitlines() if l]
        assert json.loads(lines[0]) == {"ok": True, "recognitionDiagnosticsVersion": 1}
        assert json.loads(lines[-1]) == {"avLoaded": False}

    def test_set_server_cn_round_trip(self):
        # ``set_server`` should be a fire-and-forget no-op for the
        # sidecar protocol — it returns ``{ok: true, server: "CN",
        # ocrReset: ...}`` and the next command keeps working. This
        # exercises the wire format end-to-end through a real
        # subprocess so a regression in the REPL dispatch (e.g. a
        # missing ``elif action == "set_server"``) shows up here.
        responses = self._run(
            [
                {"cmd": "set_server", "server": "CN"},
                {"cmd": "set_server", "server": "JP"},
                {"cmd": "ping"},
                {"cmd": "quit"},
            ]
        )
        assert responses[0]["ok"] is True
        assert responses[0]["server"] == "CN"
        # ocrReset is True on the JP→CN flip because no OCR engine had
        # been built yet (None != engine), but False is also acceptable
        # if a future change pre-warms the engine — assert only the
        # field exists so the test stays focused on the protocol.
        assert "ocrReset" in responses[0]
        assert responses[1]["server"] == "JP"
        assert responses[2] == {"ok": True, "recognitionDiagnosticsVersion": 1}

    def test_release_ocr_is_idempotent(self):
        responses = self._run(
            [
                {"cmd": "release_ocr"},
                {"cmd": "release_ocr"},
                {"cmd": "quit"},
            ]
        )
        assert responses == [
            {"ok": True, "released": False},
            {"ok": True, "released": False},
        ]

    def test_detect_missing_image(self):
        responses = self._run(
            [
                {"cmd": "detect", "imagePath": "/tmp/__nonexistent__.png"},
                {"cmd": "quit"},
            ]
        )
        assert responses[0]["screen"] == "Unknown"

    def test_load_and_find(self, tmp_path):
        tmpl_dir = tmp_path / "templates"
        tmpl_dir.mkdir()
        patch = _gradient_patch(20)
        cv2.imwrite(str(tmpl_dir / "grad.png"), patch)

        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        patch_3ch = cv2.merge([patch, patch, patch])
        img[80:100, 80:100] = patch_3ch
        img_path = str(tmp_path / "scene.png")
        _save_image(img, img_path)

        responses = self._run(
            [
                {"cmd": "load_templates", "dir": str(tmpl_dir)},
                {
                    "cmd": "find_element",
                    "imagePath": img_path,
                    "templateKey": "grad",
                    "region": {"x": 0, "y": 0, "w": 1, "h": 1},
                    "threshold": 0.8,
                },
                {"cmd": "quit"},
            ]
        )

        assert responses[0] == {"ok": True, "count": 1}
        assert responses[1]["found"] is True

    def test_load_config_and_detect(self, tmp_path):
        tmpl_dir = tmp_path / "templates"
        tmpl_dir.mkdir()
        patch = _gradient_patch(20)
        cv2.imwrite(str(tmpl_dir / "grad.png"), patch)

        img = _make_bgr_image(200, 200, bgr=(200, 200, 200))
        patch_3ch = cv2.merge([patch, patch, patch])
        img[10:30, 10:30] = patch_3ch
        img_path = str(tmp_path / "scene.png")
        _save_image(img, img_path)

        cfg = {
            "screens": {
                "Foo": {
                    "detect": {
                        "template": "grad",
                        "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                        "threshold": 0.8,
                    }
                }
            }
        }
        cfg_path = tmp_path / "cv.json"
        cfg_path.write_text(json.dumps(cfg))

        responses = self._run(
            [
                {"cmd": "load_templates", "dir": str(tmpl_dir)},
                {"cmd": "load_config", "path": str(cfg_path)},
                {"cmd": "detect", "imagePath": img_path},
                {"cmd": "quit"},
            ]
        )

        assert responses[0] == {"ok": True, "count": 1}
        assert responses[1] == {"ok": True, "screens": 1}
        assert responses[2]["screen"] == "Foo"

    def test_invalid_json(self):
        proc = subprocess.run(
            [sys.executable, "-m", "mash_cv"],
            input='not json\n{"cmd":"quit"}\n',
            capture_output=True,
            text=True,
            timeout=10,
        )
        lines = [l for l in proc.stdout.strip().splitlines() if l]
        responses = [json.loads(l) for l in lines]
        assert len(responses) == 1
        assert "error" in responses[0]
        assert "invalid JSON" in responses[0]["error"]

    def test_find_region(self, tmp_path):
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])

        img = _make_bgr_image(200, 200, bgr=(180, 180, 180))
        img[80:100, 40:60] = patch_3ch

        img_path = str(tmp_path / "scene.png")
        tmpl_path = str(tmp_path / "tmpl.png")
        _save_image(img, img_path)
        cv2.imwrite(tmpl_path, patch)

        responses = self._run(
            [
                {
                    "cmd": "find_region",
                    "imagePath": img_path,
                    "templatePath": tmpl_path,
                    "threshold": 0.8,
                },
                {"cmd": "quit"},
            ]
        )

        assert len(responses) == 1
        assert responses[0]["found"] is True
        assert 0.19 <= responses[0]["region"]["x"] <= 0.21
        assert 0.39 <= responses[0]["region"]["y"] <= 0.41

    @pytest.mark.parametrize(
        "frame_size,icon_size",
        [
            ((1920, 1080), 84),
            ((2560, 1440), 112),
            ((1280, 720), 56),
        ],
    )
    def test_find_region_matches_fixed_size_outfit(self, tmp_path, frame_size, icon_size):
        # The source asset is larger and transparent; matching must resize it
        # and composite its background without searching multiple scales.
        rng = np.random.default_rng(210)
        template = np.zeros((128, 128, 4), dtype=np.uint8)
        template[8:120, 8:120, :3] = rng.integers(0, 256, (112, 112, 3), dtype=np.uint8)
        template[8:120, 8:120, 3] = 255
        alpha = template[:, :, 3:4].astype(np.float32) / 255.0
        icon = cv2.resize(
            (template[:, :, :3] * alpha + 224 * (1.0 - alpha)).astype(np.uint8),
            (icon_size, icon_size),
            interpolation=cv2.INTER_AREA,
        )
        width, height = frame_size
        image = _make_bgr_image(width, height, bgr=(224, 224, 224))
        left, top = round(width * 0.02), round(height * 0.90)
        image[top : top + icon_size, left : left + icon_size] = icon
        image_path = str(tmp_path / "outfit-scene.png")
        template_path = str(tmp_path / "outfit.png")
        _save_image(image, image_path)
        _save_image(template, template_path)
        request = {
            "cmd": "find_region",
            "imagePath": image_path,
            "templatePath": template_path,
            "region": {"x": 0.007, "y": 0.88, "w": 0.073, "h": 0.12},
            "templateSize": {"w": icon_size, "h": icon_size},
            "threshold": 0.62,
            "alphaMask": True,
            "alphaBackground": 224,
        }

        # A miss must still return its score for the runner's diagnostic log.
        responses = self._run(
            [
                request,
                {**request, "threshold": 1.01},
                {"cmd": "quit"},
            ]
        )

        match, miss = responses
        assert match["found"] is True
        assert match["score"] > 0.99
        assert "scale" not in match
        assert match["region"]["x"] == pytest.approx(left / width)
        assert match["region"]["y"] == pytest.approx(top / height)
        assert match["region"]["w"] == pytest.approx(icon_size / width)
        assert match["region"]["h"] == pytest.approx(icon_size / height)
        assert miss["found"] is False
        assert miss["score"] == pytest.approx(match["score"])

    def test_find_region_tries_explicit_scales(self, tmp_path):
        patch = _gradient_patch(20)
        template = np.zeros((24, 24, 4), dtype=np.uint8)
        template[2:22, 2:22, :3] = cv2.merge([patch] * 3)
        template[2:22, 2:22, 3] = 255
        scaled_template = cv2.resize(template, (36, 36), interpolation=cv2.INTER_CUBIC)
        alpha = scaled_template[:, :, 3:4].astype(np.float32) / 255.0
        scaled_gray = cv2.cvtColor(
            (scaled_template[:, :, :3].astype(np.float32) * alpha + 224 * (1.0 - alpha)).astype(np.uint8),
            cv2.COLOR_BGR2GRAY,
        )
        img = _make_bgr_image(200, 200, bgr=(180, 180, 180))
        img[80:116, 40:76] = cv2.merge([scaled_gray] * 3)

        img_path = str(tmp_path / "scaled-scene.png")
        tmpl_path = str(tmp_path / "scaled-tmpl.png")
        _save_image(img, img_path)
        cv2.imwrite(tmpl_path, template)

        responses = self._run(
            [
                {
                    "cmd": "find_region",
                    "imagePath": img_path,
                    "templatePath": tmpl_path,
                    "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
                    "threshold": 0.8,
                    "scales": [0.5, 1.0, 1.5],
                    "alphaMask": True,
                    "alphaBackground": 224,
                },
                {"cmd": "quit"},
            ]
        )

        assert len(responses) == 1
        assert responses[0]["found"] is True
        assert responses[0]["scale"] == 1.5
        assert 0.19 <= responses[0]["region"]["x"] <= 0.21
        assert 0.39 <= responses[0]["region"]["y"] <= 0.41

    def test_any_bond_slot_uses_badge_mask_without_requiring_icon_templates(self, tmp_path):
        frame = cv2.imread(str(SCREENSHOTS / "support/cn_grand_bond.png"))
        path = tmp_path / "grand.png"
        _save_image(cv2.resize(frame, (1280, 720), interpolation=cv2.INTER_AREA), str(path))
        request = {
            "cmd": "verify_support_ce",
            "imagePath": str(path),
            "templatePath": str(SUPPORT_FIXTURES / "ce_1972_card.png"),
            "region": {"x": .172, "y": .519, "w": .124, "h": .064},
            "threshold": .80,
        }
        ordinary, bond = self._run([
            {**request, "grandBondCeMode": None},
            {**request, "grandBondCeMode": "any"},
            {"cmd": "quit"},
        ])
        assert not ordinary["fullGatePassed"] and not ordinary["passed"]
        assert bond["passed"] and bond["threshold"] == .80
        assert bond["iconChecks"] == []

    def test_verify_support_ce_command(self, tmp_path):
        # Build a synthetic 2560x1440 screenshot with the CE icon stamped
        # into a known region, and the matching template on disk.
        img_w, img_h = 2560, 1440
        target_w, target_h = _ce_target_pixel_size(img_w, img_h)

        tmpl_path = str(tmp_path / "card_ce.png")
        icon_bgr = _build_template_png(tmpl_path, target_w, target_h)

        img = _make_bgr_image(img_w, img_h, bgr=(40, 40, 40))
        py, px = 600, 400
        img[py : py + target_h, px : px + target_w] = icon_bgr

        img_path = str(tmp_path / "scene.png")
        cv2.imwrite(img_path, img)

        region = {
            "x": (px - 20) / img_w,
            "y": (py - 20) / img_h,
            "w": (target_w + 60) / img_w,
            "h": (target_h + 60) / img_h,
        }

        responses = self._run(
            [
                {
                    "cmd": "verify_support_ce",
                    "imagePath": img_path,
                    "templatePath": tmpl_path,
                    "region": region,
                    "threshold": 0.7,
                },
                # And once more without a templatePath to exercise the
                # validation branch.
                {
                    "cmd": "verify_support_ce",
                    "imagePath": img_path,
                    "region": region,
                    "threshold": 0.7,
                },
                {"cmd": "quit"},
            ]
        )

        assert len(responses) == 2
        good = responses[0]
        assert good["passed"] is True, good
        assert good["score"] > 0.9, good

        bad = responses[1]
        assert bad["passed"] is False
        assert bad["score"] == 0.0
        assert "templatePath" in bad["error"]


class TestRegionTool:
    def test_cli_outputs_region(self, tmp_path):
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])

        img = _make_bgr_image(200, 200, bgr=(120, 120, 120))
        img[30:50, 60:80] = patch_3ch

        img_path = str(tmp_path / "scene.png")
        tmpl_path = str(tmp_path / "tmpl.png")
        _save_image(img, img_path)
        cv2.imwrite(tmpl_path, patch)

        proc = subprocess.run(
            [
                sys.executable,
                "-m",
                "mash_cv.tools.region",
                "--screenshot",
                img_path,
                "--template",
                tmpl_path,
                "--threshold",
                "0.8",
            ],
            capture_output=True,
            text=True,
            timeout=10,
        )
        result = json.loads(proc.stdout.strip())

        assert proc.returncode == 0
        assert result["found"] is True
        assert 0.29 <= result["region"]["x"] <= 0.31
        assert 0.14 <= result["region"]["y"] <= 0.16
        assert result["originalRegion"] == result["region"]
        assert result["paddedRoi"]["x"] < result["region"]["x"]
        assert result["paddedRoi"]["y"] < result["region"]["y"]

    def test_cli_outputs_padded_roi_with_custom_padding(self, tmp_path):
        patch = _gradient_patch(20)
        patch_3ch = cv2.merge([patch, patch, patch])

        img = _make_bgr_image(200, 200, bgr=(120, 120, 120))
        img[0:20, 0:20] = patch_3ch

        img_path = str(tmp_path / "scene.png")
        tmpl_path = str(tmp_path / "tmpl.png")
        _save_image(img, img_path)
        cv2.imwrite(tmpl_path, patch)

        proc = subprocess.run(
            [
                sys.executable,
                "-m",
                "mash_cv.tools.region",
                "--screenshot",
                img_path,
                "--template",
                tmpl_path,
                "--padding-x",
                "0.05",
                "--padding-y",
                "0.03",
                "--threshold",
                "0.8",
            ],
            capture_output=True,
            text=True,
            timeout=10,
        )
        result = json.loads(proc.stdout.strip())

        assert proc.returncode == 0
        assert result["found"] is True
        assert result["originalRegion"]["x"] == pytest.approx(0.0)
        assert result["originalRegion"]["y"] == pytest.approx(0.0)
        assert result["originalRegion"]["w"] == pytest.approx(0.1)
        assert result["originalRegion"]["h"] == pytest.approx(0.1)
        assert result["paddedRoi"]["x"] == pytest.approx(0.0)
        assert result["paddedRoi"]["y"] == pytest.approx(0.0)
        assert result["paddedRoi"]["w"] == pytest.approx(0.15)
        assert result["paddedRoi"]["h"] == pytest.approx(0.13)
