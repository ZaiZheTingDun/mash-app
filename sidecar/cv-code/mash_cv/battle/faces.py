import os
from typing import Optional

import cv2
import numpy as np

from mash_cv.core.geometry import _relative_region_bbox
from mash_cv.core.templates import TemplateStore, _read_template_image

# Card subregions are expressed relative to each command-card slot. The
# base slot y is calibrated to the highest animation position; live cards
# can bob downward by ~0.011 screen-height, so y-only padding is applied
# when sampling subregions.
COMMAND_CARD_Y_WOBBLE_SCREEN = 0.012
COMMAND_CARD_FACE_REGION = {"x": 0.211, "y": 0.266, "w": 0.578, "h": 0.306}


# Resize the source face PNG to this fraction of the slot width before
# template-matching. The search region stays broad because these source
# assets are full card portraits, not crops of COMMAND_CARD_FACE_REGION.
FACE_RESIZE_CARD_REL = 0.9
FACE_FALLBACK_RESIZE_CARD_REL = 0.95


# Crop the source face PNG to its top portion before matching. The bottom
# of the on-screen face circle is occluded by the suit icon overlay and
# the command text — comparing those occluded pixels against the full
# source portrait drives the score down. Keep only the upper N%, which is
# the part that's reliably visible on every card.
FACE_CROP_REL_H = 0.5


FACE_FALLBACK_CROP_REL_Y0 = 0.2


FACE_FALLBACK_CROP_REL_Y1 = 0.5


# Masked TM_CCOEFF_NORMED on a full-size card portrait costs ~9ms per
# candidate, and a battlefield servant folder holds every ascension *and*
# costume portrait — a three-servant front line easily reaches 20-30
# candidates per card. Screen them at this fraction of the final size first
# and only re-score the best few candidates at full resolution: the coarse
# ranking matches the full-resolution ranking on every attack-screen
# fixture (top-1 identical), while the pass costs ~40% of the original.
FACE_COARSE_SCALE = 0.5
FACE_VERIFY_CANDIDATES = 3


def _list_servant_face_files(assets_dir: str, servant_id: int) -> list[str]:
    """Return absolute paths of every ``card_servant_*.png`` under
    ``{assets_dir}/{servant_id}/``. Returns ``[]`` if the folder is missing
    so callers can iterate the full candidate list without try/except."""
    folder = os.path.join(assets_dir, str(servant_id))
    if not os.path.isdir(folder):
        return []
    out: list[str] = []
    for name in sorted(os.listdir(folder)):
        if name.startswith("card_servant_") and name.lower().endswith(".png"):
            out.append(os.path.join(folder, name))
    return out


def _load_face_template_pair(
    store: TemplateStore,
    path: str,
    target_w: int,
    crop_y0_rel: float = 0.0,
    crop_y1_rel: float = FACE_CROP_REL_H,
) -> tuple[np.ndarray, Optional[np.ndarray]]:
    """Load, top-crop, and grayscale-resize a servant face PNG plus mask.

    The template is cropped vertically by ``crop_y0_rel..crop_y1_rel`` of
    the source portrait, then scaled so its width is ``target_w``.
    Transparent source pixels are returned as an OpenCV match mask instead
    of being composited into black corners, which otherwise suppresses
    scores for portraits with large transparent areas.
    """
    crop_y0_rel = max(0.0, min(crop_y0_rel, 0.99))
    crop_y1_rel = max(crop_y0_rel + 0.01, min(crop_y1_rel, 1.0))
    key = (path, target_w, crop_y0_rel, crop_y1_rel)
    cached = store.face_cache.get(key)
    if cached is not None:
        return cached

    img = _read_template_image(path, cv2.IMREAD_UNCHANGED)
    if img.ndim == 3 and img.shape[2] == 4:
        gray = cv2.cvtColor(img[:, :, :3], cv2.COLOR_BGR2GRAY)
        mask: Optional[np.ndarray] = img[:, :, 3]
    elif img.ndim == 3:
        gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
        mask = None
    else:
        gray = img
        mask = None

    crop_y0 = max(0, min(gray.shape[0] - 1, int(round(gray.shape[0] * crop_y0_rel))))
    crop_y1 = max(crop_y0 + 1, min(gray.shape[0], int(round(gray.shape[0] * crop_y1_rel))))
    gray = gray[crop_y0:crop_y1, :]
    if mask is not None:
        mask = mask[crop_y0:crop_y1, :]

    if target_w > 0 and gray.shape[1] != target_w:
        target_h = max(1, int(round(target_w * gray.shape[0] / gray.shape[1])))
        gray = cv2.resize(gray, (target_w, target_h), interpolation=cv2.INTER_AREA)
        if mask is not None:
            mask = cv2.resize(mask, (target_w, target_h), interpolation=cv2.INTER_AREA)

    if mask is not None:
        mask = (mask > 32).astype(np.uint8) * 255
        if not mask.any() or mask.all():
            mask = None

    store.face_cache[key] = (gray, mask)
    return gray, mask


def _load_face_template(store: TemplateStore, path: str, target_w: int) -> np.ndarray:
    """Load, top-crop, and grayscale-resize a servant face PNG.

    Kept as a thin compatibility wrapper for tests and callers that only
    need the grayscale template.
    """
    pair = _load_face_template_pair(store, path, target_w)
    gray, _ = pair
    return gray


def _face_search_bbox(
    slot_px: tuple[int, int, int, int],
    img_w: Optional[int] = None,
    img_h: Optional[int] = None,
) -> tuple[int, int, int, int]:
    """Crop the slot bbox down to the broad portrait-template search area."""
    if img_w is None:
        img_w = slot_px[0] + slot_px[2]
    if img_h is None:
        img_h = slot_px[1] + slot_px[3]
    sx, sy, sw, sh = slot_px
    pad_y = int(round(COMMAND_CARD_Y_WOBBLE_SCREEN * img_h))
    fx = sx
    fy = max(0, sy - pad_y)
    fw = sw
    fh = max(1, int(round(sh * 0.65)) + pad_y * 2)
    return (
        max(0, min(fx, img_w - 1)),
        max(0, min(fy, img_h - 1)),
        max(1, min(fw, img_w - fx)),
        max(1, min(fh, img_h - fy)),
    )


def _command_card_face_region_bbox(
    slot_px: tuple[int, int, int, int],
    img_w: int,
    img_h: int,
    offset_x_screen: float = 0.0,
) -> tuple[int, int, int, int]:
    """Return the calibrated visual face region for debug overlays."""
    return _relative_region_bbox(
        slot_px,
        COMMAND_CARD_FACE_REGION,
        img_w=img_w,
        img_h=img_h,
        pad_y_screen=COMMAND_CARD_Y_WOBBLE_SCREEN,
        offset_x_screen=offset_x_screen,
    )


def _scaled_face_search_roi(roi: np.ndarray, scale: float) -> np.ndarray:
    """Downscale the face-search crop for a coarse screening pass."""
    if scale == 1.0:
        return roi
    return cv2.resize(
        roi,
        (
            max(1, int(round(roi.shape[1] * scale))),
            max(1, int(round(roi.shape[0] * scale))),
        ),
        interpolation=cv2.INTER_AREA,
    )


def _score_face_template(
    store: TemplateStore,
    search_roi: np.ndarray,
    path: str,
    target_w: int,
    crop_y0_rel: float,
    crop_y1_rel: float,
) -> Optional[float]:
    """Masked template score for one candidate portrait, or ``None`` when the
    portrait cannot fit the search crop."""
    if target_w < 8:
        return None
    tmpl, mask = _load_face_template_pair(store, path, target_w, crop_y0_rel, crop_y1_rel)
    if tmpl.shape[0] > search_roi.shape[0] or tmpl.shape[1] > search_roi.shape[1]:
        return None
    result = cv2.matchTemplate(search_roi, tmpl, cv2.TM_CCOEFF_NORMED, mask=mask)
    _, max_val, _, _ = cv2.minMaxLoc(result)
    score = float(max_val)
    return score if np.isfinite(score) else None


def _identify_servant_in_slot(
    store: TemplateStore,
    gray_img: np.ndarray,
    slot_px: tuple[int, int, int, int],
    servant_ids: list[int],
    assets_dir: str,
    threshold: float,
) -> Optional[dict]:
    """Identify the servant occupying one command-card slot.

    Every candidate face PNG inside the slot's face-search bbox is screened
    at :data:`FACE_COARSE_SCALE` and only the best
    :data:`FACE_VERIFY_CANDIDATES` are re-scored at full resolution, which
    keeps the ranking while removing most of the masked-match cost. Returns
    the best ``{"servantId":..,"ascension":..,"faceScore":..}`` above
    ``threshold``, or ``None`` if nothing matched.
    """
    fx, fy, fw, fh = _face_search_bbox(slot_px, gray_img.shape[1], gray_img.shape[0])
    roi = gray_img[fy : fy + fh, fx : fx + fw]
    if roi.size == 0:
        return None

    def match_candidate_templates(
        resize_rel: float,
        crop_y0_rel: float,
        crop_y1_rel: float,
    ) -> Optional[dict]:
        coarse_roi = _scaled_face_search_roi(roi, FACE_COARSE_SCALE)
        coarse_target_w = int(round(slot_px[2] * resize_rel * FACE_COARSE_SCALE))
        screened: list[tuple[float, int, str]] = []
        for sid in servant_ids:
            for path in _list_servant_face_files(assets_dir, sid):
                score = _score_face_template(
                    store, coarse_roi, path, coarse_target_w, crop_y0_rel, crop_y1_rel
                )
                if score is None:
                    continue
                screened.append((score, int(sid), path))
        if not screened:
            return None
        screened.sort(key=lambda candidate: candidate[0], reverse=True)

        verify_target_w = int(round(slot_px[2] * resize_rel))
        best: Optional[dict] = None
        for _, sid, path in screened[:FACE_VERIFY_CANDIDATES]:
            score = _score_face_template(
                store, roi, path, verify_target_w, crop_y0_rel, crop_y1_rel
            )
            if score is None:
                continue
            if best is None or score > best["faceScore"]:
                ascension = _ascension_from_filename(os.path.basename(path))
                best = {
                    "servantId": sid,
                    "ascension": ascension,
                    "faceScore": score,
                    "facePath": path,
                }
        return best

    best = match_candidate_templates(FACE_RESIZE_CARD_REL, 0.0, FACE_CROP_REL_H)
    if best is not None and best["faceScore"] >= threshold:
        return best

    fallback = match_candidate_templates(
        FACE_FALLBACK_RESIZE_CARD_REL,
        FACE_FALLBACK_CROP_REL_Y0,
        FACE_FALLBACK_CROP_REL_Y1,
    )
    if fallback is not None and fallback["faceScore"] >= threshold:
        return fallback

    return None


def _ascension_from_filename(name: str) -> Optional[int]:
    """Extract the integer suffix from ``card_servant_2.png`` -> ``2``."""
    stem = os.path.splitext(name)[0]
    if stem.startswith("card_servant_"):
        try:
            return int(stem[len("card_servant_") :])
        except ValueError:
            return None
    return None
