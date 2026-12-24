#!/usr/bin/env bash
# Builds the Windows installer: NVC Studio with nvc inside, and OSVVM and
# UVVM as optional parts. Run in Git Bash:
#     bash scripts/installer/build-installer.sh
# Result: target/installer/output/NVC-Studio-<version>-setup.exe
#
# Versions are in versions.env. fetch-tools.sh downloads nvc, Tcllib and Inno
# Setup the first time; OSVVM and UVVM are downloaded here. Also needs git
# and tclsh (both in Git for Windows), Python and Rust.

set -euo pipefail
cd "$(dirname "$0")/../.."

. scripts/installer/versions.env

here="$PWD/scripts/installer"
build="$PWD/target/installer"
stage="$build/stage" # the files to install, one folder per component
main="$stage/main"
tools="$build/tools"
nvc_source="$tools/downloads/nvc-$NVC_VERSION.tar.gz"
tcllib="$tools/tcllib-$TCLLIB_VERSION"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"

fail() {
    echo "error: $*" >&2
    exit 1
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

# Prints a text file with @NVC_VERSION@ etc. replaced.
fill_in_versions() {
    sed "s/@NVC_VERSION@/$NVC_VERSION/g; s/@TCLLIB_VERSION@/$TCLLIB_VERSION/g
        s/@OSVVM_VERSION@/$OSVVM_VERSION/g; s/@UVVM_VERSION@/$UVVM_VERSION/g" "$1"
}

copy_licences() {
    mkdir -p "$main/licences"
    cp "$here"/licences/{libffi,zlib,zstd}.txt "$nvc_source" "$main/licences/"
    fill_in_versions "$here/licences/README.txt" > "$main/licences/README.txt"
    tar -xzOf "$nvc_source" "nvc-$NVC_VERSION/COPYING" > "$main/licences/nvc-COPYING.txt"
    cp "$tcllib/license.terms" "$main/licences/tcllib.txt"
    python "$here/collect-licences.py" "$(cygpath -m "$main/licences/rust-packages.txt")"
}

# get_sources REPOSITORY TAG FOLDER
get_sources() {
    [ -d "$3/.git" ] || git -c core.autocrlf=false clone --recursive --depth=1 -b "$2" "$1" "$3"
}

# compile_library PACKAGE SOURCES: compiles it with nvc's own install
# script, using the very nvc and Tcllib that will be shipped, into
# $stage/PACKAGE. SOURCES is the folder holding the package's sources: the
# script uses what it finds there instead of downloading.
compile_library() {
    local package="$1" sources="$2"
    mkdir -p "$stage/$package"
    PATH="$main/nvc/bin:$PATH" NVC="$(cygpath -m "$main/nvc/bin/nvc.exe")" CACHE="$(cygpath -m "$sources")" \
        NVC_INSTALL_DEST="$(cygpath -m "$stage/$package")" TCLLIBPATH="{$(cygpath -m "$main/tcllib/modules")}" \
        bash "$main/nvc/libexec/nvc/install-$package.sh" "${@:3}" > "$build/$package.log" 2>&1 || {
        tail -30 "$build/$package.log" >&2
        fail "compiling $package failed, see $build/$package.log"
    }
}

compile_osvvm() {
    # nvc's script has its own idea of the OSVVM version and looks for a
    # folder named after it; ours goes there, whichever version it is.
    local script="$main/nvc/libexec/nvc/install-osvvm.sh" expected sources
    expected="$(sed -n 's/^git_wrapper .*OsvvmLibraries //p' "$script")"
    [ -n "$expected" ] || fail "nvc's OSVVM script has changed, see compile_osvvm"
    sources="$build/sources/osvvm-$OSVVM_VERSION/OsvvmLibraries-$expected"
    get_sources https://github.com/osvvm/OsvvmLibraries "$OSVVM_VERSION" "$sources"
    fill_in_versions "$here/OsvvmScriptSettingsPkg_local.vhd" > "$sources/osvvm/OsvvmScriptSettingsPkg_local.vhd"
    compile_library osvvm "$build/sources/osvvm-$OSVVM_VERSION"
    cp "$sources/LICENSE.md" "$main/licences/osvvm.txt"
}

compile_uvvm() {
    local sources="$build/sources/UVVM-$UVVM_VERSION"
    get_sources https://github.com/UVVM/UVVM "$UVVM_VERSION" "$sources"
    compile_library uvvm "$build/sources" "$UVVM_VERSION"
    cp "$sources/LICENSE" "$main/licences/uvvm.txt"
}

bash "$here/fetch-tools.sh"
rm -rf target/installer/stage
mkdir -p "$main" "$build/sources" "$build/output"
cp -r "$tools/nvc-$NVC_VERSION" "$main/nvc"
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
MSYS2_ARG_CONV_EXCL='*' "$tools/inno-$INNO_VERSION/ISCC.exe" /Qp "/DAppVersion=$version" \
    "/DOsvvmVersion=$OSVVM_VERSION" "/DUvvmVersion=$UVVM_VERSION" "/DStageDir=$(cygpath -w "$stage")" \
    "/DOutputDir=$(cygpath -w "$build/output")" "$(cygpath -w "$here/nvc-studio.iss")"
ls -l "$build/output"
