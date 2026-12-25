# Toykit 三模 dongle 固件工程（RMK main pinned）

完整 cargo 工程，配置在仓库根目录的 `../keyboard.toml` 和 `../vial.json`（`.cargo/config.toml` 的
`KEYBOARD_TOML_PATH` 与 `build.rs` 已指向它们）。

三个 bin（同一工程共享 rmk features：`nrf52840_ble + ext_adv + split + async_matrix + adafruit_bl + subrating + dongle`）：

| bin | 烧到哪 | 角色 | 源码 |
| --- | --- | --- | --- |
| `central` | 左半区（带按键的主板） | 键盘主手 / split central，普通双模（USB + BLE 主机槽位）+ dongle 槽位（`User11` = SwitchToDongle），电量 `Left` | `src/central.rs` |
| `peripheral` | 右半区 | peripheral id = 0，`col_offset = 5`，电量 `Right` | `src/peripheral.rs` |
| `dongle` | dongle 板（插电脑 USB） | `rmk::dongle` 接收器：扫描/绑定键盘主手，转发 HID + Vial 到主机 | `src/dongle.rs` |

## 构建前：给 RMK 打自动回退补丁

`patches/rmk-dongle-autofallback.patch` 作用于 Cargo 下载的 RMK `cc8451e2` 源码（`~/.cargo/git/checkouts/rmk-*/cc8451e*`）：

```bash
cd firmware
export PATH="$HOME/.cargo/bin:$PATH"
bash scripts/apply-rmk-patch.sh   # 幂等：已应用会跳过
```

补丁内容：dongle 断连或 30 秒未连上时自动切回上一个 BLE 主机槽位；重启不停在 dongle 槽位。

## 编译

```bash
cd firmware
export CC_thumbv7em_none_eabihf=arm-none-eabi-gcc
export LIBCLANG_PATH=$(dirname "$(find /usr/lib -name 'libclang.so*' 2>/dev/null | head -n1)")
bash scripts/apply-rmk-patch.sh
cargo build --release
cargo make uf2 --release   # toykit-central.uf2 / toykit-peripheral.uf2 / toykit-dongle.uf2（+ .hex）
```

工具链：`stable`（`rust-toolchain.toml`），需较新 stable 以编译 pinned embassy。

## 刷写与配对

1. 左半区刷 `toykit-central.uf2`，右半区刷 `toykit-peripheral.uf2`，dongle 板刷 `toykit-dongle.uf2`。
2. 左半区与右半区通过 split BLE 互联；左半区平时就是普通 RMK 双模键盘（`User0`~`User5` 蓝牙主机槽位，`User9` 切换 USB/BLE 输出）。
3. dongle 插电脑 USB，按左半区底行右侧 `User11`（DONGLE / SwitchToDongle）切到 dongle 槽位并完成绑定；之后按键走 dongle，Vial 透传可用。长按 `User11` 5 秒重新寻找 dongle。
4. 拔掉 dongle 数据线：键盘主手自动退回上一个 BLE 主机槽位，恢复蓝牙直连双模；也可以直接给左半区插 USB 线使用。
