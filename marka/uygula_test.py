"""Çalıştırma: python marka/uygula_test.py"""
import contextlib
import io
import shutil
import tempfile
import unittest
from pathlib import Path

import uygula

ORNEK = Path(__file__).parent / "ornek"


class Marka(unittest.TestCase):
    def setUp(self):
        self.g = tempfile.TemporaryDirectory()
        self.addCleanup(self.g.cleanup)
        self.m = Path(self.g.name) / "m"
        shutil.copytree(ORNEK, self.m)
        self.y = self.m / "marka.yaml"

    def degistir(self, a, b):
        t = self.y.read_text(encoding="utf-8")
        self.assertIn(a, t)
        self.y.write_text(t.replace(a, b), encoding="utf-8")

    def calistir(self, *a):
        with contextlib.redirect_stdout(io.StringIO()) as o, contextlib.redirect_stderr(io.StringIO()) as e:
            k = uygula.calistir([str(self.m), *a], Path(self.g.name) / "agac")
        return k, o.getvalue() + e.getvalue()

    def test_uygula_ve_denetle(self):
        self.assertEqual(self.calistir("--denetle")[0], 1)
        k, c = self.calistir()
        self.assertEqual(k, 0)
        self.assertNotIn("UYARI", c)
        self.assertEqual(self.calistir("--denetle"), (0, ""))
        agac = Path(self.g.name) / "agac"
        self.assertTrue((agac / "scripts/installer/marka.iss").read_bytes().startswith(b"\xef\xbb\xbf"))
        self.assertIn(r'L"\x00D6rnek Desk"', (agac / "QuickDesk/res/marka.rc.h").read_text("ascii"))

    def test_gecersiz_degerler(self):
        for a, b in (('"Örnek Desk"', "'a\"; system(1)'"), ('"Örnek Desk"', '"<b>x</b>"'), ('"OrnekDesk"', '"../x"'),
                     ("wss://desk", "ws://desk"), ('"#3B4CB8"', '"mavi"'), ('"#3B4CB8"', "#3B4CB8"),
                     ("tema: acik", "tema: mor"), ("logo: logo.svg", "logo: ../logo.svg"),
                     ("logo_png: logo.png", "logo_png: logo.svg"), ("tema: acik", "bilinmeyen: 1"),
                     ("tema: acik", "- liste"), ("tema: acik", 'ince_ayar_acik:\n  yok: "#000000"')):
            with self.subTest(b=b):
                eski = self.y.read_text(encoding="utf-8")
                self.degistir(a, b)
                k, c = self.calistir()
                self.assertEqual(k, 1, c)
                self.assertIn("HATA", c)
                self.assertFalse((Path(self.g.name) / "agac").exists())
                self.y.write_text(eski, encoding="utf-8")

    def test_svg_betik_reddedilir(self):
        for kotu in ("<script>x</script>", '<a href="https://x"/>', '<g onload="x"/>'):
            (self.m / "logo.svg").write_text(f"<svg>{kotu}</svg>")
            self.assertEqual(self.calistir()[0], 1, kotu)

    def test_okunmayan_renk_uyarir(self):
        self.degistir("#3B4CB8", "#FFE000")
        k, c = self.calistir()
        self.assertEqual(k, 0)
        self.assertIn("ana renk beyaz üzerinde", c)

    def test_koyu_tema_her_renkte_okunur(self):
        for ana in ("#000000", "#0A1F44", "#7A0019", "#00FF00", "#FFFFFF", "#3B4CB8"):
            p = uygula.koyu_palet(ana, ana)
            self.assertGreaterEqual(uygula.karsitlik(p["primary"], p["surface"]), 5)
            self.assertGreaterEqual(uygula.karsitlik(p["textOnPrimary"], p["primary"]), 4.5)
            self.assertGreaterEqual(uygula.karsitlik(p["text"], p["background"]), 7)


if __name__ == "__main__":
    unittest.main()
