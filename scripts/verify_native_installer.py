"""Read extracted unsigned installers; compare expected paths, identity and bytes.
No imports or subprocess calls to Windows Installer. Never installs software.
"""
import argparse
import hashlib
import json
import re
from pathlib import Path, PurePosixPath
from xml.etree import ElementTree as ET

WIX = "{http://schemas.microsoft.com/wix/2006/wi}"
UPGRADE_CODE = "{DFB90A72-8879-5CF7-9972-9B28E88C46CA}"


def sha(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def required_inputs(release, resources):
    sources = {
        "folderpainter.exe": release / "FolderPainter-GPUI.exe",
        "folderpainter-cli.exe": release / "folderpainter-cli.exe",
    }
    resources = resources.resolve()
    for rel in ("context_menu_bundle/AppxManifest.xml", "context_menu_bundle/FolderPainterShell.msix",
                "context_menu_bundle/folderpainter_shell_ext.dll", "context_menu_bundle/Assets/StoreLogo.png",
                "licenses/FolderPainter-LICENSE", "licenses/Tabler-LICENSE", "licenses/Lucide-LICENSE"):
        if not (resources / rel).is_file():
            raise ValueError(f"Missing required packaging input: {rel}")
    for file in resources.rglob("*"):
        if file.is_file():
            rel = file.relative_to(resources).as_posix().casefold()
            if rel in sources:
                raise ValueError(f"Resource filename collides with another packaged file: {rel}")
            sources[rel] = file
    return {name: sha(path) for name, path in sources.items()}


def check_layout(files, expected):
    # Each element is (actual package destination, path to extracted bytes).
    # Find a single install root and require all resources next to that GUI;
    # matching a filename *somewhere* in an MSI/NSIS is not sufficient.
    gui = [path for path, _ in files if path.name == "folderpainter.exe"]
    if len(gui) != 1:
        raise ValueError("Expected one FolderPainter GUI in the package")
    root = gui[0].parent
    for rel, digest in expected.items():
        matches = [p for target, p in files if target == root / rel]
        if len(matches) != 1 or sha(matches[0]) != digest:
            raise ValueError(f"Packaged file missing, ambiguous or not the input bytes: {rel}")
    if any(p.name == "portable.ini" or p.name == "folderpainter-gpui.exe" for p, _ in files):
        raise ValueError("Installer contains a portable flag or extra preview executable")


def check_nsis_payload(extracted, expected):
    files = [(PurePosixPath(f.relative_to(extracted).as_posix().casefold()), f)
             for f in extracted.rglob("*") if f.is_file()]
    check_layout(files, expected)


def check_msi(doc, extracted, expected, version, language):
    product = doc.getroot().find(WIX + "Product")
    if product is None or product.get("Name") != "FolderPainter":
        raise ValueError("Not a FolderPainter MSI")
    if (product.get("UpgradeCode", "").strip("{}").upper() != UPGRADE_CODE.strip("{}") or
        product.get("Language") != language or product.get("Version") != version):
        raise ValueError("MSI upgrade family, version or language differs")
    package = product.find(WIX + "Package")
    if package is None or package.get("Platform") != "x64" or package.get("Compressed") != "yes":
        raise ValueError("Expected a compressed x64 MSI")
    # WiX dark rebuilds MajorUpgrade from Upgrade, LaunchCondition and
    # InstallExecuteSequence tables. Reject a family without downgrade protection.
    upgrade = product.find(WIX + "MajorUpgrade")
    if (upgrade is None or upgrade.get("AllowDowngrades") == "yes" or
        upgrade.get("Disallow") == "yes" or not upgrade.get("DowngradeErrorMessage")):
        raise ValueError("Expected a major upgrade that refuses downgrades")
    media = product.findall(WIX + "Media")
    if not media or any(m.get("EmbedCab") != "yes" or not m.get("Cabinet") for m in media):
        raise ValueError("All MSI cabinets must be embedded")
    # WiX v3 dark.exe extracts embedded files into File/<MSI File Id>.
    # Resolve MSI destination via the directory tree, not via cabinet filenames.
    files = []
    ids = {}

    def directories(node, base):
        for child in node.findall(WIX + "Directory"):
            ident = child.attrib["Id"]
            target = base / child.get("Name", ident).casefold()
            if ident in ids:
                raise ValueError(f"Duplicate MSI directory ID: {ident}")
            ids[ident] = target
            directories(child, target)

    directories(product, PurePosixPath())
    def walk(node, base):
        if node.tag in (WIX + "Directory", WIX + "DirectoryRef"):
            base = ids[node.attrib["Id"]]
        if node.tag == WIX + "Component" and "Directory" in node.attrib:
            base = ids[node.attrib["Directory"]]
        if node.tag == WIX + "File":
            ident = node.attrib["Id"]
            if not re.fullmatch(r"[A-Za-z_][A-Za-z_0-9.]*", ident):
                raise ValueError("Invalid cabinet file identifier")
            name = node.get("Name") or node.attrib["ShortName"]
            files.append((base / name.casefold(), extracted / "File" / ident))
        for child in node:
            walk(child, base)
    walk(product, PurePosixPath())
    check_layout(files, expected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release", type=Path)
    parser.add_argument("resources", type=Path)
    parser.add_argument("inspect", type=Path)
    parser.add_argument("version")
    args = parser.parse_args()
    expected = required_inputs(args.release, args.resources)
    check_nsis_payload(args.inspect / "nsis", expected)
    for loc, lang in (("en-US", "1033"), ("zh-CN", "2052")):
        check_msi(ET.parse(args.inspect / f"{loc}.wxs"), args.inspect / loc,
                  expected, args.version, lang)
    print(json.dumps({"result": "unsigned structural dry run", "version": args.version,
                      "payload_sha256": expected}, indent=2))


if __name__ == "__main__":
    main()
