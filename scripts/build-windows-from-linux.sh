#!/usr/bin/env bash
# Cross-compiles the Windows installer on Ubuntu.
# Needs: rustup target add x86_64-pc-windows-gnu
#        sudo apt install gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix nsis
set -euo pipefail
cd "$(dirname "$0")/../apps/desktop"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
pnpm install --frozen-lockfile
pnpm tauri build --target x86_64-pc-windows-gnu --bundles nsis
