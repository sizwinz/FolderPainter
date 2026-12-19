"""Offline checks for the structural Windows installer dry run. No OS installer."""
import hashlib
import tempfile
import unittest
from pathlib import Path
from xml.etree import ElementTree as ET

from verify_native_installer import (
    UPGRADE_CODE, WIX, check_msi, check_nsis_payload, required_inputs,
)


class InstallerChecks(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(); self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.expected = {"folderpainter.exe": b"gpui", "folderpainter-cli.exe": b"cli",
                         "context_menu_bundle/x.dll": b"ext", "licenses/y": b"license"}
        self.hashes = {k: hashlib.sha256(v).hexdigest() for k, v in self.expected.items()}
        self.nsis = root / "nsis"
        for name, data in self.expected.items():
            p = self.nsis / "$INSTDIR" / name; p.parent.mkdir(parents=True, exist_ok=True); p.write_bytes(data)
        self.msi = root / "dark"; (self.msi / "File").mkdir(parents=True)
        xml = ET.Element(WIX+"Wix")
        self.product = ET.SubElement(xml, WIX+"Product", Name="FolderPainter", UpgradeCode=UPGRADE_CODE,
                                    Version="0.4.1", Language="1033")
        self.package = ET.SubElement(self.product, WIX+"Package", Platform="x64", Compressed="yes")
        self.upgrade = ET.SubElement(self.product, WIX+"MajorUpgrade", DowngradeErrorMessage="Newer version installed")
        self.media = ET.SubElement(self.product, WIX+"Media", Cabinet="app.cab", EmbedCab="yes")
        # Root data and resources live in separate MSI directories (same basename
        # at another destination should not count).
        dr = ET.SubElement(self.product, WIX+"Directory", Id="INSTALLDIR", Name="FolderPainter")
        for n, (name, data) in enumerate(self.expected.items()):
            pp = Path(name)
            parent = dr if pp.parent == Path(".") else ET.SubElement(dr, WIX+"Directory",
                            Id="D"+str(n), Name=pp.parent.name)
            c = ET.SubElement(parent, WIX+"Component", Id="c"+str(n))
            ET.SubElement(c, WIX+"File", Id="f"+str(n), Name=pp.name)
            (self.msi / "File" / ("f"+str(n))).write_bytes(data)
        self.doc = ET.ElementTree(xml)

    def run_msi(self):
        check_msi(self.doc, self.msi, self.hashes, "0.4.1", "1033")

    def test_nsis_payload(self):
        check_nsis_payload(self.nsis, self.hashes)

    def test_replaced_executable(self):
        (self.nsis/"$INSTDIR"/"folderpainter.exe").write_bytes(b"legacy")
        with self.assertRaises(ValueError): check_nsis_payload(self.nsis, self.hashes)

    def test_duplicate_gui_rejected(self):
        p = self.nsis/"other"/"folderpainter.exe"; p.parent.mkdir(); p.write_bytes(b"gpui")
        with self.assertRaises(ValueError): check_nsis_payload(self.nsis, self.hashes)

    def test_misplaced_cli(self):
        p = self.nsis/"$INSTDIR"/"folderpainter-cli.exe"; p.rename(self.nsis/p.name)
        with self.assertRaises(ValueError): check_nsis_payload(self.nsis, self.hashes)

    def test_valid_embedded_msi(self):
        self.run_msi()

    def test_wrong_language_version_family(self):
        for field, bad in [("Language", "2052"), ("Version", "0.4.2"), ("UpgradeCode", "{OTHER}")]:
            with self.subTest(field=field):
                old = self.product.get(field); self.product.set(field, bad)
                with self.assertRaises(ValueError): self.run_msi()
                self.product.set(field, old)

    def test_wrong_architecture(self):
        self.package.set("Platform", "x86")
        with self.assertRaises(ValueError): self.run_msi()

    def test_missing_upgrade_or_downgrade_protection(self):
        self.upgrade.set("AllowDowngrades", "yes")
        with self.assertRaises(ValueError): self.run_msi()
        self.product.remove(self.upgrade)
        with self.assertRaises(ValueError): self.run_msi()

    def test_external_cab(self):
        self.media.set("EmbedCab","no")
        with self.assertRaises(ValueError): self.run_msi()

    def test_msi_bytes_checked(self):
        (self.msi/"File"/"f2").write_bytes(b"not the built DLL")
        with self.assertRaises(ValueError): self.run_msi()

    def test_misplaced_msi_cli(self):
        comp = self.product.find(".//"+WIX+"Component[@Id='c1']")
        d = self.product.find(WIX+"Directory"); d.remove(comp)
        ET.SubElement(d,WIX+"Directory",Id="Bad",Name="subdir").append(comp)
        with self.assertRaises(ValueError): self.run_msi()

    def test_required_input_files_exist(self):
        with self.assertRaises((FileNotFoundError, ValueError)): required_inputs(self.nsis, self.nsis)

if __name__ == "__main__":
    unittest.main()
