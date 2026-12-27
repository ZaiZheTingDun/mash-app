"""Visual evidence for a CN support selected from a single list frame."""

from dataclasses import dataclass

import cv2
import numpy as np

from mash_cv.core.templates import TemplateStore
from mash_cv.ocr.service import OcrService
from mash_cv.support.anchors import _support_find_confirm_button_anchors
from mash_cv.support.grand import SUPPORT_GRAND_BADGE_MATCH_THRESHOLD, _support_grand_badge_scores_per_anchor
from mash_cv.support.row_text import _support_text_panel_position

# Measurements on the 1920 x 1080 CN list. All y offsets are relative to the
# *top* of the confirmation button, including on rows with a friend message.
LIST_TOP = 260
LIST_BOTTOM = 1063
ROW_TOP = -26
ROW_BOTTOM = 244


@dataclass
class SupportImages:
    master: np.ndarray | None
    portrait: np.ndarray | None
    name: np.ndarray | None
    np: np.ndarray | None

    def complete(self) -> bool:
        return all(image is not None for image in vars(self).values())


@dataclass
class SupportCandidate:
    anchor: dict
    preview: np.ndarray
    avatar: np.ndarray | None
    class_icon: np.ndarray | None
    images: SupportImages

    def can_capture_reference(self) -> bool:
        # A clipped Grand badge can shift all three text crops. Require the
        # full row top only when saving a reference for later comparisons.
        return self.anchor["y"] >= (LIST_TOP - ROW_TOP) / 1080 and self.images.complete()


def support_scrollbar(store: TemplateStore, image: np.ndarray, probe) -> dict:
    """Keep the two tips independent: one visible tip is not a short list."""
    upper = probe("support_scroll_thumb_start")
    lower = probe("support_scroll_thumb_end")
    at_bottom = probe("support_scroll_end")["found"]
    if upper["found"] and not lower["found"]:
        # A long list can have a 55px thumb at 1080p. The 70px shared
        # template then extends above it. Match only its lower 40px, and
        # report the same centre as the full template to keep motion stable.
        key = "shared/ui_scroll_bar_end"
        template = store.get_template(key)
        region = {"x": .957, "y": upper["y"] - .02, "w": .043, "h": .10}
        tip = store.match_template_region(image, template[-53:], region, .90, key)
        if tip["found"] and abs(tip["x"] - upper["x"]) < .003:
            lower = {**tip, "y": tip["y"] - 15 / 1080}
            at_bottom = True

    def point(hit):
        return {"x": hit["x"], "y": hit["y"]} if hit["found"] else None

    # The normal endpoint search regions also match a nearby moving thumb.
    # Require the actual track ends (276 and 1034 at 1080p) before signalling
    # complete coverage, allowing rounding at 720p and 1600x896/904.
    return {
        "thumbStart": point(upper),
        "thumbEnd": point(lower),
        "atTop": upper["found"] and upper["y"] <= .258 and probe("support_scroll_start")["found"],
        "atBottom": lower["found"] and lower["y"] >= .954 and at_bottom,
    }


def _trim_text(crop: np.ndarray | None, *, master: bool = False) -> np.ndarray | None:
    """Discard blank tails and the gold decoration after a player's name."""
    if crop is None:
        return None
    h, w = crop.shape[:2]
    gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY)
    # Both white and coloured names have black outlines. The blue strip
    # behind the servant and NP is darker than a Master's white background.
    ink = gray < (143 if master else 73)
    columns = np.flatnonzero(ink.sum(axis=0) >= max(2, round(.045 * h)))
    if not master and columns.size > 1 and columns[-1] - columns[-2] > .13 * h:
        # A single noisy column in the blue strip can otherwise move the
        # right edge by a whole character after lossy frame compression.
        columns = columns[:-1]
    if not columns.size:
        return None
    right = int(columns[-1]) + 1
    if master:
        # A four-pointed badge follows the text, separated by a gap. Do not
        # break on internal spaces or strip coloured characters by hue alone.
        hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
        gold = cv2.inRange(hsv, (19, 145, 160), (33, 255, 255))
        search_start = max(0, right - round(h * 1.3))
        badge = np.flatnonzero((gold[:, search_start:right] > 0).sum(axis=0) > h * .09)
        if badge.size > h * .42 and right > h * 1.3:
            end = search_start + int(badge[0])
            if columns[0] >= end - h * .27:
                # The decoration alone must never identify an obscured name.
                return None
            gaps = np.flatnonzero(np.diff(columns) >= h * .13)
            for gap in reversed(gaps):
                edge = int(columns[gap + 1])
                if abs(edge - end) < h * .27 and .85 * h < right - edge < 1.42 * h:
                    right = int(columns[gap]) + 1
                    break
    if right <= 0 or np.std(gray[:, :right]) < 8:
        return None
    return crop[:, :min(w, right + round(.10 * h))]


def support_candidates(store: TemplateStore, img: np.ndarray) -> list[SupportCandidate]:
    """Project independent regions; never extend a clipped crop into another row."""
    h, w = img.shape[:2]
    sx, sy = w / 1920, h / 1080
    anchors = _support_find_confirm_button_anchors(store, img)
    badges = _support_grand_badge_scores_per_anchor(store, img, anchors)
    rows = []
    for index, (anchor, badge) in enumerate(zip(anchors, badges, strict=True)):
        y = round(anchor["y"] * h)
        top = max(round(LIST_TOP * sy), y + round(ROW_TOP * sy))
        bottom = min(round(LIST_BOTTOM * sy), y + round(ROW_BOTTOM * sy))
        if index + 1 < len(anchors):
            bottom = min(bottom, round(anchors[index + 1]["y"] * h + ROW_TOP * sy))
        if bottom <= top:
            continue

        def crop(left, start, right, end, *, clip_top=False):
            y0, y1 = y + round(start * sy), y + round(end * sy)
            if clip_top:
                y0 = max(y0, top)
            if y0 < top or y1 > bottom or y1 <= y0:
                return None
            return img[y0:y1, round(left * sx):round(right * sx)]

        panel = _support_text_panel_position(img, anchor["y"])
        grand = badge is not None and badge >= SUPPORT_GRAND_BADGE_MATCH_THRESHOLD
        panel_offset = (panel[0] - anchor["y"]) * 1080 if panel else 0
        # A message adds one line below the nickname. The Grand layout
        # also has a CE column between portrait and text.
        has_message = panel_offset > (97 if grand else 89)
        start = -15 if has_message else 1
        master = _trim_text(crop(573 if grand else 353, start, 1085, start + 54), master=True)
        portrait = crop(145, 29, 268, 127)
        if portrait is not None and np.std(cv2.cvtColor(portrait, cv2.COLOR_BGR2GRAY)) < 5:
            portrait = None
        name = np_text = None
        if panel:
            left = 710 if grand else 542
            name = _trim_text(crop(left, panel_offset + 16, 1218, panel_offset + 64))
            np_text = _trim_text(crop(left, panel_offset + 70, 1218, panel_offset + 121))
        rows.append(SupportCandidate(
            anchor={key: anchor[key] for key in ("x", "y", "w", "h")},
            preview=img[top:bottom, round(67 * sx):round(1813 * sx)],
            # The face is still usable for display if only its border was
            # cut off. The four reference regions above never allow clipping.
            avatar=crop(77, -19, 313, 170, clip_top=True),
            class_icon=crop(66, -26, 147, 50),
            images=SupportImages(master, portrait, name, np_text),
        ))
    return rows


def read_names(service: OcrService, rows: list[SupportCandidate]) -> list[dict]:
    """OCR is for display only. It must not change row correspondence or scores."""
    names = [dict(masterName="", servantName="", npName="") for _ in rows]
    jobs = []
    for output, row in zip(names, rows, strict=True):
        for key, image in (("masterName", row.images.master), ("servantName", row.images.name),
                           ("npName", row.images.np)):
            if image is not None:
                jobs.append((output, key, image))
    if not jobs:
        return names
    try:
        recognized, _ = service.get_ocr().text_recognizer([image for _, _, image in jobs])
        if len(recognized) == len(jobs):
            for (output, key, _), result in zip(jobs, recognized, strict=True):
                if result and result[0]:
                    output[key] = str(result[0]).strip()
    except Exception:  # noqa: BLE001 - keep the images available when the OCR worker fails.
        pass
    return names


def _feature(image: np.ndarray, kind: str) -> np.ndarray:
    """Normalize foreground and resolution independently of each row's location."""
    gray = cv2.cvtColor(image, cv2.COLOR_BGR2GRAY)
    if kind == "portrait":
        return cv2.resize(gray, (108, 86), interpolation=cv2.INTER_AREA)
    width = max(1, round(gray.shape[1] * 44 / gray.shape[0]))
    gray = cv2.resize(gray, (width, 44), interpolation=cv2.INTER_AREA)
    # Suppress the common panel and keep dark outlines, even on gold names.
    limit = 191 if kind == "master" else 98
    return cv2.GaussianBlur(cv2.subtract(limit, gray), (5, 5), 1.1)


def row_signature(images: SupportImages) -> list[int]:
    """Coarse visual samples for tracking list movement, never for identity."""
    if images.master is None or images.portrait is None:
        return []
    return np.concatenate([
        cv2.resize(_feature(image, kind), (16, 8), interpolation=cv2.INTER_AREA).ravel()
        for kind, image in (("portrait", images.portrait), ("master", images.master))
    ]).tolist()


def _compare(reference: np.ndarray, observed: np.ndarray | None, kind: str) -> float | None:
    if observed is None:
        return None
    a = _feature(reference, kind)
    b = _feature(observed, kind)
    if min(a.std(), b.std()) < 2:
        return None
    # Name width is itself evidence. A substring must not match a longer nickname.
    h, w = a.shape
    if abs(w - b.shape[1]) > max(8, w * .045):
        return 0.0
    b = cv2.resize(b, (w, h), interpolation=cv2.INTER_LINEAR)
    padding = 3
    padded = cv2.copyMakeBorder(b, padding, padding, padding, padding, cv2.BORDER_REPLICATE)
    scores = cv2.matchTemplate(padded, a, cv2.TM_CCOEFF_NORMED)
    _, score, _, (x, y) = cv2.minMaxLoc(scores)
    if kind == "master" and w > h:
        # A single different character in a long name can be invisible in
        # the full-strip average. Check each local window after registration.
        for left in [*range(0, w - h, h // 2), w - h]:
            first = a[:, left:left + h]
            # At 720p the last glyph can be a couple of pixels out even
            # after rescaling, because the two right edges round separately.
            second = padded[y:y + h, max(0, x + left - 2):x + left + h + 2]
            contrast = (first.std(), second.std())
            if max(contrast) < 5:
                continue
            if min(contrast) < 2:
                return 0.0
            local = float(cv2.matchTemplate(second, first, cv2.TM_CCOEFF_NORMED).max())
            score = min(score, local)
    return max(0.0, min(1.0, score))


def compare_rows(reference: SupportImages, rows: list[SupportCandidate]) -> list[dict]:
    return [
        {
            "anchor": row.anchor,
            "signature": row_signature(row.images),
            **{
                f"{kind}Score": _compare(template, getattr(row.images, kind), kind)
                for kind, template in vars(reference).items()
            },
        }
        for row in rows
    ]
