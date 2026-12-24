#!/usr/bin/env bash
# Downloads what build-installer.sh needs into target/installer/tools, in
# the versions given in versions.env. Files that are already there are kept.
# Every file must match its checksum before it is used.
#
# nvc is only unpacked, not installed: the nvc on this computer stays as it is.

set -euo pipefail
cd "$(dirname "$0")/../.."
. scripts/installer/versions.env

tools="$PWD/target/installer/tools"
downloads="$tools/downloads"
mkdir -p "$downloads"

# download NAME URL SHA256: into $downloads/NAME
download() {
    local file="$downloads/$1"
    if [ ! -f "$file" ]; then
        echo "Downloading $1"
        curl -fsSL --retry 3 -o "$file.part" "$2"
        mv "$file.part" "$file"
    fi
    echo "$3 *$file" | sha256sum --check --quiet || {
        echo "error: $file is not the expected file (see versions.env)" >&2
        exit 1
    }
}

nvc_release="https://github.com/nickg/nvc/releases/download/r$NVC_VERSION"
inno_release="https://github.com/jrsoftware/issrc/releases/download/is-${INNO_VERSION//./_}"
download "nvc-$NVC_VERSION.msi" "$nvc_release/nvc-$NVC_VERSION.msi" "$NVC_MSI_SHA256"
download "nvc-$NVC_VERSION.tar.gz" "$nvc_release/nvc-$NVC_VERSION.tar.gz" "$NVC_SOURCE_SHA256"
download "tcllib-$TCLLIB_VERSION.tar.gz" \
    "https://core.tcl-lang.org/tcllib/uv/tcllib-$TCLLIB_VERSION.tar.gz" "$TCLLIB_SHA256"
download "innosetup-$INNO_VERSION.exe" "$inno_release/innosetup-$INNO_VERSION.exe" "$INNO_SHA256"

# Each tool is unpacked to a folder with its version in the name, under a
# temporary name first, so one that was cut short is never taken as done.
if [ ! -d "$tools/nvc-$NVC_VERSION" ]; then
    echo "Unpacking nvc"
    # /a unpacks the .msi without installing it.
    MSYS2_ARG_CONV_EXCL='*' msiexec.exe /a "$(cygpath -w "$downloads/nvc-$NVC_VERSION.msi")" /qn \
        "TARGETDIR=$(cygpath -w "$tools/nvc-unpacked")"
    program="$(find "$tools/nvc-unpacked" -path '*/bin/nvc.exe')"
    mv "$(dirname "$(dirname "$program")")" "$tools/nvc-$NVC_VERSION"
fi
if [ ! -d "$tools/tcllib-$TCLLIB_VERSION" ]; then
    echo "Unpacking Tcllib"
    mkdir -p "$tools/tcllib-unpacked"
    tar -xzf "$downloads/tcllib-$TCLLIB_VERSION.tar.gz" -C "$tools/tcllib-unpacked"
    mv "$tools"/tcllib-unpacked/*/ "$tools/tcllib-$TCLLIB_VERSION"
fi
if [ ! -d "$tools/inno-$INNO_VERSION" ]; then
    echo "Installing Inno Setup (into the tools folder)"
    MSYS2_ARG_CONV_EXCL='*' "$downloads/innosetup-$INNO_VERSION.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART \
        /CURRENTUSER /NOICONS "/DIR=$(cygpath -w "$tools/inno-$INNO_VERSION")"
fi
echo "Tools are ready in $tools"
