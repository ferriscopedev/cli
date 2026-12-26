import functools
import hashlib
import http.server
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import threading
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SHELL_INSTALLER = ROOT / "scripts" / "install.sh"
POWERSHELL_INSTALLER = ROOT / "scripts" / "install.ps1"
POWERSHELL = shutil.which("pwsh") or shutil.which("powershell")


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format, *args):
        pass


class InstallerTestCase(unittest.TestCase):
    def setUp(self):
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary_directory.name)
        self.release = self.root / "release"
        self.release.mkdir()
        handler = functools.partial(QuietHandler, directory=str(self.release))
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.release_url = f"http://127.0.0.1:{self.server.server_port}"

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()
        self.temporary_directory.cleanup()

    def write_checksums(self, entries):
        content = "".join(f"{digest}  {name}\n" for name, digest in entries.items())
        (self.release / "SHA256SUMS").write_text(content)

    def digest(self, path):
        return hashlib.sha256(path.read_bytes()).hexdigest()


@unittest.skipIf(os.name == "nt" or not shutil.which("sh"), "requires a Unix shell")
class ShellInstallerTests(InstallerTestCase):
    def setUp(self):
        super().setUp()
        self.fake_bin = self.root / "fake bin"
        self.fake_bin.mkdir()
        uname = self.fake_bin / "uname"
        uname.write_text(
            "#!/bin/sh\n"
            "case \"${1:-}\" in\n"
            "  -s) printf '%s\\n' \"$FAKE_UNAME_S\" ;;\n"
            "  -m) printf '%s\\n' \"$FAKE_UNAME_M\" ;;\n"
            "  *) exit 2 ;;\n"
            "esac\n"
        )
        uname.chmod(0o755)

    def publish(self, target, archive_content=None):
        archive_name = f"ferriscope-{target}.tar.gz"
        archive = self.release / archive_name
        if archive_content is None:
            binary = self.root / f"ferriscope-{target}"
            binary.write_text(
                "#!/bin/sh\n"
                "[ \"${1:-}\" = version ] || exit 2\n"
                "printf 'ferriscope 0.1.0-test\\n'\n"
            )
            binary.chmod(0o755)
            with tarfile.open(archive, "w:gz") as bundle:
                bundle.add(binary, arcname="ferriscope")
        else:
            archive.write_bytes(archive_content)
        self.write_checksums({archive_name: self.digest(archive)})

    def run_installer(self, system="Darwin", machine="arm64", install_dir=None, extra_env=None, pipe=False):
        env = os.environ.copy()
        env.pop("FERRISCOPE_VERSION", None)
        env.update(
            {
                "FAKE_UNAME_S": system,
                "FAKE_UNAME_M": machine,
                "FERRISCOPE_RELEASE_BASE_URL": self.release_url,
                "FERRISCOPE_INSTALL_DIR": str(install_dir or self.root / "install with spaces"),
                "PATH": f"{self.fake_bin}{os.pathsep}{env['PATH']}",
            }
        )
        if extra_env:
            env.update(extra_env)
        if pipe:
            return subprocess.run(
                ["sh"],
                input=SHELL_INSTALLER.read_text(),
                text=True,
                capture_output=True,
                env=env,
                timeout=30,
            )
        return subprocess.run(
            ["sh", str(SHELL_INSTALLER)], text=True, capture_output=True, env=env, timeout=30
        )

    def test_supported_targets_and_piped_install(self):
        cases = [
            ("Darwin", "arm64", "aarch64-apple-darwin"),
            ("Darwin", "x86_64", "x86_64-apple-darwin"),
            ("Linux", "aarch64", "aarch64-unknown-linux-gnu"),
            ("Linux", "x86_64", "x86_64-unknown-linux-gnu"),
        ]
        for index, (system, machine, target) in enumerate(cases):
            with self.subTest(target=target):
                self.publish(target)
                install_dir = self.root / f"install {index}"
                result = self.run_installer(system, machine, install_dir, pipe=index == 0)
                self.assertEqual(result.returncode, 0, result.stderr)
                binary = install_dir / "ferriscope"
                self.assertTrue(binary.is_file())
                self.assertTrue(os.access(binary, os.X_OK))
                version = subprocess.run(
                    [str(binary), "version"], text=True, capture_output=True, check=True
                )
                self.assertEqual(version.stdout.strip(), "ferriscope 0.1.0-test")
                self.assertIn("export PATH=", result.stdout)

    def test_upgrade_replaces_existing_binary(self):
        target = "aarch64-apple-darwin"
        self.publish(target)
        install_dir = self.root / "install"
        install_dir.mkdir()
        binary = install_dir / "ferriscope"
        binary.write_text("old version")
        result = self.run_installer(install_dir=install_dir)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotEqual(binary.read_text(), "old version")
        self.assertFalse(list(install_dir.glob(".ferriscope.*")))

    def test_checksum_mismatch_preserves_existing_binary(self):
        target = "aarch64-apple-darwin"
        self.publish(target)
        self.write_checksums({f"ferriscope-{target}.tar.gz": "0" * 64})
        install_dir = self.root / "install"
        install_dir.mkdir()
        binary = install_dir / "ferriscope"
        binary.write_text("known good")
        result = self.run_installer(install_dir=install_dir)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("checksum mismatch", result.stderr)
        self.assertEqual(binary.read_text(), "known good")

    def test_missing_checksum_entry_fails_before_installation(self):
        target = "aarch64-apple-darwin"
        self.publish(target)
        self.write_checksums({"ferriscope-other.tar.gz": "0" * 64})
        install_dir = self.root / "install"
        result = self.run_installer(install_dir=install_dir)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("no valid entry", result.stderr)
        self.assertFalse((install_dir / "ferriscope").exists())

    def test_invalid_archive_does_not_install(self):
        target = "aarch64-apple-darwin"
        self.publish(target, b"not a gzip archive")
        result = self.run_installer()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("could not extract", result.stderr)

    def test_missing_archive_returns_an_error(self):
        self.write_checksums({})
        result = self.run_installer()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("could not download", result.stderr)

    def test_unsupported_platforms_fail_clearly(self):
        cases = [("FreeBSD", "amd64", "unsupported operating system"), ("Linux", "mips64", "unsupported CPU architecture")]
        for system, machine, message in cases:
            with self.subTest(system=system, machine=machine):
                result = self.run_installer(system, machine)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(message, result.stderr)

    def test_rejects_insecure_remote_mirror_and_invalid_version(self):
        insecure = self.run_installer(extra_env={"FERRISCOPE_RELEASE_BASE_URL": "http://example.com"})
        self.assertNotEqual(insecure.returncode, 0)
        self.assertIn("must use HTTPS", insecure.stderr)
        invalid = self.run_installer(
            extra_env={"FERRISCOPE_RELEASE_BASE_URL": "", "FERRISCOPE_VERSION": "../latest"}
        )
        self.assertNotEqual(invalid.returncode, 0)
        self.assertIn("unsupported characters", invalid.stderr)


@unittest.skipIf(os.name != "nt" or POWERSHELL is None, "requires PowerShell on Windows")
class PowerShellInstallerTests(InstallerTestCase):
    def setUp(self):
        super().setUp()
        self.binary = ROOT / "target" / "release" / "ferriscope.exe"
        if not self.binary.is_file():
            self.skipTest("cargo build --release --locked must run first")

    def publish(self, target):
        archive_name = f"ferriscope-{target}.zip"
        archive = self.release / archive_name
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as bundle:
            bundle.write(self.binary, "ferriscope.exe")
        self.write_checksums({archive_name: self.digest(archive)})

    def run_installer(self, architecture="AMD64", install_dir=None, extra_env=None):
        env = os.environ.copy()
        env.pop("FERRISCOPE_VERSION", None)
        env.pop("PROCESSOR_ARCHITEW6432", None)
        env.update(
            {
                "PROCESSOR_ARCHITECTURE": architecture,
                "FERRISCOPE_RELEASE_BASE_URL": self.release_url,
                "FERRISCOPE_INSTALL_DIR": str(install_dir or self.root / "install with spaces"),
            }
        )
        if extra_env:
            env.update(extra_env)
        return subprocess.run(
            [
                POWERSHELL,
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                str(POWERSHELL_INSTALLER),
            ],
            text=True,
            capture_output=True,
            env=env,
            timeout=60,
        )

    def test_windows_targets(self):
        for architecture, target in [("AMD64", "x86_64-pc-windows-msvc"), ("ARM64", "aarch64-pc-windows-msvc")]:
            with self.subTest(target=target):
                self.publish(target)
                result = self.run_installer(architecture)
                self.assertEqual(result.returncode, 0, result.stderr)
                binary = self.root / "install with spaces" / "ferriscope.exe"
                self.assertTrue(binary.is_file())
                version = subprocess.run([str(binary), "version"], text=True, capture_output=True)
                self.assertEqual(version.returncode, 0, version.stderr)

    def test_checksum_mismatch_preserves_existing_binary(self):
        target = "x86_64-pc-windows-msvc"
        self.publish(target)
        self.write_checksums({f"ferriscope-{target}.zip": "0" * 64})
        install_dir = self.root / "install"
        install_dir.mkdir()
        binary = install_dir / "ferriscope.exe"
        binary.write_text("known good")
        result = self.run_installer(install_dir=install_dir)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("checksum mismatch", result.stdout + result.stderr)
        self.assertEqual(binary.read_text(), "known good")

    def test_missing_checksum_entry_fails_before_installation(self):
        target = "x86_64-pc-windows-msvc"
        self.publish(target)
        self.write_checksums({"ferriscope-other.zip": "0" * 64})
        result = self.run_installer()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("no valid entry", result.stdout + result.stderr)

    def test_rejects_insecure_remote_mirror_and_invalid_version(self):
        insecure = self.run_installer(extra_env={"FERRISCOPE_RELEASE_BASE_URL": "http://example.com"})
        self.assertNotEqual(insecure.returncode, 0)
        self.assertIn("must use HTTPS", insecure.stdout + insecure.stderr)
        invalid = self.run_installer(
            extra_env={"FERRISCOPE_RELEASE_BASE_URL": "", "FERRISCOPE_VERSION": "../latest"}
        )
        self.assertNotEqual(invalid.returncode, 0)
        self.assertIn("unsupported characters", invalid.stdout + invalid.stderr)


if __name__ == "__main__":
    unittest.main()
