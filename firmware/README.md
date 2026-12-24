# Toykit dongle 固件工程（RMK main）

完整 cargo 工程，配置在仓库根目录的 `../keyboard.toml` 和 `../vial.json`（`.cargo/config.toml` 的
`KEYBOARD_TOML_PATH` 与 `build.rs` 已指向它们）。

三个 bin：

| bin | 烧到哪 | 源码 |
| --- | --- | --- |
| `central` | dongle（split central，无按键，USB 连电脑） | `src/central.rs` |
| `peripheral` | 左半区（id = 0） | `src/peripheral.rs` |
| `peripheral2` | 右半区（id = 1） | `src/peripheral2.rs` |

```bash
cd firmware
export CC_thumbv7em_none_eabihf=arm-none-eabi-gcc
export LIBCLANG_PATH=$(dirname "$(find /usr/lib -name 'libclang.so*' 2>/dev/null | head -n1)")
cargo build --release
cargo make uf2 --release   # toykit-central.uf2 / toykit-peripheral.uf2 / toykit-peripheral2.uf2
```

工具链：`stable`（`rust-toolchain.toml`），需较新 stable（≥ 1.97 左右）以编译 pinned embassy。
