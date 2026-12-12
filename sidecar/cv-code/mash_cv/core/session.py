"""Resources owned by one sidecar process, scoped to its Rust client."""

from dataclasses import dataclass, field

from mash_cv.core.catalog import ServantCatalog
from mash_cv.core.config import ScreenConfig
from mash_cv.core.diagnostics import RecognitionDiagnostics
from mash_cv.core.frames import FrameSource
from mash_cv.core.templates import TemplateStore
from mash_cv.digits.settings import DigitSettings
from mash_cv.ocr.service import OcrService


@dataclass
class CvSession:
    store: TemplateStore = field(default_factory=TemplateStore)
    settings: ScreenConfig = field(default_factory=ScreenConfig)
    ocr_service: OcrService = field(default_factory=OcrService)
    digits: DigitSettings = field(default_factory=DigitSettings)
    catalogs: ServantCatalog = field(default_factory=ServantCatalog)
    diagnostics: RecognitionDiagnostics = field(default_factory=RecognitionDiagnostics)
    frames: FrameSource = field(init=False)

    def __post_init__(self) -> None:
        self.frames = FrameSource(self.diagnostics)

    def close(self) -> None:
        self.ocr_service.release_ocr()
        if self.frames.stream is not None:
            self.frames.stop_stream()
