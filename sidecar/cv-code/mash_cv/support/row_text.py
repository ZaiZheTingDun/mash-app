from typing import Any

import cv2
import numpy as np

# The blue name/NP panel moves within the row when a friend message is shown.
# Search near the button-relative position, then measure the text strips from
# the panel itself. Values are normalized to the full frame.
SUPPORT_TEXT_PANEL_SEARCH_TOP_DY = 0.072
SUPPORT_TEXT_PANEL_SEARCH_BOTTOM_DY = 0.130
SUPPORT_TEXT_PANEL_PROBE_X = (0.580, 0.630)


SUPPORT_TEXT_PANEL_MIN_BLUE_HEIGHT = 0.012
SUPPORT_TEXT_PANEL_DEFAULT_TOP_DY = 0.081
SUPPORT_TEXT_X = 0.272
SUPPORT_GRAND_TEXT_X = 0.300
SUPPORT_ROW_NAME_REGION_RIGHT = 0.615
SUPPORT_ROW_NAME_REGION_DY = 0.009
SUPPORT_ROW_NAME_REGION_H = 0.048


# The NP strip includes the trailing Lv. / 等级 before the skill panel.
SUPPORT_ROW_NP_REGION_RIGHT = 0.640
SUPPORT_ROW_NP_REGION_DY = 0.057
SUPPORT_ROW_NP_REGION_H = 0.050


def _support_trim_text_right(crop: np.ndarray) -> np.ndarray:
    """Trim unused panel background after a support-row text value.

    The recognition-only model stretches every input to its fixed tensor
    width. A full-width support panel therefore turns a large blank blue tail
    into repeated dashes or kana. Dark glyph outlines give us a stable right
    edge on both CN and JP, while a generous height-relative pad preserves the
    final glyph and keeps long names at the original maximum boundary.

    If there is not enough ink evidence (for example during a transition),
    keep the original crop so the caller can still fall back normally.
    """
    if crop.size == 0 or crop.ndim < 2:
        return crop

    height, width = crop.shape[:2]
    if height <= 0 or width <= 0:
        return crop

    if crop.ndim == 2:
        gray = crop
    else:
        gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY)

    min_dark_pixels = max(3, int(round(height * 0.045)))
    ink_columns = (gray < 90).sum(axis=0) >= min_dark_pixels
    dense_ink = (
        np.convolve(
            ink_columns.astype(np.uint8),
            np.ones(5, dtype=np.uint8),
            mode="same",
        )
        >= 2
    )
    active_columns = np.flatnonzero(dense_ink)
    if active_columns.size < 8:
        return crop

    right_padding = max(32, int(round(height * 0.75)))
    trimmed_width = min(width, int(active_columns[-1]) + 1 + right_padding)
    if trimmed_width >= width:
        return crop
    return crop[:, :trimmed_width]


def _support_text_panel_position(img: np.ndarray, anchor_y: float) -> tuple[float, float] | None:
    """Find the top of the blue panel and choose the left edge for its strips."""
    h, w = img.shape[:2]
    if img.ndim != 3:
        return None

    y0 = max(0, round((anchor_y + SUPPORT_TEXT_PANEL_SEARCH_TOP_DY) * h))
    min_height = max(1, round(SUPPORT_TEXT_PANEL_MIN_BLUE_HEIGHT * h))
    y1 = min(h, round((anchor_y + SUPPORT_TEXT_PANEL_SEARCH_BOTTOM_DY) * h) + min_height)
    x0, x1 = (round(fraction * w) for fraction in SUPPORT_TEXT_PANEL_PROBE_X)
    probe = img[y0:y1, x0:x1]
    if probe.shape[0] < min_height or probe.shape[1] == 0:
        return None

    # The right side of the panel has room outside most names and lies to
    # the left of the skill icons. Require a continuous band of blue rows.
    blue = probe[:, :, 0].astype(np.int16) - probe[:, :, 2] >= 30
    blue_rows = np.mean(blue, axis=1) >= 0.8
    runs = np.convolve(blue_rows.astype(np.int16), np.ones(min_height, dtype=np.int16), mode="valid")
    panel_starts = np.flatnonzero(runs == min_height)
    if not panel_starts.size:
        return None

    top = y0 + int(panel_starts[0])
    # On a Grand row this strip crosses the panel's left bevel, next to the
    # CE thumbnails. Ordinary rows have solid blue here and start text earlier.
    edge_x = round(SUPPORT_GRAND_TEXT_X * w)
    edge_w = max(1, round(0.004 * w))
    bevel = img[top + min_height // 3 : top + min_height, edge_x : edge_x + edge_w]
    solid_blue = bevel.size > 0 and (np.median(bevel[:, :, 0].astype(np.int16) - bevel[:, :, 2]) >= 60)
    return top / h, SUPPORT_TEXT_X if solid_blue else SUPPORT_GRAND_TEXT_X


def _support_row_text_regions(panel_top: float, text_x: float) -> tuple[dict, dict]:
    return (
        {
            "x": text_x,
            "y": panel_top + SUPPORT_ROW_NAME_REGION_DY,
            "w": SUPPORT_ROW_NAME_REGION_RIGHT - text_x,
            "h": SUPPORT_ROW_NAME_REGION_H,
        },
        {
            "x": text_x,
            "y": panel_top + SUPPORT_ROW_NP_REGION_DY,
            "w": SUPPORT_ROW_NP_REGION_RIGHT - text_x,
            "h": SUPPORT_ROW_NP_REGION_H,
        },
    )


def _support_recognize_anchor_rows(
    img: np.ndarray,
    ocr: Any,
    confirm_anchors: list[dict],
    text_panels: list[tuple[float, float] | None],
    *,
    crop_origin: tuple[int, int],
    list_bottom: int,
) -> list[tuple[list[list[float]], str, float]]:
    """Recognize support name/NP strips projected from row-button anchors.

    Returned boxes use the same crop-local coordinate system as RapidOCR's
    whole-list detector, so the existing candidate scoring and row-pairing
    pipeline can consume either source without branching.

    ``[]`` means the optimized path could not produce text. Callers should
    fall back to whole-list detection for layouts whose anchors or recognizer
    contract differ from the bundled CN/JP clients.
    """
    recognizer = getattr(ocr, "text_recognizer", None)
    if not confirm_anchors or not callable(recognizer):
        return []

    h, w = img.shape[:2]
    if h <= 0 or w <= 0:
        return []

    jobs: list[tuple[np.ndarray, tuple[int, int, int, int]]] = []
    for anchor, panel in zip(confirm_anchors, text_panels, strict=True):
        anchor_y = float(anchor.get("y", 0.0))
        # Only the name + NP strips are recognised here. The servant level is
        # read separately from a tight, recognition-only crop
        # (`_support_extract_servant_level`); the old level strip never
        # produced usable text and cost a third of this batch.
        if panel is None:
            earliest_np_bottom = (
                anchor_y
                + SUPPORT_TEXT_PANEL_SEARCH_TOP_DY
                + SUPPORT_ROW_NP_REGION_DY
                + SUPPORT_ROW_NP_REGION_H
            )
            if round(earliest_np_bottom * h) > list_bottom:
                # Even the highest plausible panel would be cut off here.
                continue
            return []
        name_region, np_region = _support_row_text_regions(*panel)
        if round((name_region["y"] + name_region["h"]) * h) > list_bottom:
            continue
        regions = (
            (name_region, True),
            (np_region, True),
        )
        for region, trim_text_right in regions:
            x0 = max(0, min(w, int(round(float(region["x"]) * w))))
            y0 = max(0, min(h, int(round(float(region["y"]) * h))))
            x1 = max(
                x0,
                min(
                    w,
                    int(round((float(region["x"]) + float(region["w"])) * w)),
                ),
            )
            y1 = round((float(region["y"]) + float(region["h"])) * h)
            if x1 <= x0 or y1 <= y0 or y1 > list_bottom:
                continue
            # A row clipped by the screen edge leaves a very short crop; the
            # recogniser stretches it by aspect ratio (e.g. 20x942 -> ~2256 px
            # wide) and one such image can cost more than the rest of the
            # batch combined. Such crops cannot contain the full text anyway.
            expected_height = max(1, int(round(float(region["h"]) * h)))
            if (y1 - y0) < max(24, int(round(expected_height * 0.5))):
                continue
            text_crop = img[y0:y1, x0:x1]
            if text_crop.size == 0:
                continue
            if trim_text_right:
                text_crop = _support_trim_text_right(text_crop)
                x1 = x0 + text_crop.shape[1]
            jobs.append((text_crop, (x0, y0, x1, y1)))

    if not jobs:
        return []

    try:
        results, _elapsed = recognizer([job[0] for job in jobs])
    except Exception:  # noqa: BLE001 - fall back to whole-list OCR below
        return []
    if not results:
        return []

    crop_x, crop_y = crop_origin
    raw: list[tuple[list[list[float]], str, float]] = []
    for (_text_crop, (x0, y0, x1, y1)), result in zip(jobs, results):
        if not result:
            continue
        text, confidence = result
        text_str = str(text).strip()
        if not text_str:
            continue
        box = [
            [float(x0 - crop_x), float(y0 - crop_y)],
            [float(x1 - crop_x), float(y0 - crop_y)],
            [float(x1 - crop_x), float(y1 - crop_y)],
            [float(x0 - crop_x), float(y1 - crop_y)],
        ]
        raw.append(
            (
                box,
                text_str,
                float(confidence) if confidence is not None else 0.0,
            )
        )
    return raw


def _rows_from_anchors(confirm_anchors, text_panels, fragments, list_region) -> list[dict]:
    # With no pinned servant, the confirm buttons provide stable row
    # anchors. Associate the recognized name/NP strips with each anchor
    # without applying a servant-name or NP-name filter; the runner can
    # then use the equipped CE as the sole selection requirement.
    rows: list[dict] = []
    for anchor, panel in zip(confirm_anchors, text_panels, strict=True):
        anchor_y = float(anchor.get("y", 0.0))
        if panel is None:
            panel = (anchor_y + SUPPORT_TEXT_PANEL_DEFAULT_TOP_DY, SUPPORT_TEXT_X)
        default_name, default_np = _support_row_text_regions(*panel)
        name_center = default_name["y"] + default_name["h"] / 2.0
        np_center = default_np["y"] + default_np["h"] / 2.0
        name_fragment = min(
            fragments,
            key=lambda item: abs(float(item["region"]["y"]) + float(item["region"]["h"]) / 2.0 - name_center),
            default=None,
        )
        if (
            name_fragment is not None
            and abs(
                float(name_fragment["region"]["y"]) + float(name_fragment["region"]["h"]) / 2.0 - name_center
            )
            > 0.045
        ):
            name_fragment = None
        np_fragment = min(
            fragments,
            key=lambda item: abs(float(item["region"]["y"]) + float(item["region"]["h"]) / 2.0 - np_center),
            default=None,
        )
        if (
            np_fragment is not None
            and abs(float(np_fragment["region"]["y"]) + float(np_fragment["region"]["h"]) / 2.0 - np_center)
            > 0.045
        ):
            np_fragment = None
        name_region = name_fragment["region"] if name_fragment is not None else default_name
        np_region = np_fragment["region"] if np_fragment is not None else default_np
        y0 = min(float(name_region["y"]), float(np_region["y"]))
        y1 = max(
            float(name_region["y"]) + float(name_region["h"]),
            float(np_region["y"]) + float(np_region["h"]),
        )
        row_x = float(list_region["x"])
        row_w = float(list_region["w"])
        rows.append(
            {
                "rowRegion": {"x": row_x, "y": y0, "w": row_w, "h": y1 - y0},
                "tap": {"x": row_x + row_w / 2.0, "y": (y0 + y1) / 2.0},
                "nameText": str(name_fragment["text"]) if name_fragment is not None else "",
                "nameScore": 1.0 if name_fragment is not None else 0.0,
                "nameMatchedName": str(name_fragment["text"]) if name_fragment is not None else None,
                "nameRegion": name_region,
                "npText": str(np_fragment["text"]) if np_fragment is not None else "",
                "npScore": 1.0 if np_fragment is not None else 0.0,
                "npRegion": np_region,
                "npMatchedName": str(np_fragment["text"]) if np_fragment is not None else "",
            }
        )
    rows.sort(key=lambda row: row["rowRegion"]["y"])
    return rows
