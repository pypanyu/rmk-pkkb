#!/usr/bin/env bash
# 把 patches/rmk-dongle-autofallback.patch 打到 Cargo 下载的固定 rev RMK 源码上（pypanyu/rmk 55b3a66）。
# 用法：bash scripts/apply-rmk-patch.sh   （在仓库根目录执行，CI 与本地编译前都需要先跑一次）
# 幂等：已经打过补丁会直接提示并退出。
# 离线可用：只要 $CARGO_HOME/git/checkouts 里已有该 rev 的 RMK，就不会访问网络。
set -euo pipefail

# 与 Cargo.toml 里 rmk 依赖的 rev 前缀保持一致（55b3a66707f1f08eda919d11d3644daa0f774c9d）
REV_PREFIX="55b3a66"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
PATCH_FILE="$REPO_DIR/patches/rmk-dongle-autofallback.patch"
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"

if [ ! -f "$PATCH_FILE" ]; then
  echo "找不到补丁文件: $PATCH_FILE" >&2
  exit 1
fi

find_rmk_dir() {
  # 只找 pypanyu/rmk 的 checkout（目录名 rmk-* 或 rmk-pkkb-* 都兼容）
  find "$CARGO_HOME_DIR/git/checkouts" -maxdepth 2 -type d -name "${REV_PREFIX}*" 2>/dev/null | head -n1 || true
}

RMK_DIR="$(find_rmk_dir)"
if [ -z "$RMK_DIR" ]; then
  echo "未在 $CARGO_HOME_DIR/git/checkouts 找到 RMK ${REV_PREFIX}* 的 checkout，尝试 cargo fetch ..."
  (cd "$REPO_DIR" && cargo fetch --quiet) || true
  RMK_DIR="$(find_rmk_dir)"
fi
if [ -z "$RMK_DIR" ]; then
  echo "未找到 RMK ${REV_PREFIX}* 的 Cargo checkout，请先确认网络可访问 github.com/pypanyu/rmk" >&2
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
echo "已应用 dongle 自动回退补丁（含 profile 名空格分隔 -> \"Toykit N\"）。"
# 强制 rmk / rmk-types / rmk-config 重新编译，避免复用打补丁前的编译产物（离线执行，失败忽略）。
# 键盘包与 dongle 独立 crate 各有自己的 target 目录，两边都要清。
for manifest in "$REPO_DIR/Cargo.toml" "$REPO_DIR/dongle/Cargo.toml"; do
  [ -f "$manifest" ] || continue
  cargo clean -p rmk -p rmk-types -p rmk-config --release --offline --manifest-path "$manifest" >/dev/null 2>&1 || true
done