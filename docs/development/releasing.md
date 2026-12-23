# Production APKs and signing key

`scripts/release.py` builds, signs and checks the public APKs. It runs on Linux and
macOS with the tools from [setup](setup.md), and never commits, tags or uploads. The
`Release` workflow runs it on GitHub and publishes the result.
Release builds use `org.axioma.calculator`; debug builds keep
`org.axioma.calculator.debug` and `0.2.0-dev`. Version 0.2.0 has versionCode 5; 0.1.0
had 4.

## The signing key

Axioma shares one key with the author's other Android applications, starting with
Tactus. It is kept outside this repository. Android updates an application only with
packages signed by the same key: if the key or its password is lost, users of every
one of those applications must uninstall to get the next version.

Its location, alias and passwords are in `~/.gradle/gradle.properties`, which only its
owner should be able to read:

```text
tactus.signing.storeFile
tactus.signing.storePassword
tactus.signing.keyAlias
tactus.signing.keyPassword
```

Keep the password in a password manager, and a copy of the key file somewhere other
than this computer. Both are needed to restore it.

0.1.0 was signed with another key, whose password is lost. 0.2.0 therefore cannot
update it in place; the [release notes](../releases/0.2.0.md) say so.

## Publish a version

1. Raise `versionCode` and `versionName` in `app/build.gradle.kts` and `version` in
   `Cargo.toml`, and write `docs/releases/X.Y.Z.md`, the text of the release.
2. Push to `main` and wait for CI.
3. Push the tag, with a `v`:

```bash
git tag v0.2.0 && git push origin v0.2.0
```

`.github/workflows/release.yml` checks that the tag matches the version, runs
`scripts/release.py` and creates the GitHub release with the whole public folder.
Started by hand from the Actions tab, it does the same without publishing and keeps the
packages as an artifact.

The workflow reads the key from four secrets of the repository. Store them once, or
again after changing the key; nothing is displayed:

```bash
python3 scripts/release.py --gradle-signing tactus.signing --github-secrets
```

## Build on this computer

```bash
python3 scripts/release.py --gradle-signing tactus.signing
```

With `--keystore FILE --alias NAME` it uses another key and asks for its password. The
script checks the password against the key before building, and passes it to `keytool` and `apksigner` through their environment only. Then it:

1. Runs the engine tests, the release build for the four ABIs and lint.
2. Takes the universal APK and derives one package per ABI by leaving out the native
   code of the others.
3. Aligns and signs the five packages, and checks each with
   `scripts/android-artifacts.py`: package, version, certificate, alignment, native
   libraries, renderer files, no Internet permission, no key files and no path of the
   builder's home folder.
4. Assembles the public folder with `scripts/prepare-release.py`.

It does not run the application. Test first, as in [testing](testing.md), and record
it in the release notes.

The older `scripts/build-release.ps1` does the same on Windows through the
[Android matrix](android-matrix.md), with the 0.1.0 key under `.dev/signing/`.

## Public folder

The canonical production assets are under `artifacts/android/release/0.2.0/`:

```text
Axioma-0.2.0-arm64-v8a.apk
Axioma-0.2.0-armeabi-v7a.apk
Axioma-0.2.0-x86_64.apk
Axioma-0.2.0-x86.apk
Axioma-0.2.0-universal.apk
Axioma-0.2.0-source.zip
SHA256SUMS.txt
README.md
COMPATIBILITY.md
RELEASE-NOTES.md
KNOWN-ISSUES.md
LICENSE
THIRD-PARTY-NOTICES.txt
```

The directory is an explicit upload selection, not a Git commit. The source ZIP
contains actual Git candidate files, including untracked maintained sources,
tests, build scripts, wrapper, documentation and notices, without staging them.
It excludes `.dev`, SDKs, caches, credentials and APKs. It supplies corresponding
source even if the remote repository still contains only its initial license.

The instrumentation APK stays outside this public folder. Raw logs and the single
central build manifest also remain outside it. The packager verifies all five
application hashes and the signing certificate before writing notes/checksums.
Completed versioned packages are frozen outside disposable matrix cleanup. Their
file hashes remain in central release metadata, and later debug runs preserve
the folder. A second release invocation refuses to overwrite a completed 0.2.0
package; archive it explicitly before replacing an unpublished attempt, or prepare
a new version. Private signing material is always reused and never archived away
as disposable build output.

## Version and ABI evidence

One APK can run on multiple Android versions; do not upload renamed identical
copies for Android 13, 14, 15 and 16. Names identify version and ABI, while
COMPATIBILITY.md separates the minSdk 26/Android 8.0 installation floor from
actual successful installations and functional tests. Universal verification
does not imply its 32-bit libraries ran. Debug results do not establish that a
production APK passed; release instrumentation targets the release application
and uses the same permanent certificate.

The scripts do not commit, tag or publish; only the workflow does, from a pushed tag.
