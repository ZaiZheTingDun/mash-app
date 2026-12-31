"""Fixed training schedule for the shared CN, JP and TW battle model."""

import cv2
import numpy as np


BATCH_SIZES = {"cn": 32, "jp": 16, "tw": 16}
SEED_OFFSETS = {"cn": 3_000_000, "jp": 2_000_000, "tw": 0}
INITIAL_STEPS = 3409
TOTAL_STEPS = 4166
HP_PHOTO_PROBABILITY = 0.5


def augment_ally_hp(image: np.ndarray, seed: int, offset: int) -> np.ndarray:
    """Vary the background and stroke brightness before binarization."""
    rng = np.random.default_rng([seed, offset, 8741])
    if rng.random() >= HP_PHOTO_PROBABILITY:
        return image

    gray = cv2.cvtColor(image, cv2.COLOR_BGR2GRAY).astype(np.float32)
    if rng.random() < 0.7:
        # Simulate bright character artwork extending down into the HP text.
        height, width = gray.shape
        y, x = np.ogrid[:height, :width]
        edge = rng.uniform(0.14, 0.36) + rng.uniform(-0.24, 0.24) * (x / width - 0.5)
        edge += 0.04 * np.sin(x / width * rng.uniform(4, 17) + rng.uniform(0, 6.28))
        fade = np.clip((edge - y / height) * rng.uniform(11, 60) + 0.5, 0, 1)
        if rng.random() < 0.5:
            fade *= np.clip(1.7 - abs(x / width - rng.random()) / rng.uniform(0.13, 0.41), 0, 1)
        gray += fade.astype(np.float32) * (rng.uniform(135, 255) - gray) * rng.uniform(0.55, 1.0)

    if rng.random() < 0.30:
        gray = cv2.GaussianBlur(gray, (3, 3), rng.uniform(0.32, 0.68))
    gray = (gray - 140) * rng.uniform(0.88, 1.14) + 140 + rng.uniform(-17, 20)
    return np.clip(gray, 0, 255).astype(np.uint8)
