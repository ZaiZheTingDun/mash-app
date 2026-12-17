"""Small pixel-level references for the common image operations."""

import cv2
import numpy as np
import pytest
from mash_cv.core.geometry import _clamp_norm_rect, _crop_template, _slot_to_pixels
from mash_cv.core.matching import (
    _match_template_region_multiscale,
    _score_template_region,
)
from mash_cv.core.sampling import _nms_candidates, _read_region_luma


def test_odd_frame_clipping_and_minimum_crop():
    pixels = np.arange(35, dtype=np.uint8).reshape(5, 7)
    rect = _clamp_norm_rect(dict(x=0.9, y=-0.1, w=0.6, h=0.01))
    assert _slot_to_pixels(rect, 7, 5) == (6, 0, 1, 1)
    np.testing.assert_array_equal(_crop_template(pixels, rect), pixels[:1, 6:])
    bgr = cv2.cvtColor(pixels, cv2.COLOR_GRAY2BGR)
    stats = _read_region_luma(bgr, rect)
    assert stats["meanLuma"] == stats["meanValue"] == 6
    assert stats["meanSaturation"] == 0


@pytest.mark.parametrize("masked", [False, True])
@pytest.mark.parametrize("reference", [1920, 2560])
def test_match_preserves_reference_size_and_mask(masked, reference):
    template = np.random.default_rng(42).integers(1, 255, (32, 32), dtype=np.uint8)
    mask = np.full_like(template, 255)
    mask[:, :8] = 0
    size = int(32 * 1920 / reference)
    scaled = cv2.resize(template, (size, size), interpolation=cv2.INTER_AREA)
    image = np.random.default_rng(7).integers(1, 255, (1080, 1920), dtype=np.uint8)
    image[12 : 12 + size, 20 : 20 + size] = scaled
    if masked:
        image[12 : 12 + size, 20 : 20 + size // 4] = 0
    frame = cv2.cvtColor(image, cv2.COLOR_GRAY2BGR)
    region = dict(x=0, y=0, w=0.06, h=0.1)
    result = _score_template_region(
        frame,
        template,
        region,
        0.99,
        "test",
        template_reference_width=reference,
        static_template_keys={"test"},
        template_masks={"test": mask} if masked else {},
    )
    multiscale = _match_template_region_multiscale(
        frame,
        scaled,
        region,
        0.99,
        scales=(0.5, 1.0),
        mask=cv2.resize(mask, (size, size)) if masked else None,
    )
    for match in (result, multiscale):
        assert match["found"]
        assert match["region"] == pytest.approx(dict(x=20 / 1920, y=12 / 1080, w=size / 1920, h=size / 1080))


@pytest.mark.parametrize("alpha,expected", [(127, True), (128, False)])
@pytest.mark.parametrize("factor", [1, 2])
def test_min_alpha_applies_after_resize_without_mutating_cache(cv_session, alpha, expected, factor):
    store = cv_session.store
    template = np.arange(16, dtype=np.uint8).reshape(4, 4) * 16
    frame = cv2.cvtColor(template, cv2.COLOR_GRAY2BGR)
    frame[:, :2] = 255 - frame[:, :2]
    region = dict(x=0, y=0, w=1, h=1)
    source = template.repeat(factor, axis=0).repeat(factor, axis=1)
    mask = np.full_like(source, 255)
    mask[:, : 2 * factor] = alpha
    if factor == 2:
        # Each pair averages to alpha only after the 2:1 reduction.
        mask[:, :4:2] -= 32
        mask[:, 1:4:2] += 32
    original = mask.copy()

    def score(**kwargs):
        return store.score_template_region(frame, source, region, 0.99, "test", template_scale=1 / factor, **kwargs)

    assert score(min_alpha=128) == score()
    store.template_masks["test"] = mask
    assert not score()["found"]
    for _ in range(2):
        assert score(min_alpha=128)["found"] is expected
    np.testing.assert_array_equal(store.template_masks["test"], original)
    assert not score()["found"]


def test_close_candidates_keep_best_then_return_in_reading_order():
    def hit(x, score):
        return dict(x=x, y=0, w=2, h=2, score=score)

    candidates = [hit(6, 0.91), hit(1, 0.7), hit(0, 0.9)]
    assert _nms_candidates(candidates, 6, 2) == [hit(0, 0.9), hit(6, 0.91)]
