from typing import Optional

import cv2
import numpy as np

from mash_cv.core.resampling import _needs_low_resolution_compensation
from mash_cv.core.templates import TemplateStore


# Score-badge anchor — replaces the old contour-based skill-icon detector.
# The "分值 +N" badge always lives in this narrow vertical strip on the
# right side of every visible support row; the strip excludes the colored
# rarity cards / handshake icon to its left and right.
SUPPORT_SCORE_STRIP_REGION = {"x": 0.796, "y": 0.232, "w": 0.060, "h": 0.768}


# The badge is rendered as a compact saturated mid-blue rounded square
# with stacked "分值" / "+N" text. Pure grayscale Canny on the strip
# can't distinguish it from the also-rounded "X分钟前" /
# "友情点 +25" labels nearby (their outlines have similar aspects), so
# we first threshold the strip in HSV to keep only the badge's blue
# pixels, then run findContours on the binary mask. The threshold is
# wide enough to cover both the dark-blue active state and the slightly
# washed-out variant seen at smaller event-CE values like "+0" / "+2".
SUPPORT_SCORE_HSV_LOW = (95, 80, 110)


SUPPORT_SCORE_HSV_HIGH = (130, 255, 255)


SUPPORT_SCORE_ANCHOR_X = 0.799


# Include the complete right-most digit. The previous 0.0355 crop clipped
# the right edge of Grand score ``6`` on 2560x1440 support rows, which made
# RapidOCR alternate between ``0`` and ``2`` for otherwise identical text.
SUPPORT_SCORE_ANCHOR_W = 0.038
SUPPORT_SCORE_ANCHOR_H = 0.063
SUPPORT_SCORE_BBOX_MIN_W = 0.025
SUPPORT_SCORE_BBOX_MAX_W = 0.045
SUPPORT_SCORE_BBOX_MIN_H = 0.045
SUPPORT_SCORE_BBOX_MAX_H = 0.080
SUPPORT_SCORE_BBOX_MIN_ASPECT = 0.45
SUPPORT_SCORE_BBOX_MAX_ASPECT = 1.40
SUPPORT_SCORE_SCAN_X = 0.799
SUPPORT_SCORE_SCAN_W = 0.0355
SUPPORT_SCORE_SCAN_MIN_BLUE_FRACTION = 0.22
SUPPORT_SCORE_SCAN_MIN_RUN_ROWS = 4
SUPPORT_ROW_ANCHOR_REGION = {"x": 0.846, "y": 0.242, "w": 0.079, "h": 0.758}


SUPPORT_ROW_ANCHOR_X = 0.846
SUPPORT_ROW_ANCHOR_W = 0.079
SUPPORT_ROW_ANCHOR_MIN_W = 0.055
SUPPORT_ROW_ANCHOR_MIN_H = 0.080
SUPPORT_ROW_ANCHOR_MIN_AREA = 3500.0
SUPPORT_CONFIRM_BUTTON_MIN_W = 0.055
SUPPORT_CONFIRM_BUTTON_MAX_W = 0.085
SUPPORT_CONFIRM_BUTTON_MIN_H = 0.038
SUPPORT_CONFIRM_BUTTON_MAX_H = 0.082
SUPPORT_CONFIRM_BUTTON_MIN_ASPECT = 1.5
SUPPORT_CONFIRM_BUTTON_MAX_ASPECT = 3.5
SUPPORT_CONFIRM_BUTTON_MIN_AREA = 1800.0
SUPPORT_CONFIRM_BUTTON_TEMPLATE = "screen_support/button_support_form_confirm"


SUPPORT_CONFIRM_BUTTON_TEMPLATE_THRESHOLD = 0.70
SUPPORT_CONFIRM_BUTTON_TO_ROW_TOP_DY = 0.116
SUPPORT_CONFIRM_BUTTON_ROW_MATCH_TOLERANCE = 0.035
SUPPORT_PANEL_ANCHOR_TO_SCORE_TOP_DY = 0.1667
SUPPORT_BUTTON_ANCHOR_TO_SCORE_TOP_DY = 0.147


# Per-row NMS y-distance — rows are pitched ~0.28 apart in the list,
# so 0.05 collapses any duplicate masks (which only ever occur from
# morphology-induced contour splits at the same row).
SUPPORT_SCORE_NMS_DY = 0.05


# Vertical search window for matching a badge anchor to an OCR-detected
# row. The OCR row centres on the servant-name / NP-name text band at
# the *top* of the support card, while the badge lives in the lower
# half (alongside the skill icons), so the anchor centre y typically
# sits ~0.13 below the OCR row centre. We accept any anchor whose
# centre y lies in [row.y - 0.03, row.y + row.h + 0.18] — that fully
# spans the card while leaving > 0.05 of clearance to the next row
# (rows are pitched ~0.28 apart).
SUPPORT_SCORE_ROW_MATCH_ABOVE_DY = 0.03
SUPPORT_SCORE_ROW_MATCH_BELOW_DY = 0.18


# x/y-offsets from the badge centre to each skill-icon centre, for the
# two panel layouts. Empirically derived by running Canny + bbox
# detection on the visible skill icons of every checked-in support
# fixture (debug_2-10-1, debug_3, error_*, debug_1_skill_5_10_4,
# debug_2_append_5_skill) and averaging the (icon_cx - anchor_cx,
# icon_cy - anchor_cy) deltas. Owned skills are pitched ~0.0355 apart
# (matching the 3-icon row), append skills are pitched ~0.0295 apart
# (matching the denser 5-icon row).
SUPPORT_SCORE_TO_SKILL_OFFSETS_OWNED = [-0.155, -0.120, -0.084]


SUPPORT_SCORE_TO_SKILL_OFFSETS_APPEND = [-0.155, -0.125, -0.096, -0.067, -0.037]


SUPPORT_SCORE_TO_SKILL_DY = 0.008
SUPPORT_SCORE_SLOT_W = 0.029
SUPPORT_SCORE_SLOT_H = 0.056


# Anchor-driven panel detection — discriminates owned (3 icons) from
# append (5 icons) by sampling the slot position that ONLY exists in
# the append layout (-0.037 from the badge centre, the rightmost append
# icon, sitting just left of the badge). On an append row this slot
# holds a saturated coloured icon; on an owned row it falls on the
# desaturated panel background between the rightmost owned icon and
# the badge. Empirically the mean HSV saturation in this slot stays
# below ~70 for every checked-in owned fixture and above ~110 for
# every checked-in append fixture, so a 90 threshold separates them
# robustly without hitting locked-icon edge cases (locked icons keep
# their saturated frame even when the inner art is greyed out).
SUPPORT_SCORE_PANEL_PROBE_DX = -0.037
SUPPORT_SCORE_PANEL_PROBE_DY = 0.008
SUPPORT_SCORE_PANEL_PROBE_W = 0.024
SUPPORT_SCORE_PANEL_PROBE_H = 0.044
SUPPORT_SCORE_PANEL_APPEND_MIN_SAT = 90.0
SUPPORT_SCORE_PANEL_OWNED_MAX_SAT = 70.0


def _support_find_score_anchors(img: np.ndarray) -> list[dict]:
    """Locate every "分值 +N" badge inside ``SUPPORT_SCORE_STRIP_REGION``.

    Returns one normalized bbox per visible support row. The badge is a
    saturated mid-blue compact rounded square with stacked "分值"/"+N"
    text; we threshold a fixed x-range in HSV (``SUPPORT_SCORE_HSV_*``)
    and scan rows from top to bottom. The first row with enough blue
    pixels starts the button body; x/w/h are fixed to the known
    score-button column. This avoids contour fragmentation when Grand
    rows expose only part of the blue body or when "+N/+N" text below the
    button adds separate blue-shadow fragments. Per-row duplicates are
    collapsed by y-NMS (``SUPPORT_SCORE_NMS_DY``).

    Pure grayscale Canny is unreliable here: the "X分钟前" /
    "友情点 +25" labels nearby produce stronger edges and overlap the
    score badge in the strip, while the badge's own outline is too low
    contrast against the support card background to be picked up
    consistently across resolutions.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return []
    strip = SUPPORT_SCORE_STRIP_REGION
    sx = max(0, int(round(SUPPORT_SCORE_SCAN_X * w)))
    sy = max(0, int(round(strip["y"] * h)))
    sw = max(1, min(int(round(SUPPORT_SCORE_SCAN_W * w)), w - sx))
    sh = max(1, min(int(round(strip["h"] * h)), h - sy))
    crop = img[sy : sy + sh, sx : sx + sw]
    if crop.size == 0:
        return []

    bgr = crop if crop.ndim == 3 else cv2.cvtColor(crop, cv2.COLOR_GRAY2BGR)
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    mask = cv2.inRange(
        hsv, np.array(SUPPORT_SCORE_HSV_LOW), np.array(SUPPORT_SCORE_HSV_HIGH)
    )
    kernel = cv2.getStructuringElement(cv2.MORPH_RECT, (3, 3))
    mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, kernel)

    candidates: list[dict] = []
    min_blue = max(1, int(round(sw * SUPPORT_SCORE_SCAN_MIN_BLUE_FRACTION)))
    min_run = max(1, SUPPORT_SCORE_SCAN_MIN_RUN_ROWS)
    row_counts = np.count_nonzero(mask, axis=1)
    y = 0
    while y < len(row_counts):
        if row_counts[y] < min_blue:
            y += 1
            continue
        start = y
        while y < len(row_counts) and row_counts[y] >= min_blue:
            y += 1
        if y - start < min_run:
            continue
        candidates.append(
            {
                "x": SUPPORT_SCORE_ANCHOR_X,
                "y": (sy + start) / h,
                "w": SUPPORT_SCORE_ANCHOR_W,
                "h": SUPPORT_SCORE_ANCHOR_H,
            }
        )

    candidates.sort(key=lambda c: (c["y"], c["x"]))
    anchors: list[dict] = []
    for cand in candidates:
        cy = cand["y"] + cand["h"] / 2.0
        if any(
            abs(cy - (a["y"] + a["h"] / 2.0)) < SUPPORT_SCORE_NMS_DY for a in anchors
        ):
            continue
        anchors.append(cand)
    return anchors


def _pick_score_anchor_for_row(
    anchors: list[dict], row_region: dict
) -> Optional[dict]:
    if not anchors:
        return None
    row_top = float(row_region["y"])
    row_h = float(row_region["h"])
    y_min = row_top - SUPPORT_SCORE_ROW_MATCH_ABOVE_DY
    y_max = row_top + row_h + SUPPORT_SCORE_ROW_MATCH_BELOW_DY
    row_cy = row_top + row_h / 2.0
    in_window: list[dict] = []
    for anchor in anchors:
        anchor_cy = float(anchor["y"]) + float(anchor["h"]) / 2.0
        if y_min <= anchor_cy <= y_max:
            in_window.append(anchor)
    if not in_window:
        return None
    candidates = (
        [a for a in in_window if a.get("source") == "buttonTemplate"]
        or [a for a in in_window if a.get("source") == "button"]
        or in_window
    )
    best: Optional[dict] = None
    best_dist = float("inf")
    for anchor in candidates:
        anchor_cy = float(anchor["y"]) + float(anchor["h"]) / 2.0
        dist = abs(anchor_cy - row_cy)
        if dist < best_dist:
            best = anchor
            best_dist = dist
    return best


def _pick_confirm_button_anchor_for_row(
    anchors: list[dict], row_region: dict, frame_shape: tuple[int, int]
) -> Optional[dict]:
    if not anchors:
        return None
    expected_y = float(row_region["y"]) - SUPPORT_CONFIRM_BUTTON_TO_ROW_TOP_DY
    best: Optional[dict] = None
    best_dist = SUPPORT_CONFIRM_BUTTON_ROW_MATCH_TOLERANCE
    if _needs_low_resolution_compensation(frame_shape):
        best_dist += 0.5 / frame_shape[0]  # Button origin rounds to a whole pixel.
    for anchor in anchors:
        dist = abs(float(anchor["y"]) - expected_y)
        if dist <= best_dist:
            best = anchor
            best_dist = dist
    return best


def _support_find_confirm_button_template_anchors(store: TemplateStore, img: np.ndarray) -> list[dict]:
    """Locate the right-side "助战编队确认" buttons by template match."""
    tmpl = store.get_template(SUPPORT_CONFIRM_BUTTON_TEMPLATE)
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return []
    tmpl = store.scale_static_template_for_image(tmpl, img, SUPPORT_CONFIRM_BUTTON_TEMPLATE)
    region = SUPPORT_ROW_ANCHOR_REGION
    sx = max(0, int(round(region["x"] * w)))
    sy = max(0, int(round(region["y"] * h)))
    sw = max(1, min(int(round(region["w"] * w)), w - sx))
    sh = max(1, min(int(round(region["h"] * h)), h - sy))
    crop = img[sy : sy + sh, sx : sx + sw]
    if crop.size == 0:
        return []
    gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY) if crop.ndim == 3 else crop
    th, tw = tmpl.shape[:2]
    if tw > gray.shape[1] or th > gray.shape[0]:
        return []

    result = cv2.matchTemplate(gray, tmpl, cv2.TM_CCOEFF_NORMED)
    candidates: list[dict] = []
    while True:
        _, max_val, _, max_loc = cv2.minMaxLoc(result)
        score = float(max_val)
        if score < SUPPORT_CONFIRM_BUTTON_TEMPLATE_THRESHOLD:
            break
        x, y = max_loc
        candidates.append(
            {
                "x": (sx + x) / w,
                "y": (sy + y) / h,
                "w": tw / w,
                "h": th / h,
                "source": "buttonTemplate",
                "score": score,
            }
        )

        x0 = max(0, x - tw // 2)
        y0 = max(0, y - th // 2)
        x1 = min(result.shape[1], x + tw // 2)
        y1 = min(result.shape[0], y + th // 2)
        result[y0:y1, x0:x1] = -1.0

    candidates.sort(key=lambda c: (c["y"], c["x"]))
    return _dedupe_support_anchors(candidates)


def _support_find_confirm_button_shape_anchors(img: np.ndarray) -> list[dict]:
    """Locate the right-side "助战编队确认" button rectangles by shape."""
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return []
    region = SUPPORT_ROW_ANCHOR_REGION
    sx = max(0, int(round(region["x"] * w)))
    sy = max(0, int(round(region["y"] * h)))
    sw = max(1, min(int(round(region["w"] * w)), w - sx))
    sh = max(1, min(int(round(region["h"] * h)), h - sy))
    crop = img[sy : sy + sh, sx : sx + sw]
    if crop.size == 0:
        return []

    gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY) if crop.ndim == 3 else crop
    edges = cv2.Canny(cv2.GaussianBlur(gray, (3, 3), 0), 50, 150)
    edges = cv2.dilate(
        edges, cv2.getStructuringElement(cv2.MORPH_RECT, (3, 3)), iterations=1
    )
    contours, _ = cv2.findContours(edges, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)

    candidates: list[dict] = []
    for contour in contours:
        x, y, cw, ch = cv2.boundingRect(contour)
        nw = cw / w
        nh = ch / h
        aspect = cw / max(1, ch)
        if not (SUPPORT_CONFIRM_BUTTON_MIN_W <= nw <= SUPPORT_CONFIRM_BUTTON_MAX_W):
            continue
        if not (SUPPORT_CONFIRM_BUTTON_MIN_H <= nh <= SUPPORT_CONFIRM_BUTTON_MAX_H):
            continue
        if not (
            SUPPORT_CONFIRM_BUTTON_MIN_ASPECT
            <= aspect
            <= SUPPORT_CONFIRM_BUTTON_MAX_ASPECT
        ):
            continue
        if cv2.contourArea(contour) < SUPPORT_CONFIRM_BUTTON_MIN_AREA:
            continue
        candidates.append(
            {
                "x": (sx + x) / w,
                "y": (sy + y) / h,
                "w": nw,
                "h": nh,
                "source": "button",
            }
        )

    candidates.sort(key=lambda c: (c["y"], c["x"]))
    return _dedupe_support_anchors(candidates)


def _support_find_confirm_button_anchors(store: TemplateStore, img: np.ndarray) -> list[dict]:
    anchors = _support_find_confirm_button_template_anchors(store, img)
    if anchors:
        return anchors
    return _support_find_confirm_button_shape_anchors(img)


def _dedupe_support_anchors(candidates: list[dict]) -> list[dict]:
    anchors: list[dict] = []
    for cand in candidates:
        cy = cand["y"] + cand["h"] / 2.0
        duplicate_index = next(
            (
                index
                for index, anchor in enumerate(anchors)
                if abs(cy - (anchor["y"] + anchor["h"] / 2.0))
                < SUPPORT_SCORE_NMS_DY
            ),
            None,
        )
        if duplicate_index is not None:
            current_source = anchors[duplicate_index].get("source")
            cand_source = cand.get("source")
            if cand_source == "buttonTemplate" or (
                cand_source == "button"
                and current_source not in {"buttonTemplate", "button"}
            ):
                anchors[duplicate_index] = cand
            continue
        anchors.append(cand)
    return anchors


def _support_find_panel_anchors(img: np.ndarray) -> list[dict]:
    """Locate the right-side support row panels as a fallback.

    These panels are more stable than the score badge in Grand support
    mode: no overflowing numeric text, and their x column is fixed. The
    contour only provides the row's top edge; x/w/h are fixed from the
    known panel column so downstream geometry stays deterministic.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return []
    region = SUPPORT_ROW_ANCHOR_REGION
    sx = max(0, int(round(region["x"] * w)))
    sy = max(0, int(round(region["y"] * h)))
    sw = max(1, min(int(round(region["w"] * w)), w - sx))
    sh = max(1, min(int(round(region["h"] * h)), h - sy))
    crop = img[sy : sy + sh, sx : sx + sw]
    if crop.size == 0:
        return []

    bgr = crop if crop.ndim == 3 else cv2.cvtColor(crop, cv2.COLOR_GRAY2BGR)
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    mask = cv2.inRange(
        hsv, np.array(SUPPORT_SCORE_HSV_LOW), np.array(SUPPORT_SCORE_HSV_HIGH)
    )
    kernel = cv2.getStructuringElement(cv2.MORPH_RECT, (5, 5))
    mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, kernel)
    contours, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)

    candidates: list[dict] = []
    for contour in contours:
        x, y, cw, ch = cv2.boundingRect(contour)
        nw = cw / w
        nh = ch / h
        if nw < SUPPORT_ROW_ANCHOR_MIN_W or nh < SUPPORT_ROW_ANCHOR_MIN_H:
            continue
        if cv2.contourArea(contour) < SUPPORT_ROW_ANCHOR_MIN_AREA:
            continue
        candidates.append(
            {
                "x": SUPPORT_ROW_ANCHOR_X,
                "y": (sy + y) / h,
                "w": SUPPORT_ROW_ANCHOR_W,
                "h": nh,
                "source": "panel",
            }
        )

    candidates.sort(key=lambda c: (c["y"], c["x"]))
    return _dedupe_support_anchors(candidates)


def _support_find_row_anchors(store: TemplateStore, img: np.ndarray) -> list[dict]:
    buttons = _support_find_confirm_button_anchors(store, img)
    panels = _support_find_panel_anchors(img)
    return _dedupe_support_anchors(
        sorted(buttons + panels, key=lambda c: (c["y"], c["x"]))
    )


def _support_skill_slots_from_anchor(anchor: dict, panel: Optional[str]) -> list[dict]:
    offsets = (
        SUPPORT_SCORE_TO_SKILL_OFFSETS_APPEND
        if panel == "append"
        else SUPPORT_SCORE_TO_SKILL_OFFSETS_OWNED
    )
    ax = float(anchor["x"]) + float(anchor["w"]) / 2.0
    ay = float(anchor["y"]) + float(anchor["h"]) / 2.0
    return [
        {
            "x": ax + dx - SUPPORT_SCORE_SLOT_W / 2.0,
            "y": ay + SUPPORT_SCORE_TO_SKILL_DY - SUPPORT_SCORE_SLOT_H / 2.0,
            "w": SUPPORT_SCORE_SLOT_W,
            "h": SUPPORT_SCORE_SLOT_H,
        }
        for dx in offsets
    ]


def _support_score_anchor_from_row_anchor(anchor: dict) -> dict:
    dy = (
        SUPPORT_BUTTON_ANCHOR_TO_SCORE_TOP_DY
        if anchor.get("source") in {"buttonTemplate", "button"}
        else SUPPORT_PANEL_ANCHOR_TO_SCORE_TOP_DY
    )
    return {
        "x": SUPPORT_SCORE_ANCHOR_X,
        "y": float(anchor["y"]) + dy,
        "w": SUPPORT_SCORE_ANCHOR_W,
        "h": SUPPORT_SCORE_ANCHOR_H,
    }


def _support_panel_kind_from_anchor(
    img: np.ndarray, anchor: dict
) -> Optional[str]:
    """Return ``"append"``/``"owned"``/``None`` by sampling the
    append-only slot beside the score badge.

    The slot at ``SUPPORT_SCORE_PANEL_PROBE_DX`` (-0.037) only carries
    a coloured icon on append rows; on owned rows the same coordinates
    fall on the desaturated panel background. Mean saturation cleanly
    separates the two on every checked-in support fixture.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return None
    ax = float(anchor["x"]) + float(anchor["w"]) / 2.0
    ay = float(anchor["y"]) + float(anchor["h"]) / 2.0
    cx = ax + SUPPORT_SCORE_PANEL_PROBE_DX
    cy = ay + SUPPORT_SCORE_PANEL_PROBE_DY
    pw = SUPPORT_SCORE_PANEL_PROBE_W
    ph = SUPPORT_SCORE_PANEL_PROBE_H
    x0 = max(0, int(round((cx - pw / 2.0) * w)))
    y0 = max(0, int(round((cy - ph / 2.0) * h)))
    x1 = min(w, int(round((cx + pw / 2.0) * w)))
    y1 = min(h, int(round((cy + ph / 2.0) * h)))
    if x1 <= x0 or y1 <= y0:
        return None
    crop = img[y0:y1, x0:x1]
    if crop.size == 0 or crop.ndim != 3:
        return None
    hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
    sat_mean = float(hsv[:, :, 1].mean())
    if sat_mean >= SUPPORT_SCORE_PANEL_APPEND_MIN_SAT:
        return "append"
    if sat_mean <= SUPPORT_SCORE_PANEL_OWNED_MAX_SAT:
        return "owned"
    return None


def _support_find_skill_slots(store: TemplateStore, img: np.ndarray, row_region: dict) -> list[dict]:
    """Derive skill-icon slot rectangles for ``row_region`` by anchoring
    on the row's right-side "助战编队确认" button, then projecting the
    fixed score-badge / skill-icon coordinates from that button top.
    Returns ``[]`` when no anchor matches the row — callers should treat
    that as "skills not recognised" rather than falling back to fixed
    coordinates.
    """
    anchors = _support_find_confirm_button_anchors(store, img)
    row_anchor = _pick_confirm_button_anchor_for_row(anchors, row_region, img.shape[:2])
    if row_anchor is None:
        return []
    anchor = _support_score_anchor_from_row_anchor(row_anchor)
    panel = _support_panel_kind_from_anchor(img, anchor)
    return _support_skill_slots_from_anchor(anchor, panel)


def _support_attach_score_anchors(
    store: TemplateStore,
    img: np.ndarray,
    rows: list[dict],
    anchors: Optional[list[dict]] = None,
) -> None:
    # Both public row anchors and skill slots require a visible confirm button.
    if anchors is None:
        anchors = _support_find_confirm_button_anchors(store, img)
    if not anchors:
        return
    for row in rows:
        row_region = row.get("rowRegion") or {}
        anchor = _pick_confirm_button_anchor_for_row(anchors, row_region, img.shape[:2])
        if anchor is not None:
            row["scoreAnchor"] = anchor
