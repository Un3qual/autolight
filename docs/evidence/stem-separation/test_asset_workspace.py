import hashlib
import io
import json
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import prepare
from asset_workspace import checked_workspace


class AssetWorkspaceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.parent = Path(temporary.name).resolve()
        self.root = self.parent / "cache"

    def test_creates_private_root_and_reuses_cached_file(self):
        root = checked_workspace(self.root, "models")
        self.assertEqual(root.stat().st_mode & 0o777, 0o700)
        models = root / "models"
        models.mkdir()
        (models / "model.ckpt").write_bytes(b"fixture")
        self.assertEqual(checked_workspace(root, "models"), root)

    def test_rejects_root_below_a_nonsticky_shared_parent(self):
        self.parent.chmod(0o777)
        with self.assertRaises(ValueError):
            checked_workspace(self.root)
        self.assertFalse(self.root.exists())

    def test_rejects_links_and_shared_files_in_managed_trees(self):
        root = checked_workspace(self.root)
        file = root / "checkpoint"
        file.write_bytes(b"fixture")
        managed = root / "models"
        managed.mkdir()
        entry = managed / "model.ckpt"
        entry.symlink_to(file)
        with self.assertRaises(ValueError):
            checked_workspace(root, "models")
        entry.unlink()
        entry.hardlink_to(file)
        with self.assertRaises(ValueError):
            checked_workspace(root, "models")
        entry.unlink()
        entry.touch(mode=0o600)
        entry.chmod(0o622)
        with self.assertRaises(ValueError):
            checked_workspace(root, "models")

    def test_prepare_reuses_a_pinned_source_archive(self):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as archive:
            archive.writestr("upstream/fixture.py", "# inert source fixture\n")
        contents = data.getvalue()
        sha256 = hashlib.sha256(contents).hexdigest()
        downloads = self.root / "downloads"
        downloads.mkdir(parents=True)
        (downloads / f"{sha256}.zip").write_bytes(contents)
        (self.parent / "assets.json").write_text(json.dumps([{
            "kind": "source-zip",
            "path": "sources/model",
            "sha256": sha256,
            "url": "https://example.invalid/fixture.zip",
        }]))
        with patch.object(prepare, "__file__", str(self.parent / "prepare.py")):
            prepare.main(self.root, skip_corpus=True)
        self.assertEqual(
            (self.root / "sources/model/fixture.py").read_text(), "# inert source fixture\n"
        )


if __name__ == "__main__":
    unittest.main()
