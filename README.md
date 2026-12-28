# Toykit 多配列 · 三模（USB / BLE / dongle）分体键盘固件

仓库根目录的 `keyboard.toml` / `vial.json` 是唯一配置；`firmware/` 是完整的 RMK 固件工程（不再依赖 `rmkit` 在线生成模板）。
固件基于 RMK main 固定 rev `cc8451e2`，并在构建前应用 `firmware/patches/rmk-dongle-autofallback.patch`（dongle 断连自动回退蓝牙双模）。

## 架构

```
                       ┌─ USB 有线 / 6 路 BLE 主机直连（普通双模键盘）
  左半区 = 键盘主手 ──┤
  （split central）    └─ 按 User11 切到 dongle 槽位 ──BLE──> dongle 接收器（插电脑 USB）──USB──> 电脑
        │
        └──BLE split──> 右半区（peripheral 0）
```

| 固件 | 烧到哪块板子 | 角色 | 源码 |
| --- | --- | --- | --- |
| `toykit-central.uf2` | **左半区**（带按键的主板） | 键盘主手 / split central，普通双模（USB 有线 + BLE 主机槽位）+ dongle 槽位；电量描述 `Left` | `firmware/src/central.rs`（`#[rmk_central]`，`dongle` feature） |
| `toykit-peripheral.uf2` | **右半区** | 从属外设（peripheral id = 0，`col_offset = 5`）；电量描述 `Right` | `firmware/src/peripheral.rs`（`#[rmk_peripheral(id = 0)]`） |
| `toykit-dongle.uf2` | **dongle 板**（插电脑的 nRF52840 开发板） | `rmk::dongle` 接收器：扫描并绑定键盘主手，把 HID 与 Vial 透传给 USB 主机 | `firmware/dongle/src/main.rs`（独立 crate `firmware/dongle/`） |

> 注意：和旧版“dongle 当 split central、左右半区都是外设”的布局不同，现在 **左半区才是键盘主手（central）**，dongle 板是独立的接收器固件。

## 使用方法

1. 左半区刷 `toykit-central.uf2`、dongle 板刷 `toykit-dongle.uf2`（右半区 `toykit-peripheral.uf2` 未变可继续用）。升级不会清空左半区原有的 Vial 键位、蓝牙配对和 split 配对；dongle 固件使用单独的干净存储区 `0xF0000..0xF4000`。
2. **蓝牙双模直连**：不给左半区插线时，它和普通 RMK 无线键盘一样工作——`User0`~`User5` 切到对应蓝牙主机槽位（长按 5 秒重新配对；各通道广播名为 `Toykit 1` ~ `Toykit 6`，扫描时可区分），`User6/User7` 切换下一个/上一个主机槽位，`User9` 在 USB/BLE 输出间切换。右半区的按键经 split 链路汇入左半区。
3. **进入 dongle 模式**：把 dongle 板插到电脑 USB；按一下默认配列（HHKB2U）**右半区底行中间键** **`User11`（DONGLE，SwitchToDongle，矩阵位置 (3,7)）**，键盘主手切到专属 dongle 槽位，并和 dongle 板配对（首次自动配对；之后自动回连）。之后所有键值经 dongle 板转发给电脑，Vial 也透传可用。长按 `User11` 5 秒 = 清除当前 dongle 绑定并寻找新的 dongle。
4. **拔掉 dongle 数据线自动恢复双模**：dongle 断电后 BLE 链路断开，键盘主手会自动切回上一个 BLE 主机槽位（重新连接已配对的蓝牙主机，或可直接用 `User0~User5` 切槽位/配对）；也可以随时直接给左半区插 USB 线当有线键盘用。若按下 `User11` 时 dongle 不在线，30 秒内没连上也会自动退回上一个主机槽位，不会卡在 dongle 槽位。
5. 开机默认回到主机槽位（dongle 槽位只在运行时选择，掉电重启后不会停在 dongle 槽位）。

## 电量显示

- 左半区（central）、右半区（peripheral）各自在 `keyboard.toml` 里配置 `battery_adc_pin = "vddh"`（nRF52840 内部 VDDH 1/5 分压），`battery_user_description` 分别为 `Left` / `Right`。
- 蓝牙直连时，主机端会收到键盘电量（左半区）以及经 split 上报的右半区电量（`Left` / `Right`）；使用 dongle 时也会把电量状态经 GATT 发给 dongle 再转发。
- dongle 板本身不采样电量（接收器不需要电池）。

## 自动回退补丁说明

`firmware/patches/rmk-dongle-autofallback.patch` 打在 RMK `cc8451e2` 源码上（构建前由 `firmware/scripts/apply-rmk-patch.sh` 自动应用，脚本幂等）：

- 记录切换 dongle 槽位前的上一个 BLE 主机槽位；
- dongle 槽位的链路断开（dongle 拔线/断电）且不是长按 `User11` 主动重新配对时，自动切回上一个主机槽位；
- dongle 槽位广播 30 秒仍未连上 dongle 时，自动切回上一个主机槽位；
- 重启后若存储里记录的是 dongle 槽位，则从主机槽位 0 启动；
- dongle 链路使用 7.5ms 连接间隔 / latency 0（忽略主机或键盘侧默认的空闲延迟参数），降低 dongle 模式打字延迟；
- 各蓝牙主机通道（`User0`~`User5`）广播名为 `Toykit 1` ~ `Toykit 6`，dongle 槽位保持 `Toykit`。

## 本地编译

依赖：`rustup`（stable + `thumbv7em-none-eabihf` + `llvm-tools`）、`gcc-arm-none-eabi`、`clang` / `libclang`、
`flip-link`、`cargo-make`、`cargo-binutils`、`cargo-hex-to-uf2`。

```bash
cd firmware
export CC_thumbv7em_none_eabihf=arm-none-eabi-gcc
export LIBCLANG_PATH=$(dirname "$(find /usr/lib -name 'libclang.so*' 2>/dev/null | head -n1)")
bash scripts/apply-rmk-patch.sh             # 给 Cargo checkout 的 RMK cc8451e2 打自动回退补丁（已打过会跳过）
cargo build --release                        # central / peripheral
(cd dongle && cargo build --release)         # dongle 独立 crate（dongle + ext_adv）
cargo make uf2 --release                     # toykit-central.uf2 / toykit-peripheral.uf2 / toykit-dongle.uf2（+ .hex）
```

## 刷写

1. 三块板分别双击复位进 UF2 bootloader（出现 `NRF52BOOT` U 盘）。
2. 左半区拖 `toykit-central.uf2`；右半区拖 `toykit-peripheral.uf2`；dongle 板拖 `toykit-dongle.uf2`。
3. 左半区存储区仍为 `0xEC000..0xF0000`，原有 Vial 键位与蓝牙绑定继续保留；RMK 补丁会在加载存储键位表后强制把第 0 层 `(3,7)`（右半区底行中间键）设为 `User11`（SwitchToDongle），所以无论 Vial 里以前怎么映射，这颗键都能进入 dongle 槽位。dongle 板使用 `0xF0000..0xF4000` 干净存储区，首次上电自动格式化并进入配对扫描。
4. 测试 dongle 时：**左半区拔掉 USB 数据线用电池供电**，只把 dongle 板插电脑；先插 dongle，再按右半区底行中间键 `User11`（默认 HHKB2U 的 (3,7)）。若左半区插着电脑 USB，键盘默认优先走 USB 有线输出，不走 dongle。
