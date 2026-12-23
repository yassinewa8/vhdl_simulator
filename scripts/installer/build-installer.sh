#!/usr/bin/env bash
# Builds the Windows installer: NVC Studio with nvc inside, and OSVVM and
# UVVM as optional parts. Run in Git Bash:
#     bash scripts/installer/build-installer.sh
# Result: target/installer/output/NVC-Studio-<version>-setup.exe
#
# Needs (the script says what is missing):
#   - nvc 1.23.0, installed with its own installer (NVC_DIR to change where)
#   - its source, nvc-1.23.0.tar.gz from the same release page, in
#     target/installer/downloads/nvc-src/. The GPL asks for the exact source.
#   - Inno Setup 6 (ISCC to say where ISCC.exe is)
#   - Tcllib: `cli install osvvm --get-tcllib` downloads it
#   - git, tclsh (both in Git for Windows) and Python
# OSVVM and UVVM are downloaded the first time.

set -euo pipefail
cd "$(dirname "$0")/../.."

NVC_VERSION=1.23.0
NVC_SOURCE_SHA256=10dab7ea016d8a2f7c4ea74a438b6c999423007aa69c0568fedb59564440b3e2
NVC_DIR="${NVC_DIR:-/c/Program Files/NVC}"
OSVVM_TAG=2025.06a

here="$PWD/scripts/installer"
build="$PWD/target/installer"
stage="$build/stage" # the files to install, one folder per component
main="$stage/main"
nvc_source="$build/downloads/nvc-src/nvc-$NVC_VERSION.tar.gz"
tcllib="$HOME/.cache/nvc-studio/tcllib"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"

fail() {
    echo "error: $*" >&2
    exit 1
}

find_iscc() {
    local candidate
    for candidate in "${ISCC:-}" "$build/inno/ISCC.exe" "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" \
        "/c/Program Files/Inno Setup 6/ISCC.exe" "$(cygpath "${LOCALAPPDATA:-/}")/Programs/Inno Setup 6/ISCC.exe"; do
        if [ -f "$candidate" ]; then
            echo "$candidate"
            return
        fi
    done
    fail "Inno Setup 6 not found (https://jrsoftware.org/isinfo.php)"
}

check_tools() {
    "$NVC_DIR/bin/nvc.exe" --version | grep "^nvc $NVC_VERSION " || fail "nvc $NVC_VERSION not found in $NVC_DIR"
    echo "$NVC_SOURCE_SHA256 *$nvc_source" | sha256sum --check --quiet || fail "nvc's source is missing or wrong: $nvc_source"
    [ -d "$tcllib/modules" ] || fail "Tcllib not found in $tcllib; run: cargo run -p cli -- install osvvm --get-tcllib"
    iscc="$(find_iscc)"
}

# The Microsoft C runtime goes inside the programs (crt-static), so they
# start on a computer that doesn't have it. A separate target folder, so the
# normal builds aren't redone with this setting.
build_programs() {
    # Error messages inside the programs name source files; the remapping
    # shortens those paths, which would otherwise show the user name of
    # whoever built this. (Options are separated by the character 0x1f.)
    local flags=(-Ctarget-feature=+crt-static
        "--remap-path-prefix=$(cygpath -w "$HOME/.cargo")=cargo"
        "--remap-path-prefix=$(cygpath -w "$PWD")=nvc-studio")
    CARGO_ENCODED_RUSTFLAGS="$(IFS=$'\x1f'; echo "${flags[*]}")" CARGO_TARGET_DIR="$build/cargo" \
        cargo build --release --locked -p app -p cli
    python "$here/check-no-user-paths.py" "$build"/cargo/release/{app,cli}.exe
    cp "$build/cargo/release/app.exe" "$main/nvc-studio.exe"
    cp "$build/cargo/release/cli.exe" "$main/nvc-studio-cli.exe"
    cp "$here/nvc-studio.ico" "$main/"
}

# Tcllib's scripts, without its tests, manuals and pictures.
copy_tcllib() {
    mkdir -p "$main/tcllib"
    (cd "$tcllib" && find modules -type f \( -name '*.tcl' -o -name '*.tm' -o -name '*.txt' -o -name '*.msg' \) -print0 |
        tar --null -cf - -T -) | tar -xf - -C "$main/tcllib"
}

copy_licences() {
    mkdir -p "$main/licences"
    cp "$here"/licences/*.txt "$nvc_source" "$main/licences/"
    tar -xzOf "$nvc_source" "nvc-$NVC_VERSION/COPYING" > "$main/licences/nvc-COPYING.txt"
    cp "$tcllib/license.terms" "$main/licences/tcllib.txt"
    python "$here/collect-licences.py" "$(cygpath -m "$main/licences/rust-packages.txt")"
}

# compile_library PACKAGE: compiles it with nvc's own install script, using
# the very nvc and Tcllib that will be shipped, into $stage/PACKAGE.
compile_library() {
    local package="$1"
    mkdir -p "$stage/$package"
    # git settings: see install_environment in crates/nvc/src/install.rs.
    PATH="$main/nvc/bin:$PATH" NVC="$(cygpath -m "$main/nvc/bin/nvc.exe")" CACHE="$(cygpath -m "$build/sources")" \
        NVC_INSTALL_DEST="$(cygpath -m "$stage/$package")" TCLLIBPATH="{$(cygpath -m "$main/tcllib/modules")}" \
        GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.autocrlf GIT_CONFIG_VALUE_0=false \
        bash "$main/nvc/libexec/nvc/install-$package.sh" > "$build/$package.log" 2>&1 ||
        fail "compiling $package failed, see $build/$package.log"
}

compile_osvvm() {
    local sources="$build/sources/OsvvmLibraries-$OSVVM_TAG"
    if [ ! -d "$sources/.git" ]; then
        git -c core.autocrlf=false clone --recursive --depth=1 -b "$OSVVM_TAG" \
            https://github.com/osvvm/OsvvmLibraries "$sources"
    fi
    cp "$here/OsvvmScriptSettingsPkg_local.vhd" "$sources/osvvm/"
    compile_library osvvm
    cp "$sources/LICENSE.md" "$main/licences/osvvm.txt"
}

compile_uvvm() {
    compile_library uvvm
    cp "$build"/sources/UVVM-*/LICENSE "$main/licences/uvvm.txt"
}

check_tools
rm -rf target/installer/stage
mkdir -p "$main" "$build/sources" "$build/output"
cp -r "$NVC_DIR" "$main/nvc"
copy_tcllib
copy_licences

echo "Compiling the programs, OSVVM and UVVM..."
compile_osvvm & osvvm_job=$!
compile_uvvm & uvvm_job=$!
build_programs
wait "$osvvm_job"
wait "$uvvm_job"
[ -d "$stage/osvvm/OSVVM.08" ] || fail "OSVVM.08 is missing"
[ -d "$stage/uvvm/uvvm_util.08" ] || fail "uvvm_util.08 is missing"

echo "Making the installer..."
# Git Bash turns options like /D into paths unless told not to.
MSYS2_ARG_CONV_EXCL='*' "$iscc" /Qp "/DAppVersion=$version" "/DStageDir=$(cygpath -w "$stage")" \
    "/DOutputDir=$(cygpath -w "$build/output")" "$(cygpath -w "$here/nvc-studio.iss")"
ls -l "$build/output"
