#!/usr/bin/env python3
"""Fixture-only checks for operational scripts; all service/network commands mocked."""
import os
import pathlib
import subprocess
import tempfile
import unittest
import tarfile
import hashlib
import json
import sys
import textwrap

ROOT = pathlib.Path(__file__).resolve().parents[1]


def executable(path, body):
    path.write_text("#!/bin/bash\nset -eu\n" + body + "\n")
    path.chmod(0o755)


class OpsFixtures(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.temp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.log = self.root / "calls"
        self.log.touch()
        self.home = self.root / "home"
        self.home.mkdir()
        self.env = {
            **os.environ,
            "HOME": str(self.home),
            "PATH": str(self.bin) + ":" + os.environ["PATH"],
            "CALLS": str(self.log),
            "SYNAPSE_INSTALL_DIR": str(self.root / "install"),
            "SYNAPSE_MCP_INSTALL_DIR": str(self.root / "install"),
            "SYNAPSE_VERSION": "v1.2.3",
        }
        self.dest = self.root / "install" / "synapse"
        self.dest.parent.mkdir()
        executable(self.dest, "echo synapse 1.0.0")

    def tearDown(self):
        self.temp.cleanup()

    def run_script(self, script):
        return subprocess.run(
            ["bash", str(ROOT / script)],
            cwd=self.root,
            env=self.env,
            text=True,
            capture_output=True,
            timeout=20,
        )

    def archive(self, version, candidate_exit=0):
        payload = self.root / "synapse"
        executable(payload, f"echo synapse {version}\nexit {candidate_exit}")
        archive = self.root / "synapse-x86_64.tar.gz"
        with tarfile.open(archive, "w:gz") as t:
            t.add(payload, arcname="synapse")
        data = hashlib.sha256(archive.read_bytes()).hexdigest()
        (self.root / (archive.name + ".sha256")).write_text(f"{data}  {archive.name}\n")
        self.env["FIXTURE"] = str(self.root)
        # Force platform-independent selection, no real network.
        executable(self.bin / "uname", 'case "$1" in -s) echo Linux;; -m) echo x86_64;; esac')
        executable(self.bin / "curl", '''
out=""
url=""
while [ "$#" -gt 0 ]; do
  case "$1" in -o) out="$2"; shift 2;; https://*) url="$1"; shift;; *) shift;; esac
done
test -n "$out"
cp "$FIXTURE/${url##*/}" "$out"
''')

    def test_installer_rejects_wrong_candidate_without_replacing(self):
        self.archive("9.9.9")
        result = self.run_script("install.sh")
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertIn("version did not match", result.stderr)
        self.assertIn("1.0.0", self.dest.read_text())
        self.assertFalse((self.dest.parent / "synapse.previous").exists())

    def test_installer_reports_failure_on_nonexecuting_candidate(self):
        self.archive("1.2.3", 1)
        result = self.run_script("install.sh")
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertIn("1.0.0", self.dest.read_text())

    def test_installer_publishes_verified_candidate_even_off_path(self):
        self.archive("1.2.3")
        result = self.run_script("install.sh")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("1.2.3", self.dest.read_text())
        self.assertIn("1.0.0", (self.dest.parent / "synapse.previous").read_text())

    def systemd_mocks(self, build_fails=False, readiness_fails=False,
                      endpoint="http://127.0.0.1:48123/ready", initial_ready=True):
        (self.root / "docker-compose.yml").touch()
        self.env["BUILD_FAILS"] = str(int(build_fails))
        self.env["READY_FAILS"] = str(int(readiness_fails))
        self.env["DEST"] = str(self.dest)
        self.env["FIXTURE_READY_URL"] = endpoint
        self.env["SYNAPSE_REPAIR_READY_URL"] = endpoint
        self.env["INITIAL_READY"] = str(int(initial_ready))
        # Unit uses a custom port from its own environment file, not the shell.
        self.env["SYNAPSE_MCP_PORT"] = "40080"
        executable(self.bin / "systemctl", '''
echo "systemctl $*" >> "$CALLS"
case "$2" in
  is-active) exit 0;;
  show) echo "{ path=$DEST ; argv[]=$DEST serve ; }";;
  restart) exit 0;;
  *) exit 1;;
esac
''')
        executable(self.bin / "docker", 'echo "docker $*" >> "$CALLS"; exit 0')
        executable(self.bin / "cargo", '''
echo "cargo $*" >> "$CALLS"
if [[ "$BUILD_FAILS" == 1 ]]; then exit 1; fi
mkdir -p target/release
printf '#!/bin/bash\\necho synapse 1.2.3\\n' > target/release/synapse
chmod +x target/release/synapse
''')
        executable(self.bin / "curl", '''
echo "probe $*" >> "$CALLS"
[[ "${!#}" == "$FIXTURE_READY_URL" && "$INITIAL_READY" == 1 ]] || exit 1
if [[ "$READY_FAILS" == 1 ]] && grep -q 1.2.3 "$DEST"; then exit 1; fi
''')
        executable(self.bin / "sleep", "exit 0")

    def test_repair_build_failure_keeps_original_running(self):
        self.systemd_mocks(build_fails=True)
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn("restart", self.log.read_text())
        self.assertNotIn("stop", self.log.read_text())
        self.assertIn("1.0.0", self.dest.read_text())

    def test_repair_readiness_failure_restores_previous(self):
        self.systemd_mocks(readiness_fails=True)
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("restored and readiness verified", result.stderr)
        self.assertIn("1.0.0", self.dest.read_text())
        self.assertEqual(self.log.read_text().count("systemctl --user restart"), 2)

    def test_repair_success_preserves_previous(self):
        self.systemd_mocks()
        result = self.run_script("scripts/repair.sh")
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.log.read_text()
        self.assertLess(calls.index("cargo build"), calls.index("systemctl --user restart"))
        self.assertIn("1.2.3", self.dest.read_text())

    def test_systemd_repair_uses_explicit_custom_port_for_all_probes(self):
        self.systemd_mocks(endpoint="http://127.0.0.1:48123/ready", readiness_fails=True)
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0, result.stdout)
        calls = self.log.read_text().splitlines()
        probes = [line for line in calls if line.startswith("probe ")]
        self.assertTrue(probes)
        self.assertTrue(all(line.endswith("http://127.0.0.1:48123/ready") for line in probes))
        self.assertLess(calls.index(probes[0]), next(i for i, line in enumerate(calls) if "cargo build" in line))
        self.assertEqual(sum("systemctl --user restart" in line for line in calls), 2)
        self.assertIn("1.0.0", self.dest.read_text())

    def test_systemd_repair_refuses_when_readiness_endpoint_missing(self):
        self.systemd_mocks()
        self.env.pop("SYNAPSE_REPAIR_READY_URL")
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Set SYNAPSE_REPAIR_READY_URL", result.stderr)
        self.assertNotIn("cargo build", self.log.read_text())
        self.assertNotIn("restart", self.log.read_text())
        self.assertIn("1.0.0", self.dest.read_text())

    def test_systemd_repair_refuses_unhealthy_preflight(self):
        self.systemd_mocks(initial_ready=False)
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("no repair attempted", result.stderr)
        self.assertNotIn("cargo build", self.log.read_text())
        self.assertNotIn("restart", self.log.read_text())
        self.assertIn("1.0.0", self.dest.read_text())

    def docker_mocks(self, activation_fails=False, build_fails=False,
                     ready_fails=False, ready_lost_after_build=False,
                     endpoint="http://127.0.0.1:49234/ready"):
        (self.root / "docker-compose.yml").touch()
        self.env["BUILD_FAILS"] = str(int(build_fails))
        self.env["ACTIVATION_FAILS"] = str(int(activation_fails))
        self.env["STATE"] = str(self.root / "state")
        self.env["FIXTURE_READY_URL"] = endpoint
        self.env["SYNAPSE_REPAIR_READY_URL"] = endpoint
        self.env["SYNAPSE_MCP_HOST_PORT"] = "40080"
        self.env["READY_FAILS"] = str(int(ready_fails))
        self.env["READY_LOST_AFTER_BUILD"] = str(int(ready_lost_after_build))
        executable(self.bin / "systemctl", "exit 1")
        executable(self.bin / "curl", """
echo "probe $*" >> "$CALLS"
[[ "${!#}" == "$FIXTURE_READY_URL" ]] || exit 1
if [[ "$READY_LOST_AFTER_BUILD" == 1 ]] && grep -q "compose build" "$CALLS"; then exit 1; fi
if [[ "$READY_FAILS" == 1 ]] && [[ "$(grep -c "compose up" "$CALLS" || true)" == 1 ]]; then exit 1; fi
""")
        executable(self.bin / "sleep", "exit 0")
        executable(self.bin / "docker", '''
echo "docker $*" >> "$CALLS"
case "$1 $2" in
  "compose ps") echo fixture-container;;
  "inspect --format")
    if [[ "$3" == "{{.Image}}" ]]; then echo sha256:fixture-before; else echo synapse:dev; fi;;
  "compose config") echo synapse:dev;;
  "image tag") exit 0;;
  "compose build") if [[ "$BUILD_FAILS" == 1 ]]; then exit 1; fi;;
  "compose up")
    if [[ "$ACTIVATION_FAILS" == 1 && ! -f "$STATE" ]]; then touch "$STATE"; exit 1; fi;;
  *) exit 1;;
esac
''')

    def test_compose_build_failure_never_recreates(self):
        self.docker_mocks(build_fails=True)
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn("compose up", self.log.read_text())
        self.assertNotIn("docker stop", self.log.read_text())

    def test_compose_activation_failure_restores_old_image(self):
        self.docker_mocks(activation_fails=True)
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("previous image restored", result.stderr)
        self.assertEqual(self.log.read_text().count("docker compose up"), 2)
        self.assertIn("docker image tag sha256:fixture-before synapse:dev", self.log.read_text())


    def test_compose_repair_probes_custom_endpoint_and_rollback(self):
        self.docker_mocks(ready_fails=True)
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("previous image restored", result.stderr)
        calls = self.log.read_text().splitlines()
        probes = [line for line in calls if line.startswith("probe ")]
        self.assertTrue(probes)
        self.assertTrue(all(line.endswith("http://127.0.0.1:49234/ready") for line in probes))
        self.assertLess(calls.index(probes[0]), next(i for i, line in enumerate(calls) if "compose build" in line))
        self.assertEqual(sum("docker compose up" in line for line in calls), 2)

    def test_compose_missing_or_wrong_endpoint_never_builds_or_recreates(self):
        for url in ("", "http://127.0.0.1:40080/ready"):
            with self.subTest(url=url):
                self.log.write_text("")
                self.docker_mocks()
                self.env["SYNAPSE_REPAIR_READY_URL"] = url
                result = self.run_script("scripts/repair.sh")
                self.assertNotEqual(result.returncode, 0)
                self.assertNotIn("compose build", self.log.read_text())
                self.assertNotIn("compose up", self.log.read_text())
                self.assertNotIn("image tag", self.log.read_text())

    def test_compose_readiness_lost_during_build_restores_tag_without_recreate(self):
        self.docker_mocks(ready_lost_after_build=True)
        result = self.run_script("scripts/repair.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("refusing to activate", result.stderr)
        self.assertNotIn("compose up", self.log.read_text())
        self.assertIn("docker image tag sha256:fixture-before synapse:dev", self.log.read_text())

    def stage_release(self, complete=True, draft=True, initial_assets=None):
        state = self.root / "release.json"
        state.write_text(json.dumps({"draft": draft, "assets": initial_assets or []}))
        self.env.update({
            "GH_FIXTURE": str(state),
            "GITHUB_REPOSITORY": "fixture/synapse",
            "TAG": "v1.2.3",
            "RELEASE_NAME": "fixture",
        })
        gh = self.bin / "gh"
        gh.write_text(f"#!{sys.executable}\n" + r"""
import json, os, pathlib, sys
file=pathlib.Path(os.environ["GH_FIXTURE"])
data=json.loads(file.read_text())
args=sys.argv[1:]
operation=args[1]
if operation == "view":
    if ".isDraft" in args:
        print(str(data["draft"]).lower())
    elif ".assets[].name" in args:
        print("\n".join(data["assets"]))
elif operation == "upload":
    name=pathlib.Path(args[3]).name
    if name not in data["assets"]:
        data["assets"].append(name)
elif operation == "edit":
    assert "--draft=false" in args
    data["draft"]=False
else:
    raise SystemExit("unexpected fixture operation")
file.write_text(json.dumps(data))
""")
        gh.chmod(0o755)
        dist = self.root / "dist/release-assets"
        dist.mkdir(parents=True)
        for name in ["synapse-x86_64.tar.gz", "synapse-x86_64.tar.gz.sha256",
                     "synapse-macos-arm64.tar.gz", "synapse-macos-arm64.tar.gz.sha256"]:
            if complete or name != "synapse-macos-arm64.tar.gz.sha256":
                (dist / name).touch()
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        stage = workflow.split("- name: Stage complete assets and publish draft", 1)[1]
        stage = stage.split("\n  npm:", 1)[0].split("run: |", 1)[1]
        result = subprocess.run(["bash", "-c", textwrap.dedent(stage)], cwd=self.root,
                                env=self.env, capture_output=True, text=True, timeout=20)
        return result, json.loads(state.read_text())

    def test_incomplete_release_stays_draft(self):
        result, state = self.stage_release(complete=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(state["draft"])
        self.assertIn("missing synapse-macos-arm64.tar.gz.sha256", result.stdout)

    def test_complete_release_publishes_only_after_assets(self):
        result, state = self.stage_release()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(state["draft"])
        self.assertEqual(len(state["assets"]), 4)

    def test_published_incomplete_archive_pair_is_rejected_without_upload(self):
        for asset in ["synapse-x86_64.tar.gz", "synapse-x86_64.tar.gz.sha256"]:
            result, state = self.stage_release(draft=False, initial_assets=[asset])
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("incomplete artifact/checksum pair", result.stdout)
            self.assertEqual(state["assets"], [asset])
            self.assertFalse(state["draft"])
            # Stage directories are normally fresh per invocation.
            import shutil
            shutil.rmtree(self.root / "dist")

    def test_registry_publication_depends_on_exact_verified_release_and_npm(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        registry = workflow.split("\n  registry:", 1)[1]
        self.assertIn("needs: [release-meta, publish-release, npm]", registry)
        self.assertIn("checkout-ref: ${{ needs.release-meta.outputs.tag_sha }}", registry)
        self.assertIn("expected-version: ${{ needs.release-meta.outputs.tag_name }}", registry)
        self.assertIn("permissions:\n      contents: read", registry)
        self.assertIn("MCP_PRIVATE_KEY:", registry)
        manual = (ROOT / ".github/workflows/mcp-registry.yml").read_text()
        self.assertIn("workflow_dispatch:", manual)
        self.assertNotIn("types: [published]", manual)

    def test_docker_dependency_layer_preserves_workspace_lockfile(self):
        dockerfile = (ROOT / "config/Dockerfile").read_text()
        self.assertIn("COPY xtask/Cargo.toml xtask/Cargo.toml", dockerfile)
        self.assertIn("xtask/src/main.rs", dockerfile)
        self.assertNotIn("touch src/lib.rs", dockerfile)
        self.assertNotIn("mkdir src &&", dockerfile)
        self.assertEqual(dockerfile.count("cargo build --release --locked -p synapse"), 1)
        self.assertNotIn("Strip xtask workspace member", dockerfile)
        self.assertIn("cargo build --release --locked -p synapse", dockerfile)


if __name__ == "__main__":
    unittest.main()
