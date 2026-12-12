import sys
from pathlib import Path

import pytest


def unit():
    sys.exit(pytest.main(["-v", *sorted(map(str, Path("tests").glob("test_cv_*.py")))]))


def integration():
    sys.exit(pytest.main(["-v", "tests/test_integration.py"]))
