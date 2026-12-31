"""Fast, offline regression tests: python3 packaging/rpm/test_packaging.py."""

import copy
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import tomllib
import unittest
import xml.etree.ElementTree as ET


PACKAGING = Path(__file__).resolve().parent
prepare_cache = runpy.run_path(str(PACKAGING / "vendor-cache.py"))["prepare_cache"]


class VendorCacheTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.original = self.root / "cargo-home"
        self.destination = self.root / "private-cargo-home"
        (self.original / "registry").mkdir(parents=True)
        (self.original / "git/db").mkdir(parents=True)
        self.tidlers = self.original / "git/checkouts/tidlers-example/abcdef"
        self.tidlers.mkdir(parents=True)
        self.manifest = self.tidlers / "Cargo.toml"
        self.manifest.write_text(
            '[package]\nname = "tidlers"\nversion = "0.5.0"\n'
            'exclude = [\n    "downloads/",\n]\n'
        )
        (self.tidlers / "src").mkdir()
        (self.tidlers / "src/lib.rs").write_text("// unchanged dependency code\n")
        (self.original / "git/checkouts/another-crate/123456").mkdir(parents=True)
        self.metadata = {"packages": [{"name": "tidlers", "manifest_path": str(self.manifest)}]}

    def copied_manifest(self):
        return self.destination / "git/checkouts/tidlers-example/abcdef/Cargo.toml"

    def test_excludes_broken_nix_links_without_changing_original(self):
        nix = self.tidlers / ".direnv"
        nix.mkdir()
        (nix / "flake-profile").symlink_to("flake-profile-1-link")
        (nix / "flake-profile-1-link").symlink_to("/nonexistent/nix/store/example")
        original_text = self.manifest.read_text()
        metadata = copy.deepcopy(self.metadata)

        prepare_cache(self.original, self.destination, self.metadata)

        self.assertEqual(self.manifest.read_text(), original_text)
        self.assertEqual(self.metadata, metadata)
        package = tomllib.loads(self.copied_manifest().read_text())["package"]
        self.assertEqual(package["exclude"], [".direnv/", "downloads/"])
        self.assertTrue((nix / "flake-profile").is_symlink())
        self.assertEqual(
            (self.copied_manifest().parent / "src/lib.rs").read_bytes(),
            (self.tidlers / "src/lib.rs").read_bytes(),
        )
        # No complete duplicate of the developer's registry/other Git caches.
        self.assertEqual((self.destination / "registry").resolve(), self.original / "registry")
        self.assertTrue((self.destination / "git/checkouts/another-crate").is_symlink())
        self.assertFalse((self.destination / "git/checkouts/tidlers-example").is_symlink())

    def test_does_not_change_manifest_when_nix_directory_is_absent(self):
        prepare_cache(self.original, self.destination, self.metadata)
        self.assertEqual(self.copied_manifest().read_bytes(), self.manifest.read_bytes())

    def test_supports_a_symlinked_cargo_home(self):
        alias = self.root / "cargo-alias"
        alias.symlink_to(self.original, target_is_directory=True)
        relative = self.manifest.relative_to(self.original)
        self.metadata["packages"][0]["manifest_path"] = str(alias / relative)
        prepare_cache(alias, self.destination, self.metadata)
        self.assertEqual(self.copied_manifest().read_bytes(), self.manifest.read_bytes())

    def test_rejects_manifest_outside_the_cache(self):
        self.metadata["packages"][0]["manifest_path"] = str(self.root / "elsewhere/Cargo.toml")
        with self.assertRaises(ValueError):
            prepare_cache(self.original, self.destination, self.metadata)

    def test_fails_closed_if_upstream_manifest_needs_a_new_patch(self):
        (self.tidlers / ".direnv").mkdir()
        self.manifest.write_text('[package]\nname = "tidlers"\nversion = "0.5.0"\n')
        with self.assertRaisesRegex(RuntimeError, "manifest changed"):
            prepare_cache(self.original, self.destination, self.metadata)
        self.assertNotIn("exclude", self.manifest.read_text())


class CommandLineTests(unittest.TestCase):
    def run_helper(self, *args):
        return subprocess.run(
            ["bash", str(PACKAGING / "build-srpm.sh"), *args],
            capture_output=True,
            text=True,
            check=False,
        )

    def test_help_does_not_build_or_upload(self):
        result = self.run_helper("--help")
        self.assertEqual(result.returncode, 0)
        self.assertIn("committed sources", result.stderr)

    def test_rejects_non_positive_or_rpm_macro_release_values(self):
        for release in ("0", "-1", "1.1", "%{lua:print(1)}", "1; echo bad"):
            with self.subTest(release=release):
                result = self.run_helper("HEAD", release)
                self.assertEqual(result.returncode, 2)
                self.assertIn("positive integer", result.stderr)

    def test_rejects_extra_arguments(self):
        self.assertEqual(self.run_helper("HEAD", "1", "unexpected").returncode, 2)

    def test_refuses_a_ref_whose_cargo_package_has_another_name(self):
        # The helper packages the checkout it is in: a copy of it, in a
        # repository whose only commit has the Cargo package of v0.4.2.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "packaging/rpm").mkdir(parents=True)
            shutil.copyfile(PACKAGING / "build-srpm.sh", root / "packaging/rpm/build-srpm.sh")
            (root / "Cargo.toml").write_text('[package]\nname = "cosmic-applet-mare"\nversion = "0.4.2"\n')
            git = ["git", "-C", str(root), "-c", "user.name=test", "-c", "user.email=test@example.invalid"]
            subprocess.run([*git, "init", "--quiet"], check=True)
            subprocess.run([*git, "add", "Cargo.toml"], check=True)
            subprocess.run([*git, "commit", "--quiet", "--no-gpg-sign", "-m", "another name"], check=True)
            result = subprocess.run(["bash", str(root / "packaging/rpm/build-srpm.sh"), "HEAD"],
                                    capture_output=True, text=True, check=False)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertIn("is cosmic-applet-mare, not cosmic-ext-applet-mare", result.stderr)
            self.assertFalse((root / "target").exists(), "nothing was prepared")

            # And one whose package has the name, and no entry for the links.
            (root / "Cargo.toml").write_text('[package]\nname = "cosmic-ext-applet-mare"\nversion = "0.5.0"\n')
            subprocess.run([*git, "commit", "--quiet", "--no-gpg-sign", "-am", "the name"], check=True)
            result = subprocess.run(["bash", str(root / "packaging/rpm/build-srpm.sh"), "HEAD"],
                                    capture_output=True, text=True, check=False)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertIn("has no resources/app-open.desktop", result.stderr)
            self.assertFalse((root / "target").exists(), "nothing was prepared")


@unittest.skipUnless(shutil.which("rpmspec") and shutil.which("desktop-file-validate"),
                     "RPM and desktop-file-utils are needed for spec tests")
class SpecTests(unittest.TestCase):
    def test_both_variants_and_their_desktop_metadata(self):
        template = (PACKAGING / "mare-player.spec.in").read_text()
        for applet, name, conflict in ((0, "mare-player", "cosmic-ext-applet-mare"),
                                       (1, "cosmic-ext-applet-mare", "mare-player")):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                spec = root / "package.spec"
                text = template
                for key, value in {"APPLET": str(applet), "VERSION": "0.3.4", "RELEASE": "1",
                                   "CHANGELOG_DATE": "Wed Sep 30 2026"}.items():
                    text = text.replace(f"@{key}@", value)
                spec.write_text(text)
                # %{SOURCE1} resolves to the shared script in packaging/.
                parsed = subprocess.check_output(
                    ["rpmspec", "--define", f"_sourcedir {PACKAGING.parent}", "--parse", str(spec)], text=True)
                self.assertIn(f"Name:           {name}", parsed)
                self.assertIn(f"Conflicts:      {conflict}", parsed)
                # The window is not installed beside the applet by either of
                # the names its package goes by.
                self.assertEqual("Conflicts:      cosmic-applet-mare" in parsed.splitlines(), not applet)
                self.assertEqual("--no-default-features --features wgpu" in parsed, not applet)
                self.assertEqual("cargo build --release --frozen -p mare-video-window" in parsed, bool(applet))
                # Only the applet takes a package's place.
                self.assertEqual("Obsoletes:      cosmic-applet-mare < 0.4.3" in parsed, bool(applet))
                self.assertEqual("Provides:       cosmic-applet-mare = 0.3.4-1" in parsed, bool(applet))
                self.assertIn("%license LICENSE bundled-licenses", parsed)

                resources = root / "resources"
                resources.mkdir()
                for file in ("app.desktop", "app-open.desktop", "app.metainfo.xml"):
                    shutil.copyfile(PACKAGING.parents[1] / "resources" / file, resources / file)
                desktop = resources / "app.desktop"
                opens = resources / "app-open.desktop"
                # What %prep does after unpacking the sources.
                prep = parsed[parsed.index("# The sources are built as they are"):parsed.index("%build")]
                subprocess.run(["bash", "-eu", "-c", prep], cwd=root, check=True)
                result = subprocess.run(["desktop-file-validate", str(desktop), str(opens)],
                                        capture_output=True, text=True, check=True)
                self.assertNotIn("error:", result.stdout + result.stderr)
                # The player's own entry starts it, and names no link.
                self.assertIn(f"Exec={name}", desktop.read_text().splitlines())
                self.assertIn(f"NoDisplay={str(bool(applet)).lower()}", desktop.read_text())
                self.assertEqual("X-CosmicApplet=true" in desktop.read_text(), bool(applet))
                self.assertNotIn("MimeType=", desktop.read_text())
                # The other takes tidal:// links, and is no launcher.
                self.assertIn(f"Exec={name} %u", opens.read_text().splitlines())
                self.assertIn("MimeType=x-scheme-handler/tidal;", opens.read_text())
                self.assertIn("NoDisplay=true", opens.read_text())
                self.assertNotIn("X-CosmicApplet", opens.read_text())
                for entry in ("%{appid}.desktop", "%{appid}.open.desktop"):
                    self.assertEqual(text.count(f"%{{_datadir}}/applications/{entry}"), 3, entry)
                self.assertEqual(ET.parse(resources / "app.metainfo.xml").find("provides/binary").text, name)
                self.assertIn("Source1:        standalone-resources.sh", parsed)


if __name__ == "__main__":
    unittest.main()
