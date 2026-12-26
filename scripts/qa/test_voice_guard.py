import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
with tempfile.TemporaryDirectory() as directory:
    fixture = Path(directory) / "salons"
    fixture.write_text("TEXTE=101\nGENERAL=102\nVOCAL=103\n")
    with patch.dict(os.environ, {"PHX_TEST_SALONS": str(fixture)}):
        import qa
        import scenarios


class Gap(unittest.TestCase):
    def test_floor(self):
        for raw in ("0", "5", "-1", "29.9", "nan", "", None, "x"):
            self.assertEqual(qa.gap_from(raw), 30.0, raw)
        self.assertEqual(qa.gap_from("45"), 45.0)


class Target(unittest.TestCase):
    def test_configured(self):
        self.assertEqual((qa.TEXT, qa.VOICE), ("101", "103"))

    def test_missing_file(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "missing"
            with self.assertRaises(FileNotFoundError):
                qa.load_channels(path)
            env = dict(os.environ, PHX_TEST_SALONS=str(path), PHX_MCP=str(path))
            run = subprocess.run([sys.executable, "-I", scenarios.__file__, directory], env=env, capture_output=True, text=True)
            self.assertNotEqual(run.returncode, 0)
            self.assertIn("cannot load test channels", run.stderr)
            self.assertEqual(list(path.parent.iterdir()), [])

    def test_parse(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "salons"
            path.write_bytes(b" VOCAL = 003\r\n\r\nGENERAL=2\n TEXTE=1".ljust(4096))
            self.assertEqual(qa.load_channels(path), {"TEXTE": "1", "GENERAL": "2", "VOCAL": "3"})
            path.write_text("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=4\n")
            self.assertEqual(qa.load_channels(path), {"TEXTE": "1", "GENERAL": "2", "VOCAL": "3", "VOCAL2": "4"})
            path.write_text("TEXTE=1\nGENERAL=2\nVOCAL=3\nACTIVITE=42\n")
            self.assertEqual(qa.load_channels(path)["ACTIVITE"], "42")
            path.write_bytes(b"VOCAL=3\nGENERAL=2\nTEXTE=1".ljust(4096))
            with path.open("ab") as output:
                output.write(b" ")
            with self.assertRaisesRegex(ValueError, "4 KiB"):
                qa.load_channels(path)

    def test_invalid_second_voice(self):
        for value in ("0", "private-value", "1", "2", "3", "4\nVOCAL2=5"):
            with self.subTest(value=value), tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "salons"
                path.write_text("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=" + value)
                with self.assertRaisesRegex(ValueError, "key VOCAL2:") as error:
                    qa.load_channels(path)
                self.assertNotIn("private-value", str(error.exception))

    def test_invalid_lines(self):
        for line, key in [
            ("VOCAL=private-value", "VOCAL"),
            ("VOCAL private-value", "VOCAL"),
            ("private-value", "<unknown>"),
            ("SERVEUR=private-value", "SERVEUR"),
            ("TEXTE=private-value", "TEXTE"),
            ("VOCAL=01", "VOCAL"),
            ("VOCAL=0", "VOCAL"),
            ("VOCAL=18446744073709551616", "VOCAL"),
            ("VOCAL=٣", "VOCAL"),
            ("", "VOCAL"),
        ]:
            with self.subTest(line=line), tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "salons"
                path.write_text("TEXTE=1\nGENERAL=2\n" + line)
                with self.assertRaisesRegex(ValueError, f"line 3, key {key}:") as error:
                    qa.load_channels(path)
                self.assertNotIn("private-value", str(error.exception))


class Cursor(unittest.TestCase):
    def feed(self, *batches):
        it = iter(batches)
        return scenarios.LogCursor(lambda: next(it))

    def test_only_new_lines_after_start(self):
        c = self.feed(["a 429 old", "b"], ["a 429 old", "b", "c"], ["b", "c", "d 403"])
        c.guard()
        with self.assertRaises(qa.StepFailed):
            c.guard()

    def test_lost_cursor_stops(self):
        c = self.feed(["a"], ["x", "y"])
        with self.assertRaises(qa.StepFailed):
            c.guard()

    def test_captcha(self):
        c = self.feed([], ["captcha required"])
        with self.assertRaises(qa.StepFailed):
            c.guard()


if __name__ == "__main__":
    unittest.main()
