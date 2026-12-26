# Toykit v2 — 三模（USB 有线 / BLE 主机直连 / USB dongle）BLE 分体键盘 + dongle OLED

在 v2（dongle 当 split central）基础上升级为与分支 `Toykit多配列-dongle` 相同的**三模架构**，
同时保留 v2 的 dongle OLED（5 套主题、BongoCat 动画、按键实时字母、左右手电量、主题掉电保存）：

- **左半区 = 键盘主手 / split central**：平时就是普通 RMK 双模键盘（USB 有线 + **3 个 BLE 主机槽位**，
  蓝牙广播名 `Toykit 1` / `Toykit 2` / `Toykit 3`），另外带一个只属于 USB dongle 的 BLE 绑定槽位。
  按 `User8`（`SwitchToDongle` = `User(N+5)`，N = 3，物理键右半区底行中间 `(3,7)`）切到 dongle 槽位，
  按键经 BLE 发给 dongle 板；长按 `User8` 5 秒 = 清除 dongle 绑定并重新寻找。
- **右半区 = peripheral 0**（`col_offset = 5`）。
- **dongle 板 = 独立的 `rmk::dongle` USB 接收器 + OLED**：插电脑 USB，扫描并绑定左半区的 dongle 槽位，
  把 HID 与 Vial 透传给电脑；板上的 0.91 寸 SSD1306（128×32）由 `dongle/src/bongocat.rs` 驱动。
- **自动回退**：拔掉 dongle 数据线（或按下 `User8` 后 30 秒内没连上 dongle），键盘主手自动切回上一个
  BLE 主机槽位，恢复蓝牙直连双模。

整块键盘仍是 `4 行 × 10 列`，keymap 与原 v2 一致，只把底行右半区的 `(3,7)` 从 `RAlt` 改成 `User8`
（`RAlt` 挪到 Num 层 `(3,7)`，也可在 Vial 里拖到任意键）。

## 固件镜像（刷错板子会用不了，务必对照）

| 固件 | 刷到哪块板子 | 角色 | 源码 |
| --- | --- | --- | --- |
| `rmk-central.uf2` | **左半区**（带按键的主板，键盘主手） | split central：4×5 矩阵 + Left 电量 + USB 有线 + BLE 主机槽位 `Toykit 1~3` + dongle 槽位（`dongle` feature） | `src/central.rs`（`#[rmk_central]`） |
| `rmk-peripheral.uf2` | **右半区** | peripheral 0（`col_offset = 5`）+ Right 电量 | `src/peripheral.rs`（`#[rmk_peripheral(id = 0)]`） |
| `rmk-dongle.uf2` | **dongle 板**（插电脑的 nRF52840 板，带 OLED） | `rmk::dongle` 接收器 + OLED 主题渲染器 | 独立 crate `dongle/`：`dongle/src/main.rs` + `dongle/src/bongocat.rs` |

> 和旧 v2 的区别：旧版 `rmk-central.uf2` 是“dongle 当 split central”，`peripheral`=左半区、`peripheral2`=右半区。
> 现在 **左半区刷 `rmk-central.uf2`**，**dongle 板刷 `rmk-dongle.uf2`**（新增），右半区刷 `rmk-peripheral.uf2`；
> `peripheral2` 镜像已取消。

## 代码结构

```
keyboard.toml            # 唯一配置：三模（[split.central]=左半区，[[split.peripheral]]=右半区，[ble] profile_name_suffix）
vial.json                # Vial 定义：customKeycodes[0..=10] = User0..=User10（见下表）
Cargo.toml               # 键盘包（central + peripheral）rmk features: ext_adv + dongle + split + async_matrix
build.rs / memory.x      # 链接脚本 + Vial 配置生成（读仓库根的 keyboard.toml / vial.json）
.cargo/config.toml       # 交叉编译目标 + KEYBOARD_TOML_PATH
Makefile.toml            # cargo make uf2：central / peripheral / dongle 三个镜像
patches/rmk-dongle-autofallback.patch   # 构建前打到 pypanyu/rmk 固定 rev 上的补丁
scripts/apply-rmk-patch.sh              # 幂等打补丁脚本（离线可用）
tools/patch_dongle_sprites.py           # PIKACHU 头像 sprite 补丁（改 dongle/src/bongocat.rs）
src/
  central.rs             # 左半区（键盘主手，#[rmk_central]）
  peripheral.rs          # 右半区（#[rmk_peripheral(id = 0)]）
dongle/                  # 独立 crate：rmk::dongle 接收器 + OLED（不能和键盘共用 package，feature 会串）
  Cargo.toml             # rmk features: dongle + split + display + ssd1306 + nrf52840_ble（不开 ext_adv）
  build.rs / memory.x
  .cargo/config.toml     # KEYBOARD_TOML_PATH = ../keyboard.toml
  src/main.rs            # USB → MPSL/SDC → storage(0xF0000) → OLED(SSD1306 128x32) + Dongle
  src/bongocat.rs        # 自定义 DisplayRenderer：5 套主题，整屏自绘
docs/dongle-themes.md    # 主题/布局/状态机细节
```

## User 键位对照（`num_ble_profiles = 3` → RMK 占用 `User0..=User8`）

| User | Vial customKeycode | 作用 |
| --- | --- | --- |
| `User0` / `1` / `2` | `Toykit 1` / `Toykit 2` / `Toykit 3` | 选 BLE 主机槽位 1/2/3（短按切换，长按 5 秒重配对；广播名就是 `Toykit 1` 等） |
| `User3` / `User4` | `Next BT` / `Prev BT` | 下一个 / 上一个 BLE 主机槽位 |
| `User5` | `Clear BT` | 清除当前 BLE 槽位绑定 |
| `User6` | `Switch Output` | USB / BLE 首选传输切换 |
| `User7` | `Clear Peer` | 清除当前 split 对端绑定 |
| `User8` | `2.4G`（DONGLE） | **SwitchToDongle**：切到 dongle 槽位；长按 5 秒清 dongle 绑定重新配对 |
| `User9` / `User10` | `Theme Next` / `Theme Prev` | dongle OLED 主题 下一套 / 上一套 |

`dongle` 槽位广播名是 `Toykit`（不带数字），3 个主机槽位才是 `Toykit 1/2/3`。
补丁会在读取 flash 里的旧键位表之后强制把第 0 层 `(3,7)` 写回 `User8`，所以以前 Vial 里把 `(3,7)`
存成 `RAlt` 的键盘升级后这颗键依然能进 dongle 模式。

## 使用方法

1. **刷写**：三块板分别双击复位进 UF2 bootloader（出现 `NRF52BOOT` 盘）：左半区拖 `rmk-central.uf2`，
   右半区拖 `rmk-peripheral.uf2`，dongle 板拖 `rmk-dongle.uf2`。
2. **蓝牙直连（双模）**：左半区不插线时就是普通无线分体键盘。电脑/手机蓝牙搜索 `Toykit 1`~`Toykit 3`，
   选一个通道短按对应的 `User0/1/2` 开始配对（或直接在 Vial 里把它们拖到顺手的位置）。右半区按键经
   split 链路汇入左半区。左半区插 USB 线时优先走 USB 有线（`User6` 可切回 BLE）。
3. **dongle 模式（2.4G）**：dongle 板插电脑 USB（电脑里会出现 `Toykit Dongle` 键盘设备）；按一下
   `User8`（右半区底行中间键 `(3,7)`），左半区切到 dongle 槽位并与 dongle 绑定（首次自动配对，之后自动回连）。
   之后所有键值经 dongle 板转发给电脑，Vial 也透传可用。长按 `User8` 5 秒 = 清 dongle 绑定、重新找新 dongle。
   > 测试 dongle 时左半区最好拔掉 USB 用电池供电（左半区插着电脑 USB 时默认走 USB 有线输出）；先插 dongle 再按 `User8`。
4. **拔掉 dongle 自动回双模**：dongle 断电后链路断开，左半区自动切回上一个 BLE 主机槽位；
   若按了 `User8` 但 30 秒内没连上 dongle，也会自动退回上一个主机槽位。
5. **开机默认**：重启后不会停在 dongle 槽位（dongle 槽位只在运行时选择），从正常主机槽位启动。

## dongle OLED（0.91 寸 SSD1306 128×32）—— 保留 v2 的全部主题

OLED 挂在 dongle 板上（I2C `TWISPI0`，`scl = P0_17`，`sda = P0_20`，地址 `0x3C`），初始化写在
`dongle/src/main.rs`（dongle 不是 `rmk_central` 宏生成的键盘，所以 `keyboard.toml` 里不再有
`[split.central.display]` 块）；渲染节奏同样是 `render_interval = 40ms` / `min_render_interval = 10ms`。

5 套主题：`BONGO` / `FOCUS` / `MODERN` / `PIKACHU` / `GAMEBOY`，用 `User9`（下一套）/ `User10`（上一套）切换，
主题写进 dongle 自己的 flash 存储区，**断电重新插数据线后恢复最后使用的主题**。详见 `docs/dongle-themes.md`。

三模架构下渲染器（`dongle/src/bongocat.rs`）读的 `RenderContext` 与旧的 split-central 版不同：

| 显示内容 | 旧 v2（dongle=central） | 三模（dongle=dongle 接收器） |
| --- | --- | --- |
| 第 1 行连接状态 | `BLE0..2` / `USB`（`ctx.connection`） | `2.4G`（已连键盘）/ `PAIR`（配对窗口）/ `WAIT`（等待中）（`ctx.dongle_state`） |
| 左手电量 `L` | `peripheral_batteries[0]`（左半区外设） | `ctx.battery`（左半区 central 经 `DongleEvent::Battery` 转发） |
| 右手电量 `R` | `peripheral_batteries[1]`（右半区外设） | `ctx.peripheral_batteries[0]`（右半区经 `DongleEvent::PeripheralBattery` 转发；dongle crate 为此开了 `split`） |
| 按键拍鼓 / 最近字母 | `ctx.key_press_latch` + `ActionEvent` | 只靠 `ActionEvent`（dongle 收不到 `KeyboardEvent`，渲染器在 `poll_events` 里按 press 事件自己开拍鼓窗口） |
| `MODERN` 的 `CONNECT...` | BLE `Advertising` | `!matches!(dongle_state, Connected)` |

因为要拿右半区电量，`dongle/` 的 rmk 开了 `split`（只影响事件类型/上下文，不改变 SDC 能力：
dongle 仍是 `support_scan + support_central`，legacy scan）。键盘主手与 dongle 两侧的 `split` cfg 必须一致，
否则 `DongleEvent` 的 postcard variant 下标会错位 —— 两边都从同一份 `keyboard.toml` 生成常量，保持一致。
唯一的代价是 `[event.action]` 需要留订阅槽（渲染器要 `ActionEvent` 打字幕/切主题）：

```toml
[event.action]
channel_size = 16
pubs = 1
subs = 2
```

## 存储区与升级注意

- 键盘主手（左半区）：`[storage] start_addr = 0x000EC000, num_sectors = 4`（`0xEC000..0xF0000`）。
  **从旧 v2 固件（默认存储地址 0x60000）升级过来时，存储区变了：需要重新配对蓝牙主机 / 重选一次 dongle 主题**
  （`(3,7)` 的 dongle 键由补丁强制写回，不受影响）。
- dongle 板：`0xF0000..0xF4000`，独立干净存储区（只存 dongle 绑定与 OLED 主题），和键盘互不干扰。
- 左右半区的 split 配对地址、BLE 地址沿用原值（左 `18:e2:21:80:c0:c7`，右 `7e:fe:73:9e:66:e3`）。

## RMK 版本与补丁

- 依赖：`pypanyu/rmk@55b3a66707f1f08eda919d11d3644daa0f774c9d`（rmk 0.9.0 线，含 dongle / ext_adv / display 等 feature；
  另有一个修复：nRF52 上 `Twim::new(...)` 参数顺序正确，详见 `固件修复说明.md`）。
- `patches/rmk-dongle-autofallback.patch`（构建前由 `scripts/apply-rmk-patch.sh` 幂等应用）：
  - 记录切到 dongle 槽位前的上一个 BLE 主机槽位；dongle 链路断开（拔线/断电）或 30 秒没连上 → 自动切回该主机槽位；
  - 重启后若存储里是 dongle 槽位，从主机槽位 0 启动；
  - dongle 链路强制 7.5 ms / latency 0 低延迟连接参数（键盘侧 + dongle 侧都改）；
  - 各 BLE 主机通道广播名后缀用空格：`Toykit 1` ~ `Toykit 3`（dongle 槽位仍为 `Toykit`）；
  - 读取存储键位表后强制第 0 层 `(3,7) = User(N+5)`（SwitchToDongle）；
  - `rmk-config` 的 `profile_name_suffix 需要 ext_adv` 校验在 `dongle` feature 下放行，
    这样 dongle 独立 crate 用同一份 `keyboard.toml` 编译常量时不必开 `ext_adv`（它只能用 legacy scan）。

## 本地编译

依赖：`rustup`（stable + `thumbv7em-none-eabihf` + `llvm-tools`）、`gcc-arm-none-eabi`、`clang` / `libclang`、
`flip-link`、`cargo-binutils`、`cargo-hex-to-uf2`（或 `cargo-make`）。

```bash
export CC_thumbv7em_none_eabihf=arm-none-eabi-gcc
export LIBCLANG_PATH=...        # libclang 所在目录（nrf-sdc-sys 的 bindgen 需要）
export RUST_MIN_STACK=67108864

bash scripts/apply-rmk-patch.sh          # 给 Cargo checkout 的 RMK 55b3a66 打补丁（幂等，已打会跳过）
cargo build --release                    # central（左半区）+ peripheral（右半区）
(cd dongle && cargo build --release)     # dongle 接收器 + OLED（独立 crate，不带 ext_adv）

# 产出 uf2 / hex（或直接 cargo make uf2）
for b in central peripheral; do
  cargo objcopy --release --target thumbv7em-none-eabihf --bin $b -- -O ihex rmk-$b.hex
  cargo hex-to-uf2 --input-path rmk-$b.hex --output-path rmk-$b.uf2 --family nrf52840
done
(cd dongle && cargo objcopy --release --target thumbv7em-none-eabihf --bin dongle -- -O ihex ../rmk-dongle.hex)
cargo hex-to-uf2 --input-path rmk-dongle.hex --output-path rmk-dongle.uf2 --family nrf52840
```

当前镜像大小（`arm-none-eabi-size`）：central text 463,816 / peripheral 283,860 / dongle 346,104。

## 历史文件

- `固件修复说明.md`：旧 v2（dongle=central）阶段的 RMK 版本与报错根因记录，仍可参考 RMK rev 的来历。
- `docs/dongle-themes.md`：OLED 主题、布局、`MODERN` 状态机、Vial 说明（已更新为三模）。