"""Tests for smoke.py's verdict. Run: python -I scripts/linux-servers/test_smoke.py"""
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from smoke import verdict  # noqa: E402


class Verdict(unittest.TestCase):
    folder = "/tmp/w/mysql-8.4.9"

    def test_version_printed_cleanly_passes(self):
        self.assertIsNone(verdict(0, "mysqld  Ver 8.4.9 for Linux on x86_64", "8.4.9", self.folder, []))

    def test_loader_error_fails_even_though_the_path_holds_the_version(self):
        said = f"{self.folder}/bin/mysqld: error while loading shared libraries: libaio.so.1: cannot open shared object file"
        self.assertIsNotNone(verdict(127, said, "8.4.9", self.folder, []))

    def test_a_failed_exit_fails(self):
        self.assertIsNotNone(verdict(1, "Ver 8.4.9", "8.4.9", self.folder, []))

    def test_version_only_in_the_folder_path_fails(self):
        self.assertIsNotNone(verdict(0, f"started from {self.folder}/bin", "8.4.9", self.folder, []))

    def test_a_library_ldd_cannot_find_fails(self):
        self.assertIsNotNone(verdict(0, "Ver 8.4.9", "8.4.9", self.folder, ["libnuma.so.1 => not found"]))


if __name__ == "__main__":
    unittest.main()
