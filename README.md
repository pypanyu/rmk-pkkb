# Toykit 多配列 · BLE 分体 + USB dongle 固件

仓库根目录的 `keyboard.toml` / `vial.json` 是唯一配置；`firmware/` 是完整的 RMK 固件工程（不再依赖 `rmkit` 在线生成模板）。

## 架构

```
  左半区（peripheral 0） ──BLE──┐
                                ├── dongle（central，插电脑 USB，无按键） ──USB── 电脑
  右半区（peripheral 1） ──BLE──┘
```

| 固件 | 烧到哪块板子 | 源码 |
| --- | --- | --- |
| `toykit-central.uf2` | dongle（nRF52840 开发板，插电脑） | `firmware/src/central.rs`（`#[rmk_central]`） |
| `toykit-peripheral.uf2` | 左半区 | `firmware/src/peripheral.rs`（`#[rmk_peripheral(id = 0)]`） |
| `toykit-peripheral2.uf2` | 右半区 | `firmware/src/peripheral2.rs`（`#[rmk_peripheral(id = 1)]`） |

## 为什么之前在线编译只有 2 个 UF2

旧 `build.yml` 调用 RMK 官方的 `user_build.yml` + `rmkit create`。`rmkit` 会按芯片下载 `rmk-template` 的 `nrf52840_split` 模板（rmk 0.9），
那个模板的 `Cargo.toml` / `Makefile.toml` / `src/` 只定义了 `central` 和 `peripheral` 两个 bin，
没有 `peripheral2`，也不会根据 `keyboard.toml` 里的外设数量增加 bin。所以无论 `keyboard.toml` 怎么写，都只会产出
`central`、`peripheral` 两个 UF2，右半区没有对应固件，也不是真正的 dongle 构建。

现在改为在仓库里直接维护 `firmware/` 工程（RMK main pinned rev，含 `central` / `peripheral` / `peripheral2` 三个 bin），
`keyboard.toml` 已迁移到 RMK main 的 schema。

## 本地编译

依赖：`rustup`（stable + `thumbv7em-none-eabihf` + `llvm-tools`）、`gcc-arm-none-eabi`、`clang` / `libclang`、
`flip-link`、`cargo-make`、`cargo-binutils`、`cargo-hex-to-uf2`。

```bash
cd firmware
export CC_thumbv7em_none_eabihf=arm-none-eabi-gcc
export LIBCLANG_PATH=$(dirname "$(find /usr/lib -name 'libclang.so*' 2>/dev/null | head -n1)")
cargo build --release      # target/thumbv7em-none-eabihf/release/{central,peripheral,peripheral2}
cargo make uf2 --release   # toykit-central.uf2 / toykit-peripheral.uf2 / toykit-peripheral2.uf2（+ .hex）
```

## 刷写

1. 三个板子分别双击复位进 UF2 bootloader（出现 `NRF52BOOT` U 盘）。
2. dongle 拖 `toykit-central.uf2`；左半区拖 `toykit-peripheral.uf2`；右半区拖 `toykit-peripheral2.uf2`。
3. 若之前刷过 0.9 拆分固件（存储区布局不同），建议用 `Toykit` 分支 `reset/` 里的重置固件清一次三块板的存储区再刷。
4. dongle 插电脑 USB；左右半区上电后会自动搜索并连接 dongle（两个半区各自的 `ble_addr` 已在 `keyboard.toml` 中固定）。

## 电量

`keyboard.toml` 里两个 `[[split.peripheral]]` 各自带 `[split.peripheral.battery]`（`battery_adc_pin = "vddh"`，
描述分别为 `Left` / `Right`），dongle 一侧用空的 `[split.central.battery]` 关闭电量采样。
