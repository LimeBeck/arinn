# SPDX-FileCopyrightText: 2026 Arinn contributors
# SPDX-License-Identifier: GPL-3.0-or-later

from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class AuditGuards(unittest.TestCase):
    def test_nested_daemon_modules_are_in_scope(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / "scripts/check-architecture.py"
            script.parent.mkdir()
            shutil.copyfile(ROOT / "scripts/check-architecture.py", script)
            module = root / "crates/arinnd/src/runtime/nested.rs"
            module.parent.mkdir(parents=True)
            module.write_text('const DEST: &str = "org.kde.Fixture";')
            result = subprocess.run([sys.executable, script], capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("runtime/nested.rs", result.stderr)
            module.rename(module.with_name("nested_tests.rs"))
            subprocess.run([sys.executable, script], capture_output=True, check=True)

    def test_debian_runtime_includes_the_svg_image_plugin(self):
        package = (ROOT / "packaging/debian/debian/control").read_text().split("Package: arinn\n", 1)[1]
        depends = package.split("Depends:", 1)[1].split("Description:", 1)[0]
        self.assertIn("qt6-svg-plugins", depends)
