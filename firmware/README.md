# 固件下载与烧录

三个 image：

| image | 用途 | 文件 |
| --- | --- | --- |
| `central` | **dongle**（插电脑 USB，BLE 连左右半体，带 OLED） | `rmk-central.uf2` / `.hex` |
| `peripheral` | 左半体（peripheral id 0，col_offset 0） | `rmk-peripheral.uf2` / `.hex` |
| `peripheral2` | 右半体（peripheral id 1，col_offset 5） | `rmk-peripheral2.uf2` / `.hex` |

## 取固件

1. **Releases**（推荐）：<https://github.com/pypanyu/rmk-pkkb/releases/latest>
   每次 push 到 `Toykit-v2` 都会自动构建并发一个新 Release（tag `fw-<日期>-<时间>`）。
2. **Actions artifact**：`Build RMK firmware` 跑完后在 run 页底部下载（只保留一段时间）。
3. **本地构建**：

   ```shell
   rustup target add thumbv7em-none-eabihf
   cargo install flip-link cargo-binutils cargo-hex-to-uf2
   cargo build --release --bin central      # dongle
   cargo build --release --bin peripheral   # 左
   cargo build --release --bin peripheral2  # 右
   cargo objcopy --release --target thumbv7em-none-eabihf --bin central -- -O ihex rmk-central.hex
   cargo hex-to-uf2 --input-path rmk-central.hex --output-path rmk-central.uf2 --family nrf52840
   ```

## 烧录顺序

1. 先把**两个半体**烧上（`peripheral` 给左、`peripheral2` 给右，不要弄反）。
2. 再烧 **dongle**（`central`）。
3. 拔掉 USB 线、重新上电，让 dongle 与两个半体通过 BLE 自动配对。

> nice!nano 类板子：双击复位键进 bootloader 盘，把 `.uf2` 拖进去即可；
> 用调试器则 `cargo run --release --bin central`。

## 怎么确认烧对了

- **新固件**：dongle 屏第一行是 `BLE0` + 最近按键的字母，第二行是 `L:87% R:92%`，
  第三行是 `LAYER n`，右侧有 bongo 猫。
- **旧固件**：屏上只有 `BLE0 SRCH` / `L:-- R:--`，没有 `LAYER` 行 —— 那就是老版本。
- **主题切换**：按 `User9` / `User10` 两个键，整屏会出现 `THEME` + 主题名横幅。
  5 套：`BONGO` → `COMPACT` → `BARS` → `FOCUS` → `MODERN`，循环。

## OLED 引脚 / 屏幕尺寸

都在 `keyboard.toml` 的 `[split.central.display]` 里，源码不写死：

```toml
size = "128x32"
[split.central.display.protocol.i2c]
instance = "TWISPI0"
scl = "P0_17"
sda = "P0_20"
```

换屏或改线只改这一段，重编即可。
