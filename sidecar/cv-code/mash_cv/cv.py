import os

from mash_cv.core.session import CvSession
from mash_cv.host.io import configure_stdio
from mash_cv.protocol.repl import _main_repl


def main() -> None:
    configure_stdio()
    if os.environ.get("MASH_CV_PROCESS_MODE") == "ocr-worker":
        from mash_cv.ocr_worker import main as ocr_worker_main

        ocr_worker_main()
        return

    session = CvSession()
    try:
        _main_repl(session)
    finally:
        session.close()
