"""Common roots for offline fixtures, source code and bundled resources."""

from pathlib import Path

TESTS_DIR = Path(__file__).resolve().parent
CODE_DIR = TESTS_DIR.parent
RUNTIME_DIR = CODE_DIR.parent / "cv-runtime"
REPO_ROOT = CODE_DIR.parents[1]
SERVERS = REPO_ROOT / "src-tauri/resources/servers"
DATA_DIR = TESTS_DIR / "test_data"
SCREENSHOTS = DATA_DIR / "screenshots"
SUPPORT_FIXTURES = DATA_DIR / "support"

# Template loaders and wire requests take directory names as strings.
TEST_TEMPLATES = str(DATA_DIR / "templates")
JP_TEMPLATES = str(SERVERS / "jp/templates")
CN_TEMPLATES = str(SERVERS / "cn/templates")
SERVANT_ASSETS = str(REPO_ROOT / "src-tauri/assets/servants")
