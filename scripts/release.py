#!/usr/bin/env python3
"""Build, sign and check the public APKs of a version. Uploads nothing.

SPDX-License-Identifier: GPL-3.0-only

The signing key lives outside this repository and can sign several applications.
Its password is asked for in the terminal or read from the user's Gradle properties,
and reaches the tools through the environment of their own processes only.
"""
from __future__ import annotations

import argparse
import base64
import getpass
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / "artifacts/android"
WORK = ARTIFACTS / ".build/release-universal"
ABIS = ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"]


def load(name: str):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), ROOT / f"scripts/{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


INSPECTOR = load("android-artifacts")
VERSION, VERSION_CODE = INSPECTOR.version()


def gradle_signing(prefix: str) -> dict:
    """The signing properties another application already keeps in the user's Gradle home."""
    path = Path(os.environ.get("GRADLE_USER_HOME", Path.home() / ".gradle")) / "gradle.properties"
    lines = path.read_text(encoding="utf-8").splitlines() if path.is_file() else []
    pairs = (line.split("=", 1) for line in lines if "=" in line and not line.lstrip().startswith("#"))
    values = {name.strip(): value.strip() for name, value in pairs}
    names = ["storeFile", "storePassword", "keyAlias", "keyPassword"]
    missing = [name for name in names if not values.get(f"{prefix}.{name}")]
    if missing:
        raise SystemExit(f"{path} lacks {', '.join(f'{prefix}.{name}' for name in missing)}.")
    if any("\\" in values[f"{prefix}.{name}"] for name in names):
        raise SystemExit(f"{path} uses escapes in {prefix}. Use --keystore and --alias instead.")
    return {name: values[f"{prefix}.{name}"] for name in names}


def github_secrets(signing: dict) -> None:
    """Give the release workflow the key. The values go through standard input, unseen."""
    store = Path(signing["storeFile"]).expanduser().read_bytes()
    for name, value in {
        "AXIOMA_KEYSTORE_BASE64": base64.b64encode(store),
        "AXIOMA_KEYSTORE_PASSWORD": signing["storePassword"].encode(),
        "AXIOMA_KEY_ALIAS": signing["keyAlias"].encode(),
        "AXIOMA_KEY_PASSWORD": signing["keyPassword"].encode(),
    }.items():
        subprocess.run(["gh", "secret", "set", name], cwd=ROOT, input=value, check=True)


def run(command: list, **options) -> None:
    subprocess.run([str(part) for part in command], cwd=ROOT, check=True, **options)


def certificate(keytool: str, store: Path, alias: str, environment: dict) -> str:
    """The key's certificate, which also proves the password before the long build."""
    result = subprocess.run(
        [keytool, "-exportcert", "-keystore", str(store), "-alias", alias, "-storepass:env", "AXIOMA_KEYSTORE_PASSWORD"],
        env=environment, capture_output=True)
    if result.returncode:
        raise SystemExit(f"Cannot open {store} with that password and alias '{alias}'.")
    return hashlib.sha256(result.stdout).hexdigest()


def keep_abi(universal: Path, output: Path, abi: str) -> None:
    """The same package without the native code of the other processors."""
    with zipfile.ZipFile(universal) as source, zipfile.ZipFile(output, "w") as target:
        for entry in source.infolist():
            if entry.filename.startswith("lib/") and entry.filename.split("/")[1] != abi:
                continue
            target.writestr(entry, source.read(entry))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--keystore", type=Path)
    parser.add_argument("--alias")
    parser.add_argument("--gradle-signing", metavar="PREFIX",
                        help="read the key from PREFIX.storeFile and the like in the user's gradle.properties")
    parser.add_argument("--github-secrets", action="store_true",
                        help="only store that key as secrets of the GitHub repository, for its release workflow")
    args = parser.parse_args()
    signing = {}
    if args.gradle_signing:
        signing = gradle_signing(args.gradle_signing)
        if args.github_secrets:
            return github_secrets(signing)
        args.keystore, args.alias = Path(signing["storeFile"]), signing["keyAlias"]
    elif args.github_secrets or not args.keystore or not args.alias:
        parser.error("Give --gradle-signing, or both --keystore and --alias.")
    store = args.keystore.expanduser().resolve()
    if not store.is_file():
        raise SystemExit(f"There is no key at {store}. See docs/development/releasing.md.")
    destination = ARTIFACTS / "release" / VERSION
    # The checksums are written last: without them, an earlier attempt stopped midway.
    if (destination / "SHA256SUMS.txt").exists():
        raise SystemExit(f"{destination.relative_to(ROOT)} already holds a release. Move it away first.")
    sdk = Path(os.environ.get("ANDROID_HOME", Path.home() / "Android/Sdk"))
    ndk = sdk / "ndk/28.2.13676358"
    java = os.environ.get("JAVA_HOME")
    if not java and (Path.home() / "Android/jdk/bin/keytool").is_file():
        java = os.environ["JAVA_HOME"] = str(Path.home() / "Android/jdk")
    if java:
        # apksigner is a script that looks for java in the path.
        os.environ["PATH"] = f"{Path(java) / 'bin'}{os.pathsep}{os.environ['PATH']}"
    keytool = shutil.which("keytool")
    if not keytool:
        raise SystemExit("Set JAVA_HOME to a JDK 17.")

    secret = dict(os.environ)
    if signing:
        secret["AXIOMA_KEYSTORE_PASSWORD"] = signing["storePassword"]
        secret["AXIOMA_KEY_PASSWORD"] = signing["keyPassword"]
    elif "AXIOMA_KEYSTORE_PASSWORD" not in secret:
        secret["AXIOMA_KEYSTORE_PASSWORD"] = getpass.getpass("Key store password: ")
        secret["AXIOMA_KEY_PASSWORD"] = getpass.getpass("Key password (Enter if it is the same): ")
    if not secret.get("AXIOMA_KEY_PASSWORD"):
        secret["AXIOMA_KEY_PASSWORD"] = secret["AXIOMA_KEYSTORE_PASSWORD"]
    signer = certificate(keytool, store, args.alias, secret)

    # Gradle would sign with these too; here the split packages are signed instead.
    clean = {name: value for name, value in os.environ.items() if not name.startswith("AXIOMA_KEY")}
    clean.setdefault("ANDROID_HOME", str(sdk))
    run(["cargo", "test", "--workspace", "--quiet"], env=clean)
    gradle = ROOT / ("gradlew.bat" if os.name == "nt" else "gradlew")
    run([gradle, "assembleRelease", "lintRelease", "--console=plain", "--quiet",
         "-PaxiomaAbis=" + ",".join(ABIS), "-PaxiomaBuildId=release-universal"], env=clean)

    unsigned = WORK / "app/outputs/apk/release/app-release-unsigned.apk"
    destination.mkdir(parents=True, exist_ok=True)
    artifacts = []
    for name in [*ABIS, "universal"]:
        abis = ABIS if name == "universal" else [name]
        package = unsigned
        if name != "universal":
            package = WORK / f"{name}.apk"
            keep_abi(unsigned, package, name)
        aligned = WORK / f"{name}-aligned.apk"
        apk = destination / f"Axioma-{VERSION}-{name}.apk"
        run([INSPECTOR.build_tool(sdk, "zipalign"), "-f", "-P", "16", "4", package, aligned])
        run([INSPECTOR.build_tool(sdk, "apksigner"), "sign", "--ks", store, "--ks-key-alias", args.alias,
             "--ks-pass", "env:AXIOMA_KEYSTORE_PASSWORD", "--key-pass", "env:AXIOMA_KEY_PASSWORD",
             "--v4-signing-enabled", "false", "--out", apk, aligned], env=secret)
        artifacts.append({**INSPECTOR.inspect(apk, sdk, ndk, abis, False, "release", signer),
                          "build_id": name, "verified_runtime_cells": []})
        print(f"{apk.name}: signed and checked, {apk.stat().st_size / 1e6:.1f} MB")

    manifest = ARTIFACTS / f"manifests/release-{VERSION}.json"
    manifest.parent.mkdir(parents=True, exist_ok=True)
    manifest.write_text(json.dumps({
        "configuration": {"variant": "release", "expected_signer_sha256": signer},
        "critical_failures": 0, "status": "partially_verified",
        "artifacts": artifacts, "managed_files": [], "generated_files": [],
    }, indent=2) + "\n", encoding="utf-8")
    (ARTIFACTS / ".matrix.lock").touch()
    load("prepare-release").main(VERSION, VERSION_CODE, manifest)
    print(f"Signing certificate SHA-256: {signer}")
    print(f"Ready in {destination.relative_to(ROOT)}. Nothing was committed or uploaded.")


if __name__ == "__main__":
    try:
        main()
    except (subprocess.CalledProcessError, ValueError) as error:
        sys.exit(f"Release stopped: {error}")
