What is in this installation, and under which licences
======================================================

NVC Studio (nvc-studio.exe, nvc-studio-cli.exe)
    Uses the open-source Rust packages listed in rust-packages.txt.

nvc @NVC_VERSION@ (the "nvc" folder): GNU General Public License, version 3 or later
    Copyright (C) 2011-2026 Nick Gasson. https://github.com/nickg/nvc
    A separate program, unmodified, taken from its official Windows
    installer. NVC Studio starts it as a separate process.
    Licence: nvc-COPYING.txt. Complete source code: nvc-@NVC_VERSION@.tar.gz, in
    this folder; also at https://github.com/nickg/nvc/releases/tag/r@NVC_VERSION@
    You may copy, change and pass on nvc under that licence, whatever the
    terms of the rest of this installation.

    That installer also contains these libraries. Their sources are
    available from MSYS2: https://packages.msys2.org and
    https://github.com/msys2/MINGW-packages
      libreadline8.dll      GNU Readline, GPL 3 or later (nvc-COPYING.txt)
      libtermcap-0.dll      GNU Termcap, GPL 2 or later
      libc++.dll, and LLVM inside nvc.exe
                            Apache License 2.0 with LLVM exceptions
                            (https://llvm.org/LICENSE.txt)
      tcl90.dll, tcl9*      Tcl and Tcllib, BSD style (tcllib.txt)
      libffi-8.dll          MIT (libffi.txt)
      libzstd.dll           BSD 3-clause (zstd.txt)
      zlib1.dll             zlib licence (zlib.txt)
      libtommath.dll        public domain (Unlicense)

Tcllib @TCLLIB_VERSION@ (the "tcllib" folder): BSD style (tcllib.txt)
    https://core.tcl-lang.org/tcllib

OSVVM @OSVVM_VERSION@ (OSVVM* in the "libraries" folder, if installed):
    Apache License 2.0 (osvvm.txt). https://osvvm.org
    Compiled with nvc from https://github.com/osvvm/OsvvmLibraries

UVVM @UVVM_VERSION@ (uvvm* and bitvis* in the "libraries" folder, if installed):
    Apache License 2.0 (uvvm.txt). https://uvvm.org
    Compiled with nvc from https://github.com/UVVM/UVVM
