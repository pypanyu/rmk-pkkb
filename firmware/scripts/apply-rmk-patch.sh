#!/usr/bin/env bash
# 把 firmware/patches/rmk-dongle-autofallback.patch 打到 Cargo 下载的固定 rev RMK 源码上。
# 用法：bash scripts/apply-rmk-patch.sh   （在 firmware/ 目录下执行）
# 幂等：已经打过补丁会直接提示并退出；CI 与本地编译前都需要先跑一次。
set -euo pipefail

REV_PREFIX="cc8451e"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
FW_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
PATCH_FILE="$FW_DIR/patches/rmk-dongle-autofallback.patch"
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"

if [ ! -f "$PATCH_FILE" ]; then
  echo "找不到补丁文件: $PATCH_FILE" >&2
  exit 1
fi

cd "$FW_DIR"
# 确保 git 依赖已被 Cargo 下载到 $CARGO_HOME/git/checkouts
cargo fetch --quiet

RMK_DIR="$(find "$CARGO_HOME_DIR/git/checkouts" -maxdepth 2 -type d -name "${REV_PREFIX}*" | head -n1 || true)"
if [ -z "$RMK_DIR" ]; then
  echo "未找到 RMK ${REV_PREFIX}* 的 Cargo checkout，请先确认网络可访问 github.com/rmk-rs/rmk" >&2
  exit 1
fi
echo "RMK checkout: $RMK_DIR"

if patch -p1 -R --dry-run -s -d "$RMK_DIR" < "$PATCH_FILE" >/dev/null 2>&1; then
  echo "补丁已应用，跳过。"
  exit 0
fi

if ! patch -p1 --dry-run -s -d "$RMK_DIR" < "$PATCH_FILE" >/dev/null 2>&1; then
  echo "补丁无法干净应用（RMK 源码可能已变化），请检查 $PATCH_FILE" >&2
  patch -p1 --dry-run -d "$RMK_DIR" < "$PATCH_FILE" || true
  exit 1
fi

patch -p1 -s -d "$RMK_DIR" < "$PATCH_FILE"
echo "已应用 dongle 自动回退补丁。"
# 强制 rmk 重新编译，避免复用打补丁前的编译产物
cargo clean -p rmk --release >/dev/null 2>&1 || true
