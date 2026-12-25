# Toykit v2 — BLE split keyboard + USB dongle with bongocat OLED

在原有 RMK 分体键盘基础上增加了一个 **USB dongle（加密狗）**：

- **dongle（central）**：插在电脑 USB 上，通过 BLE 连接左右两个半体，并在一块
  小 OLED 上显示：BLE 通道 + 最近按键的字母 + 左右手各自电量 + 当前层级，右侧一只
  **bongo 猫**（打字时拍鼓）。dongle 本身没有物理按键，所有按键都来自两个半体。
  屏上内置 5 套主题（`BONGO` / `FOCUS` / `MODERN` / `PIKACHU` / `GAMEBOY`），可用键盘上的
  `User9` / `User10` 键一键循环切换，见下文「dongle 主题」。
- **left half（peripheral 0，col_offset 0）**：原来的 central 半体。
- **right half（peripheral 1，col_offset 5）**：原来的 peripheral 半体。

整块键盘仍是 `4 行 × 10 列`，keymap 与原工程完全一致。

## 代码结构（遵循 RMK 的 split dongle 示例）

```
keyboard.toml            # 配置：split.central= dongle + [split.central.display]
vial.json                # 原样保留（Vial 配置）
Cargo.toml               # rmk 依赖开启 display + ssd1306，并导出本 crate 的 renderer
build.rs / memory.x      # 链接脚本 + Vial 配置生成
.cargo/config.toml       # 交叉编译目标 + KEYBOARD_TOML_PATH
Makefile.toml            # 生成 .uf2 / .hex
rust-toolchain.toml      # channel = stable（当前 CI/本地均为 1.100.1）
src/
  lib.rs                 # 导出 BongoCatRenderer
  bongocat.rs            # 自定义 DisplayRenderer：整屏自绘（文字三行 + bongo 猫）
  central.rs             # dongle 入口（#[rmk_central]，配置全部来自 keyboard.toml）
  peripheral.rs          # 左半体（#[rmk_peripheral(id = 0)]）
  peripheral2.rs         # 右半体（#[rmk_peripheral(id = 1)]）
```

核心是 `keyboard.toml` 里的这一段（dongle 的小屏 + bongocat）：

```toml
[split.central.display]
driver = "ssd1306"
size = "128x32"
rotation = 0
renderer = "toykit_dongle::BongoCatRenderer"
render_interval = 40
min_render_interval = 10
[split.central.display.protocol.i2c]
instance = "TWISPI0"
scl = "P0_17"
sda = "P0_20"
```

`renderer` 指向 `src/bongocat.rs` 里实现的 `BongoCatRenderer`
（`impl DisplayRenderer<BinaryColor>`）。整屏由它自己画，布局：

```
BLE0 A        +-----------+
L:87% R:92%   |  bongo    |
LAYER 1       |   cat     |
              +-----------+
```

| 行 | 内容 | 数据来源 |
| --- | --- | --- |
| 1 | `BLE0`…`BLE2`（BLE 不活跃时 `USB`）+ 最近按键字符（1.5 s 后消失） | `ctx.connection.selected` + `ActionEvent` |
| 2 | 左手 `L` / 右手 `R` 电量，无数据时 `--` | `ctx.peripheral_batteries[0]` / `[1]` |
| 3 | 当前层级 | `ctx.layer` |
| 右 | bongo 猫，按一下拍一轮，空闲呼吸 | `dongle-display` 的 `BongoAnimation` |

两个实现细节：

- **实时字符**要 `ActionEvent`，而 RMK 只有在有人订阅时才编译这条通道，所以
  `keyboard.toml` 里必须留槽：

  ```toml
  [event.action]
  channel_size = 16
  pubs = 1
  subs = 2
  ```

- **左右电量**分别读 `peripheral_batteries[0]` / `[1]`（上游的 single-battery widget
  只有一个槽，后写的会覆盖前面的，所以不能直接用）。

动画速度：改 `src/bongocat.rs` 顶部的常量。`ANIM_TIME_SCALE`（整体快慢，默认 1）、
`PUNCH_MS`（按一下拍多久，默认 280 ms）、`CHAR_HOLD_MS`（字母停留多久，默认 1500 ms）；
整屏刷新节奏由 `keyboard.toml` 的 `render_interval` / `min_render_interval` 控制。

## dongle 主题：5 套，一键切换

屏上不止一种脸，`src/bongocat.rs` 里内置 5 套布局，按键盘上的键就能换：

| # | 主题 | 布局 | 适合 |
| --- | --- | --- | --- |
| 1 | `BONGO` | `BLE0 A` / `L:87% R:92%` / `LAYER 1` + 右侧 bongo 猫 | 默认，信息最全 + 猫 |
| 2 | `FOCUS` | 顶行 `BLE0` + 右上 `L87 R92`，中间一个大字符，底部居中 `LAYER 1` | 打字时只看刚敲的字 |
| 3 | `MODERN` | 状态行 `[==] L96 (LAYER 1) R93 [==]` + 分隔线 + 两倍大字 `Qwerty_` | 仪表盘风格，字号最大 |
| 4 | `PIKACHU` | 皮卡丘头 + `L 88%` / `LAYER 0` / `R 92%` 状态列，右侧 44×32 区实时显示最近敲的 6 个字母（2 倍大字，每行 3 个 × 2 行，常亮光标）；纯静态、按键不切屏 | 萌系，带实时字母 |
| 5 | `GAMEBOY` | 十字键 + 心形 + 砖块 + 掌机 + `LVL 0` / `BASE`；按键变 `+1 COIN` / `WPM` / `+100 XP` | 复古掌机 |

切换键（已写进 `keyboard.toml` 的 Base 层第 4 行，落在真实的拇指键上）：

```
LCtrl _ LShift Space User10 User9 LT(2,Space) RAlt _ Delete
                          ↑上一套   ↑下一套
```

- `User9` = 下一套，`User10` = 上一套，循环切换（`GAMEBOY` → 下一套回到 `BONGO`）。
- 物理位置：第 4 行只有 8 个真实按键（`vial.json` 的 layout 用 `{'x':1}` / `{'x':2}`
  跳过了 `3,1`、`3,8`，那两个位置壳子上没有键）。主题键用空格左右两侧的 `3,4` / `3,5`。
- Vial 的 **User** 面板里已经多了 `Theme Next` / `Theme Prev` 两项，想换位置直接拖到任意键即可
  （`vial.json` 的 `customKeycodes` 追加了第 9、10 项，对应 `QK_KB_9` / `QK_KB_10`）。
- 切换瞬间整屏显示 1.2 s 横幅 `THEME` / `BONGO|FOCUS|MODERN|PIKACHU|GAMEBOY`。
- 为什么是 9 / 10：dongle 版 RMK 自己占用了 `User0..=User8`（选 BLE 通道、
  上一个/下一个通道、清配对、USB↔BLE、清 peer、dongle profile），
  没注册 handler 的 `User` id 是静默 no-op，所以 9 / 10 不冲突也不会发到电脑上。
- 换键位只改 `keyboard.toml` 里那两个 token；改配色/布局只改 `src/bongocat.rs`
  的 `draw_bongo` / `draw_focus` / `draw_modern` / `draw_pikachu` / `draw_gameboy`，
  想加减主题就改 `enum Theme` + `THEMES` + `name()` + 对应的绘制函数。
- 主题掉电保存：每次切换立即写入 RMK 的板级用户数据槽（`rmk::storage::store_user_data`，
  槽位 `THEME_SLOT = 0`，1 字节存主题序号），开机第一帧读回，所以拔掉数据线再插上会
  直接显示上次用的主题（新刷机 / 从未切过主题时仍是默认 `BONGO`）。

### `MODERN` 的四种状态

第二行（分隔线以下）是状态机，优先级从高到低：

| 条件 | 显示 |
| --- | --- |
| BLE 在广播（未连上） | `CONNECT` + 1~3 个循环点 |
| 任一半电量 ≤ 20 % | 警告三角 + `LOW POWER` |
| 8 s 内没有按键 | 爱心 + 猫脸 + 爱心 |
| 其他 | 最近敲的字母，两倍放大，末尾 6×2 闪烁光标 |

几个实现取舍：

- 状态行电量用 `L96` / `R93` 不带 `%`：128 px 里 `L100%` + 居中胶囊 + `R100%` +
  两个电池图标放不下。百分比数值本身还在，电池图标左侧填充同步显示电量高低。
- 大字是**同一套 5×7 字模放大 2 倍**画的（`Zoom` 包装 `Canvas` 逐像素放大），
  不是第二套字模表；代价是 `FONT_5X7` 内部会把字符转成大写，所以大字区只显示大写。
- 电量低于 20 % 时不换主题也能看到 `LOW POWER`，不用盯着数字看。

## 你需要确认/修改的地方

1. **OLED 的 I2C 引脚**：当前是 `TWISPI0`、`P0_17`(SCL)/`P0_20`(SDA)。
   这两行是唯一事实源——`#[rmk_central]` 直接按它生成 `Twim::new(TWISPI0, scl, sda, ...)`，
   改引脚只改这里，不用动源码。屏幕分辨率就是 `128x32`（4 页、32 px 高），
   `src/bongocat.rs` 的 `SCREEN_H = 32`、`FB_BYTES = 512`、三行文字 y = `0 / 10 / 21`
   与它一一对应；换成 128×64 的屏才需要同时改这两处。
2. **dongle 无键矩阵**：central 设成 `rows = 0, cols = 0` + 空
   `direct_pin` 矩阵。如果某个 RMK 版本不允许 0×0 central 矩阵，
   把它改成 `1×1` 的 `direct_pin` 哑矩阵，用一个 dongle 上空闲的 GPIO 即可
   （不影响功能，只是多一个虚拟键）。
3. **两个半体的 `ble_addr`** 已保留原值，便于它们与 dongle 配对。
   dongle（central）的地址由 RMK 自动生成，两个半体会自动连上它。
4. **动画用哪套 sprite**：`Cargo.toml` 里 `dongle-display` 的 feature，
   `bongo-cat`（当前）或 `street-fighter`，两者互斥。
5. **RMK 版本**：`Cargo.toml` 锁定到
   `pypanyu/rmk@55b3a66707f1f08eda919d11d3644daa0f774c9d`——它是上游
   `rmk-rs/rmk@64b308ee`（rmk 0.9.0）加一个修复：nRF52 上 `#[rmk_central]`
   生成的 `Twim::new(...)` 参数顺序正确了（上游那版与 embassy-nrf 0.11 不兼容）。
   上游修好后把 rev 换回 `rmk-rs/rmk` 即可，`src/central.rs` 不用动。
   详细说明见 `固件修复说明.md`。

## 构建与烧录

需要：Rust + `rustup target add thumbv7em-none-eabihf`、`cargo install flip-link cargo-make cargo-binutils cargo-hex-to-uf2`，
以及 nRF52840 的 S140 softdevice。

```shell
# 三个固件
cargo build --release --bin central       # dongle
cargo build --release --bin peripheral    # 左半体
cargo build --release --bin peripheral2   # 右半体

# 生成 .uf2（nice!nano 等带 Adafruit bootloader 的板子）
cargo make uf2 --release
```

- **dongle**：用调试器 `cargo run --release --bin central`，或拖 `.uf2` 进 bootloader 盘。
- **左/右半体**：分别烧 `peripheral` / `peripheral2`。
- RMK 在插 USB 时自动切到 USB 模式；烧录完记得拔掉 USB 线再上电，
  让 dongle 与两个半体通过 BLE 自动配对。

## 工作原理小结

RMK 的 `#[rmk_central]` / `#[rmk_peripheral(id=N)]` 宏会读取
`keyboard.toml` 自动生成键盘 + BLE + USB + 显示逻辑。显示部分由
`DisplayProcessor` 订阅键盘事件，每当有变化（或到达 `render_interval`）就调用
`BongoCatRenderer::render`，把当前 `RenderContext` 画到 OLED 上——所以我们只
要实现一个 `render` 方法就能让小屏显示会随打字敲鼓的 bongocat。
