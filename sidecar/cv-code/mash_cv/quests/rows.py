from functools import partial
from typing import Optional

import cv2
import numpy as np

from mash_cv.core.config import ScreenConfig
from mash_cv.core.templates import TemplateStore
from mash_cv.detection.elements import _find_all_template_matches, _find_element
from mash_cv.quests.interlude import INTERLUDE_REFERENCE_WIDTH, find_interlude_rows

RANK_UP_QUEST_ROW_TEMPLATE = "rank-up-quest/text_rank_up_quest_anchor"


RANK_UP_QUEST_COST_TEMPLATE = "rank-up-quest/text_cost"


RANK_UP_QUEST_LIST_REGION = {"x": 0.55, "y": 0.12, "w": 0.22, "h": 0.84}


RANK_UP_QUEST_ANCHOR_THRESHOLD = 0.68
RANK_UP_QUEST_PAIR_DY_MIN = 0.045
RANK_UP_QUEST_PAIR_DY_MAX = 0.095
RANK_UP_QUEST_PAIR_DX_MAX = 0.03
RANK_UP_QUEST_COST_ROW_X_OFFSET = -0.119
RANK_UP_QUEST_COST_ROW_Y_OFFSET = -0.084
RANK_UP_QUEST_ROW_W = 0.472
RANK_UP_QUEST_ROW_H = 0.196
RANK_UP_QUEST_VISIBLE_TOP = 0.135
RANK_UP_QUEST_VISIBLE_BOTTOM = 0.965
RANK_UP_QUEST_ACTIONABLE_LUMA = 92.0
RANK_UP_QUEST_ACTIONABLE_VALUE = 105.0
# The row header label is rendered with the game's own font and has drifted in
# size between client builds (roughly 0.85x of the reference capture in the
# 2026-11 CN build). Try a few scales so the anchor keeps matching.
RANK_UP_QUEST_ROW_ANCHOR_SCALES = (1.0, 0.95, 0.9, 0.85, 0.8, 0.75)


def _rank_up_quest_row_color_stats(img: np.ndarray, row: dict) -> tuple[float, float, float]:
    """Sample a text-free part of the gold header to classify bright/dark rows."""
    h, w = img.shape[:2]
    sample = {
        "x": row["x"] + 0.255,
        "y": row["y"] + 0.022,
        "w": 0.115,
        "h": 0.050,
    }
    x0 = max(0, min(w - 1, int(round(sample["x"] * w))))
    y0 = max(0, min(h - 1, int(round(sample["y"] * h))))
    x1 = max(x0 + 1, min(w, int(round((sample["x"] + sample["w"]) * w))))
    y1 = max(y0 + 1, min(h, int(round((sample["y"] + sample["h"]) * h))))
    crop = img[y0:y1, x0:x1]
    if crop.size == 0:
        return 0.0, 0.0, 0.0
    bgr = crop if crop.ndim == 3 else cv2.cvtColor(crop, cv2.COLOR_GRAY2BGR)
    gray = cv2.cvtColor(bgr, cv2.COLOR_BGR2GRAY)
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    return float(gray.mean()), float(hsv[:, :, 1].mean()), float(hsv[:, :, 2].mean())


def _find_rank_up_quest_row_anchors(store: TemplateStore, img: np.ndarray) -> list[dict]:
    """Match the "强化关卡" header label across the client's current text scale."""
    candidates: list[dict] = []
    for scale in RANK_UP_QUEST_ROW_ANCHOR_SCALES:
        candidates.extend(
            _find_all_template_matches(
                store,
                img,
                RANK_UP_QUEST_ROW_TEMPLATE,
                RANK_UP_QUEST_LIST_REGION,
                RANK_UP_QUEST_ANCHOR_THRESHOLD,
                template_scale=scale,
            )
        )
    anchors: list[dict] = []
    for candidate in sorted(candidates, key=lambda match: match["score"], reverse=True):
        cx = candidate["x"] + candidate["w"] / 2.0
        cy = candidate["y"] + candidate["h"] / 2.0
        duplicate = False
        for kept in anchors:
            kx = kept["x"] + kept["w"] / 2.0
            ky = kept["y"] + kept["h"] / 2.0
            if abs(cx - kx) < 0.02 and abs(cy - ky) < 0.02:
                duplicate = True
                break
        if not duplicate:
            anchors.append(candidate)
    return sorted(anchors, key=lambda match: (match["y"], match["x"]))


def _find_rank_up_quest_rows(settings: ScreenConfig, store: TemplateStore, img: np.ndarray) -> dict:
    row_config = settings.config.get("screens", {}).get("RankUpQuest", {}).get("rowDetection", {})
    width_scales = tuple(row_config.get("anchorWidthScales", (1.0,)))
    pair_by_left_edge = row_config.get("anchorPairAlignment", "center") == "left"
    if "anchorWidthScales" in row_config:
        rank_anchors = _find_all_template_matches(
            store,
            img,
            RANK_UP_QUEST_ROW_TEMPLATE,
            RANK_UP_QUEST_LIST_REGION,
            RANK_UP_QUEST_ANCHOR_THRESHOLD,
            width_scales=width_scales,
        )
    else:
        # Clients without a configured scale list (e.g. CN) can still draw
        # the row header smaller than the reference template.
        rank_anchors = _find_rank_up_quest_row_anchors(store, img)
    cost_anchors = _find_all_template_matches(
        store,
        img,
        RANK_UP_QUEST_COST_TEMPLATE,
        RANK_UP_QUEST_LIST_REGION,
        RANK_UP_QUEST_ANCHOR_THRESHOLD,
    )
    rows: list[dict] = []
    used_ranks: set[int] = set()
    for cost in cost_anchors:
        cost_cx = cost["x"] + cost["w"] / 2.0
        best: Optional[tuple[int, dict, float]] = None
        for index, rank in enumerate(rank_anchors):
            if index in used_ranks:
                continue
            rank_cx = rank["x"] + rank["w"] / 2.0
            dy = cost["y"] - rank["y"]
            dx = abs(cost["x"] - rank["x"]) if pair_by_left_edge else abs(cost_cx - rank_cx)
            if not (RANK_UP_QUEST_PAIR_DY_MIN <= dy <= RANK_UP_QUEST_PAIR_DY_MAX):
                continue
            if dx > RANK_UP_QUEST_PAIR_DX_MAX:
                continue
            distance = abs(dy - 0.068) + dx
            if best is None or distance < best[2]:
                best = (index, rank, distance)
        rank = best[1] if best is not None else None
        if best is not None:
            used_ranks.add(best[0])
        row = {
            "x": cost["x"] + RANK_UP_QUEST_COST_ROW_X_OFFSET,
            "y": cost["y"] + RANK_UP_QUEST_COST_ROW_Y_OFFSET,
            "w": RANK_UP_QUEST_ROW_W,
            "h": RANK_UP_QUEST_ROW_H,
        }
        if row["y"] < RANK_UP_QUEST_VISIBLE_TOP:
            continue
        if row["y"] + row["h"] > RANK_UP_QUEST_VISIBLE_BOTTOM:
            continue
        mean_luma, mean_saturation, mean_value = _rank_up_quest_row_color_stats(img, row)
        actionable = (
            rank is not None
            and mean_luma >= RANK_UP_QUEST_ACTIONABLE_LUMA
            and mean_value >= RANK_UP_QUEST_ACTIONABLE_VALUE
        )
        rows.append(
            {
                "candidateId": f"row-{len(rows)}",
                "region": row,
                "rankUpAnchor": rank,
                "costAnchor": cost,
                "signatureRegions": [
                    {
                        "x": row["x"] + 0.014,
                        "y": row["y"] + 0.045,
                        "w": 0.090,
                        "h": 0.110,
                    },
                    {
                        "x": row["x"] + 0.120,
                        "y": row["y"] + 0.015,
                        "w": 0.250,
                        "h": 0.060,
                    },
                    {
                        "x": row["x"] + 0.435,
                        "y": row["y"] + 0.055,
                        "w": 0.032,
                        "h": 0.085,
                    },
                ],
                "actionable": actionable,
                "anchorScore": min(float(rank["score"]), float(cost["score"]))
                if rank is not None
                else float(cost["score"]),
                "meanLuma": mean_luma,
                "meanSaturation": mean_saturation,
                "meanValue": mean_value,
            }
        )
    return {
        "rows": sorted(rows, key=lambda row: row["region"]["y"]),
        "diagnostics": {
            "rankUpAnchorCount": len(rank_anchors),
            "costAnchorCount": len(cost_anchors),
            "pairedRowCount": len(rows),
        },
    }


def _find_interlude_rows(store: TemplateStore, img: np.ndarray, screen: str) -> dict:
    return find_interlude_rows(
        img,
        screen,
        find_matches=partial(
            _find_all_template_matches,
            store,
            template_reference_width=INTERLUDE_REFERENCE_WIDTH,
        ),
        find_element=partial(
            _find_element,
            store,
            template_reference_width=INTERLUDE_REFERENCE_WIDTH,
        ),
    )
