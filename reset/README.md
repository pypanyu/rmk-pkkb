# Toykit 重置固件（reset.uf2）

刷进板子以后它会：

1. 擦除 RMK 的存储区（键位映射、层/行为配置、BLE 主机绑定、split 配对、dongle 绑定、OLED 主题记忆）；
2. 置 `GPREGRET = 0x57` 后软复位，让 Adafruit nRF52840 UF2 bootloader 直接进 DFU 模式，
   电脑上会重新出现 `NRF52BOOT` U 盘，接着把正式固件拖进去就行。

## 什么时候用

- Vial 里改的键位/配置乱了，想回到 `keyboard.toml` 的出厂默认；
- BLE 配对 / 2.4G dongle 绑定乱了想彻底清掉重新配对；
- 刷了新固件行为异常，想从干净状态开始排查。

## 怎么刷

和刷正式固件完全一样：目标板双击复位进 bootloader，把 `Toykit-reset.uf2` 拖进 U 盘。
刷完板子会自己重启回到 bootloader（U 盘重新出现），这时再拖入对应正式固件：

| 板子 | 擦掉的存储 | 重刷的正式固件 |
| --- | --- | --- |
| 左半区 central（键盘主手） | `0xEC000..0xF0000`（4 页） | `rmk-central.uf2` |
| 右半区 peripheral | `0xEC000..0xF0000`（4 页） | `rmk-peripheral.uf2` |
| dongle 接收器 | `0xF0000..0xF4000`（4 页） | `rmk-dongle.uf2` |

一份 `Toykit-reset.uf2` 三块板通用：它把 `0xEC000..0xF4000` 这 8 页一起擦掉，
刷在哪块板上就清哪块板的存储（另一段存储本就不属于那块板，擦掉也无影响）。

## 擦哪些页

| 地址 | 用途 |
| --- | --- |
| `0x000EC000 .. 0x000EFFFF` | `keyboard.toml` `[storage] start_addr = 0xEC000, num_sectors = 4`：左/右半区键盘存储 |
| `0x000F0000 .. 0x000F3FFF` | `dongle/src/main.rs` `start_addr = 0xF0000, num_sectors = 4`：dongle 独立存储（绑定 + 主题 slot） |

**改存储地址/扇区数时记得同步 `src/main.rs` 里的 `STORAGE_START` / `STORAGE_SECTORS`**，
`PAGE_SIZE` 保持 4096（nRF52840 flash 页大小）。Adafruit UF2 bootloader 在 `0xF4000` 以上，
擦除范围不碰 bootloader；本固件自身 1.3 KB 左右、跑在 `0x1000` 起，也不碰自己。
如果目标板子的 bootloader 不在 `0xF4000`，先确认 ROM 布局再改地址。

## 本地编译

```bash
cargo build --release --offline
cargo objcopy --offline --release --target thumbv7em-none-eabihf --bin toykit-reset -- -O ihex Toykit-reset.hex
cargo hex-to-uf2 --input-path Toykit-reset.hex --output-path Toykit-reset.uf2 --family nrf52840
```