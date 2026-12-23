#!/usr/bin/env bash
# Tries out the installer made by build-installer.sh:
#     bash scripts/installer/check-installer.sh
# Installs into target/installer/check (a folder with a space in its name),
# runs OSVVM and UVVM testbenches as if on a computer with nothing else
# installed, installs again without the libraries, then uninstalls.
#
# Don't run it if NVC Studio is installed for real on this computer: Windows
# would then list this copy instead, and uninstall it at the end.

set -euo pipefail
cd "$(dirname "$0")/../.."

check="$PWD/target/installer/check"
app="$check/NVC Studio"
setup="$(ls -t target/installer/output/*-setup.exe | head -1)"

fail() {
    echo "FAILED: $*" >&2
    exit 1
}

# install COMPONENTS
install() {
    MSYS2_ARG_CONV_EXCL='*' "$setup" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /NOICONS \
        "/COMPONENTS=$1" "/DIR=$(cygpath -w "$app")" "/LOG=$(cygpath -w "$check/install.log")"
}

# Runs the installed command-line tool the way a bare Windows would: only
# Windows' own folders on PATH, an empty home folder, no Program Files.
bare() {
    env -i "SYSTEMROOT=$SYSTEMROOT" "TEMP=$(cygpath -w "$check/temp")" "TMP=$(cygpath -w "$check/temp")" \
        "USERPROFILE=$(cygpath -w "$check/home")" "PATH=/c/Windows/System32" "$app/nvc-studio-cli.exe" "$@"
}

rm -rf target/installer/check
mkdir -p "$check/home" "$check/temp" "$check/uvvm_project"
cp -r tests/vhdl/projects/osvvm_tb "$check/osvvm_project"
cp -r tests/vhdl/projects/three_libs "$check/plain_project"
cat > "$check/uvvm_project/project.toml" <<'EOF'
[project]
name = "uvvm_check"
[[library]]
name = "work"
files = ["*.vhd"]
[[testbench]]
top = "uvvm_check_tb"
EOF
cat > "$check/uvvm_project/uvvm_check_tb.vhd" <<'EOF'
library uvvm_util;
context uvvm_util.uvvm_util_context;
library bitvis_vip_uart;
use bitvis_vip_uart.uart_bfm_pkg.all;
entity uvvm_check_tb is end entity;
architecture sim of uvvm_check_tb is
begin
    process begin
        check_value(C_UART_BFM_CONFIG_DEFAULT.num_data_bits, 8, error, "UART default");
        report_alert_counters(FINAL);
        std.env.stop;
        wait;
    end process;
end architecture;
EOF

echo "== Everything ticked"
install "main,osvvm,uvvm"
bare install | tee "$check/list.txt"
grep -q OSVVM.08 "$check/list.txt" || fail "OSVVM isn't listed"
grep -q uvvm_util.08 "$check/list.txt" || fail "UVVM isn't listed"
bare build "$(cygpath -w "$check/plain_project")" --run top_tb || fail "plain project"
bare build "$(cygpath -w "$check/osvvm_project")" --run parity_tb | tee "$check/osvvm.txt" || fail "OSVVM project"
grep -q "DONE   PASSED" "$check/osvvm.txt" || fail "no OSVVM result"
bare build "$(cygpath -w "$check/uvvm_project")" --run uvvm_check_tb | tee "$check/uvvm.txt" || fail "UVVM project"
grep -q "Simulation SUCCESS" "$check/uvvm.txt" || fail "no UVVM result"

echo "== Installed again with the libraries unticked"
install "main"
[ ! -e "$app/libraries" ] || fail "the libraries are still there"
bare build "$(cygpath -w "$check/plain_project")" --run top_tb > /dev/null || fail "plain project, second time"

echo "== Uninstalled"
MSYS2_ARG_CONV_EXCL='*' "$app/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
# The uninstaller finishes in a copy of itself, after this one has ended.
for _ in $(seq 20); do
    [ -e "$app" ] || break
    sleep 1
done
[ ! -e "$app" ] || fail "files were left behind: $(find "$app" | head -5)"
echo "All checks passed"
