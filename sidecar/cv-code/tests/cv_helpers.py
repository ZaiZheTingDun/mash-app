import os

import cv2
import numpy as np


def _make_bgr_image(width: int, height: int, bgr=(0, 0, 0)) -> np.ndarray:
    img = np.zeros((height, width, 3), dtype=np.uint8)
    img[:] = bgr
    return img


def _save_image(img: np.ndarray, path: str):
    cv2.imwrite(path, img)


def _gradient_patch(size: int = 20) -> np.ndarray:
    """Grayscale patch with non-zero variance (so template matching is stable)."""
    return np.tile(np.arange(size, dtype=np.uint8) * 12, (size, 1))


# Mirrors the Rust constant in src-tauri/src/runner.rs (BATTLE_SCENE_REGION).
BATTLE_SCENE_REGION = {"x": 0.587, "y": 0.0, "w": 0.16, "h": 0.062}


_TEST_TEMPLATES_DIR = os.path.join(os.path.dirname(__file__), "test_data", "templates")


_TEST_SCREENSHOTS_DIR = os.path.join(os.path.dirname(__file__), "test_data", "screenshots")


_SUPPORT_FIXTURES_DIR = os.path.join(os.path.dirname(__file__), "test_data", "support")


# Production templates (RGBA command_icon_*.png live here, not in the
# pruned tests/test_data/templates/ copy). Resolved relative to repo root.
# Templates moved under per-server folders during the CN-server work; the
# JP set is the long-standing default and is what the command-card /
# attack-button tests were written against, so we use that as the
# "production" baseline.
_PROD_TEMPLATES_DIR = os.path.normpath(
    os.path.join(
        os.path.dirname(__file__),
        "..",
        "..",
        "..",
        "src-tauri",
        "resources",
        "servers",
        "jp",
        "templates",
    )
)


# Per-server production templates. Used by tests that exercise CN-specific
# behaviour (different label glyphs / digit fonts) and need the real
# bundle rather than the pruned tests/test_data/ copy.
_REPO_ROOT = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))


_PROD_CN_TEMPLATES_DIR = os.path.normpath(
    os.path.join(
        os.path.dirname(__file__),
        "..",
        "..",
        "..",
        "src-tauri",
        "resources",
        "servers",
        "cn",
        "templates",
    )
)


def _load_cn_support_templates(cv_session):

    cv_session.store.load_templates(
        os.path.join(_REPO_ROOT, "src-tauri/resources/servers/shared/templates"),
        key_prefix="shared",
    )
    cv_session.store.load_templates(_PROD_CN_TEMPLATES_DIR, append=True)


# Per-servant face/portrait/CE assets. Used by the command-card identifier
# tests to drive real face matching against checked-in `card_servant_*.png`
# templates instead of synthetic patches.
_PROD_SERVANTS_DIR = os.path.normpath(
    os.path.join(
        os.path.dirname(__file__),
        "..",
        "..",
        "..",
        "src-tauri",
        "assets",
        "servants",
    )
)


def _ce_target_pixel_size(img_w: int, img_h: int) -> tuple[int, int]:
    """Mirror the target-size math inside ``_verify_support_ce``."""
    from mash_cv.support.craft_essence import CE_ICON_H_FRAC, CE_ICON_W_FRAC

    target_w = max(8, int(round(CE_ICON_W_FRAC * img_w)))
    target_h = max(8, int(round(CE_ICON_H_FRAC * img_h)))
    return target_w, target_h


def _make_ce_icon(target_w: int, target_h: int) -> np.ndarray:
    """A spatially-rich BGR patch of the requested size. matchTemplate
    needs non-uniform texture or every region scores the same."""
    grad_x = np.tile(np.linspace(0, 255, target_w, dtype=np.uint8), (target_h, 1))
    grad_y = np.tile(
        np.linspace(0, 255, target_h, dtype=np.uint8).reshape(-1, 1),
        (1, target_w),
    )
    b = grad_x
    g = grad_y
    r = ((grad_x.astype(np.uint16) + grad_y.astype(np.uint16)) // 2).astype(np.uint8)
    return cv2.merge([b, g, r])


def _build_template_png(path: str, target_w: int, target_h: int, alpha: bool = False) -> np.ndarray:
    """Write a 150x68 CE-style template to ``path`` whose *inner* art
    (after the 16px top/bottom strips are cropped) matches what
    ``_make_ce_icon(target_w, target_h)`` would produce on screen.

    Returns the icon BGR array so callers can stamp the same pixels into
    a synthetic screenshot.
    """
    from mash_cv.support.craft_essence import (
        CE_TEMPLATE_BOTTOM_CROP,
        CE_TEMPLATE_TOP_CROP,
    )

    icon_bgr = _make_ce_icon(target_w, target_h)
    inner_h = 68 - CE_TEMPLATE_TOP_CROP - CE_TEMPLATE_BOTTOM_CROP
    inner_w = 150
    inner_bgr = cv2.resize(icon_bgr, (inner_w, inner_h), interpolation=cv2.INTER_AREA)

    full = np.zeros((68, 150, 3), dtype=np.uint8)
    # Frame strips (top + bottom): a distinct color so a buggy crop
    # leaks obvious noise into the matched template.
    full[:CE_TEMPLATE_TOP_CROP, :] = (255, 0, 255)
    full[68 - CE_TEMPLATE_BOTTOM_CROP :, :] = (255, 0, 255)
    full[CE_TEMPLATE_TOP_CROP : 68 - CE_TEMPLATE_BOTTOM_CROP, :] = inner_bgr

    if alpha:
        bgra = cv2.cvtColor(full, cv2.COLOR_BGR2BGRA)
        bgra[:, :, 3] = 255
        cv2.imwrite(path, bgra)
    else:
        cv2.imwrite(path, full)
    return icon_bgr
