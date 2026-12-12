# Toykit 重置固件

刷进开发板以后它会：

1. 擦除 RMK 的存储区（键位映射、层配置、行为配置、BLE 绑定信息都在里面），
2. 置 `GPREGRET = 0x57` 后软复位，让 Adafruit nRF52 UF2 bootloader 直接进 DFU 模式，
   电脑上会重新出现那个 U 盘，接着把正式固件拖进去就行。

## 什么时候用

- Vial 里改的键位/配置乱了，想回到 `keyboard.toml` 的出厂默认；
- 蓝牙配对/绑定乱了，电脑或者手机连不上，想清掉绑定重新配对；
- 刷了新固件行为异常，想从干净状态开始排查。

## 怎么刷

和刷正式固件完全一样：双击复位进 bootloader，把 `Toykit-reset.uf2` 拖进 U 盘。
刷完板子会自己重启进 bootloader（U 盘会重新出现），这时再拖入 `Toykit-central.uf2` 即可。

注意：它是给**插 USB 的那一半（central）**用的，peripheral 那半没有需要清的存储，不用刷。

## 擦哪些页

| 地址 | 用途 |
| --- | --- |
| `0x00060000` / `0x00061000` | RMK 0.9 在 nRF + BLE 下 `start_addr` 留空时的默认存储区（老布局，顺手清掉） |
| `0x000EC000` / `0x000ED000` | 本仓库 `keyboard.toml` 里 `[storage] start_addr = 0x000EC000` 的存储区 |

**改存储地址时记得同步 `src/main.rs` 里的 `STORAGE_START` / `STORAGE_SECTORS`**，
以及 `PAGE_SIZE` 保持 4096（nRF52840 的 flash 页大小）。

本固件自身只有 1.5 KB 左右、跑在 `0x1000` 起的位置，擦上面这些页不会动到自己。
如果目标板子的 bootloader 不在 `0xF4000`，先把 ROM 布局确认清楚再改地址，
擦到 bootloader 只能上 SWD 救。

## 本地编译

```bash
cargo make uf2   # 产出 Toykit-reset.uf2 / Toykit-reset.hex
```

CI 里由 `.github/workflows/build.yml` 的 `reset` job 自动编译，产物分别为
`Toykit-reset_uf2` 和 `Toykit-reset_hex`。
