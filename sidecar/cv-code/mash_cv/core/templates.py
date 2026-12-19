import os
from typing import Optional

import cv2
import numpy as np

from mash_cv.core import matching
from mash_cv.host.io import read_image


def _template_load_error(
    template_key: Optional[str] = None,
    template_path: Optional[str] = None,
) -> dict:
    target = template_key or template_path or "unknown"
    detail = f"template load failed: {target}"
    if template_key and template_path:
        detail += f" ({template_path})"
    result = {"errorCode": "template_load_failed", "error": detail}
    if template_key is not None:
        result["templateKey"] = template_key
    if template_path is not None:
        result["templatePath"] = template_path
    return result


class TemplateLoadError(RuntimeError):
    """A template required by the current runtime request cannot be loaded."""

    def __init__(self, template_key: Optional[str] = None, template_path: Optional[str] = None):
        self.response = _template_load_error(template_key, template_path)
        super().__init__(self.response["error"])


def _read_template_image(
    path: str,
    flags: int = cv2.IMREAD_UNCHANGED,
    template_key: Optional[str] = None,
) -> np.ndarray:
    """Read a selected template. Missing/corrupt templates always fail."""
    image = read_image(path, flags)
    if image is None:
        raise TemplateLoadError(template_key, path)
    return image


def _normalize_template_key_prefix(prefix: str) -> str:
    prefix = str(prefix or "").replace("\\", "/").strip("/")
    return f"{prefix}/" if prefix else ""


def _read_template_png(
    path: str,
    template_key: Optional[str] = None,
) -> tuple[np.ndarray, Optional[np.ndarray]]:
    """Load a template PNG into a (grayscale, alpha_mask) pair.

    The mask is returned only when the PNG's alpha channel has at least one
    non-fully-opaque pixel — fully opaque alpha is equivalent to no mask, so
    we save the memory and let callers run the cheaper unmasked path. The
    grayscale matrix is BGR→GRAY of the colour channels (alpha is **not**
    pre-multiplied into the gray, since pre-multiplication onto black is
    exactly the bug we are working around — the transparent corners would
    otherwise be baked into the template and dragged the score down for any
    on-screen instance whose surroundings were not also black).
    """
    raw = _read_template_image(path, cv2.IMREAD_UNCHANGED, template_key)
    if raw.ndim == 2:
        return raw, None
    if raw.ndim != 3:
        raise TemplateLoadError(template_key, path)
    if raw.shape[2] == 4:
        bgr = raw[:, :, :3]
        alpha = raw[:, :, 3]
        gray = cv2.cvtColor(bgr, cv2.COLOR_BGR2GRAY)
        mask = alpha if (alpha < 255).any() else None
        return gray, mask
    if raw.shape[2] == 3:
        return cv2.cvtColor(raw, cv2.COLOR_BGR2GRAY), None
    raise TemplateLoadError(template_key, path)


class TemplateStore:
    def __init__(self) -> None:
        self.templates: dict[str, np.ndarray] = {}
        # Per-template alpha mask. Only populated for templates whose source PNG has a
        # non-fully-opaque alpha channel (e.g. ``icon_mlb_mark``, ``icon_grand_bond_ce``,
        # ``icon_grand_bond_ce_np``). When present, ``_score_template_region`` passes
        # the mask to ``cv2.matchTemplate`` so transparent corners no longer count as
        # black pixels — that mismatch otherwise sinks the MLB-star score whenever the
        # star sits on a busy / non-dark background (e.g. character art).
        self.template_masks: dict[str, np.ndarray] = {}
        self.static_template_keys: set[str] = set()
        # Last directory passed to ``TemplateStore.load_templates``. Used by ``_ensure_icon_color_sigs``
        # to re-read RGBA icons with their alpha mask preserved.
        self.templates_dir: Optional[str] = None
        self.template_dirs: list[str] = []
        # Exact source for each loaded key, including keyPrefix namespaces. Diagnostic
        # export must use the loader's mapping rather than rebuilding a path from a key.
        self.template_source_paths: dict[str, str] = {}
        # Cache: maps (path, target_size) -> grayscale ndarray. Populated lazily on
        # the first servant-id lookup so a 300-servant assets dir doesn't pay any
        # cost upfront. Resized variants are cached separately because the on-screen
        # face size is derived from the icon match and varies slightly between
        # devices.
        self.face_cache: dict[tuple[str, int, float, float], tuple[np.ndarray, Optional[np.ndarray]]] = {}
        # Per-suit BGR signature: mean color of the opaque template pixels.
        # Populated by ``_ensure_icon_color_sigs`` from the RGBA icon PNGs and
        # consumed by ``_classify_suit_in_slot``. Cosine similarity against the
        # slot's saturation-weighted mean BGR picks the suit.
        self.icon_color_sig: dict[str, np.ndarray] = {}
        # Cache: (template_path, target_w, target_h) -> grayscale ndarray. Mirrors
        # the face template cache (``face_cache``) — verifying multiple rows in
        # one call resizes the template once and reuses it for every row.
        self.ce_template_cache: dict[tuple[str, int, int], np.ndarray] = {}
        # Cache: (template_path, frame_w, frame_h, reference_width) -> grayscale
        # ndarray. Used by ``probe_template`` polling loops so a 10-30 ms probe
        # does not re-read and rescale the template each call.
        self.probe_cache: dict[tuple, np.ndarray] = {}
        # Cache: (template path, template size, template crop) -> greyscale
        # enhancement face template already resized/cropped for the current
        # frame grid.
        self.enhancement_face_cache: dict[tuple, np.ndarray] = {}

    def scale_static_template_for_image(
        self,
        tmpl: np.ndarray,
        img: np.ndarray,
        template_key: Optional[str],
        template_reference_width: Optional[float] = None,
    ) -> np.ndarray:
        return matching._scale_static_template_for_image(
            tmpl,
            img,
            template_key,
            template_reference_width,
            static_template_keys=self.static_template_keys,
        )

    def match_template_region(
        self,
        img: np.ndarray,
        tmpl: np.ndarray,
        region: dict,
        threshold: float,
        template_key: Optional[str] = None,
        template_reference_width: Optional[float] = None,
    ) -> dict:
        return matching._match_template_region(
            img,
            tmpl,
            region,
            threshold,
            template_key,
            template_reference_width,
            static_template_keys=self.static_template_keys,
        )

    def score_template_region(
        self,
        img: np.ndarray,
        tmpl: np.ndarray,
        region: dict,
        threshold: float,
        template_key: Optional[str] = None,
        template_scale: float = 1.0,
        template_reference_width: Optional[float] = None,
        mask: Optional[np.ndarray] = None,
        precomputed_gray: Optional[tuple] = None,
        pyramid: bool = False,
        *,
        min_alpha: Optional[int] = None,
    ) -> dict:
        return matching._score_template_region(
            img,
            tmpl,
            region,
            threshold,
            template_key,
            template_scale,
            template_reference_width,
            mask,
            precomputed_gray,
            pyramid,
            static_template_keys=self.static_template_keys,
            template_masks=self.template_masks,
            min_alpha=min_alpha,
        )

    def template_path_for_key(self, template_key: str) -> Optional[str]:
        if not self.template_dirs:
            return None
        key = str(template_key).replace("\\", "/").strip("/")
        if not key or key.startswith(".") or "/../" in f"/{key}/":
            return None
        for directory in reversed(self.template_dirs):
            path = os.path.normpath(os.path.join(directory, f"{key}.png"))
            root = os.path.abspath(directory)
            full = os.path.abspath(path)
            if os.path.commonpath([root, full]) != root:
                continue
            if os.path.isfile(full):
                return full
        return None

    def template_source_path_for_key(self, template_key: str) -> Optional[str]:
        """Locate diagnostic source files without confusing logical keys with paths."""
        return self.template_source_paths.get(template_key) or self.template_path_for_key(template_key)

    def available_template_key(self, *keys: str) -> str:
        """Resolve an explicitly supported alias before loading the selected key."""
        return next(
            (key for key in keys if key in self.templates or self.template_path_for_key(key)), keys[0]
        )

    def get_template(self, template_key: str) -> np.ndarray:
        tmpl = self.templates.get(template_key)
        if tmpl is not None:
            return tmpl
        path = self.template_path_for_key(template_key)
        if path is None:
            raise TemplateLoadError(template_key)
        gray, mask = _read_template_png(path, template_key)
        self.template_source_paths[template_key] = path
        self.templates[template_key] = gray
        if mask is not None:
            self.template_masks[template_key] = mask
        self.static_template_keys.add(template_key)
        return gray

    def load_templates(self, directory: str, append: bool = False, key_prefix: str = "") -> dict:
        key_prefix = _normalize_template_key_prefix(key_prefix)
        if not append:
            self.templates.clear()
            self.template_masks.clear()
            self.static_template_keys.clear()
            self.template_dirs.clear()
            self.template_source_paths.clear()
            self.icon_color_sig.clear()
        count = 0
        if not os.path.isdir(directory):
            raise TemplateLoadError(template_path=directory)
        directory = os.path.abspath(directory)
        for root, _, files in os.walk(directory):
            for fname in files:
                if not fname.lower().endswith(".png"):
                    continue
                path = os.path.join(root, fname)
                relative = os.path.relpath(path, directory).replace(os.sep, "/")
                key = f"{key_prefix}{os.path.splitext(relative)[0]}"
                gray, mask = _read_template_png(path, key)
                self.template_source_paths[key] = path
                self.templates[key] = gray
                if mask is not None:
                    self.template_masks[key] = mask
                else:
                    self.template_masks.pop(key, None)
                self.static_template_keys.add(key)
                count += 1
        self.templates_dir = directory
        if directory in self.template_dirs:
            self.template_dirs.remove(directory)
        self.template_dirs.append(directory)
        response = {"ok": True, "count": count}
        if append:
            response["append"] = True
        if key_prefix:
            response["keyPrefix"] = key_prefix
        return response
