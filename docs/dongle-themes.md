# dongle OLED 主题（128×32，5 套，可切换）

屏：SSD1306 128×32、1 bpp，挂在 **dongle 板**上（三模架构里 OLED 由独立 crate `dongle/` 驱动，`dongle/src/main.rs` 里手写 TWISPI0 / P0_17 / P0_20 初始化）。所有主题都在 `dongle/src/bongocat.rs` 里手工像素绘制，
不依赖上游 widget —— 上游 `DisplayState` 只有一个 `battery` 槽，做不到左右手同时显示。

## 五套主题

| # | 主题 | 第一行 / 状态行 | 主体 | 适合 |
| --- | --- | --- | --- | --- |
| 1 | `BONGO` | `2.4G A`（dongle 链路状态 + 最近字符） | `L:87% R:92%` / `LAYER 1` + 右侧 bongo 猫（50×26） | 默认，信息和猫都有 |
| 2 | `FOCUS` | `2.4G` + 右上 `L87 R92` | 中间一个大字符 + 底部居中 `LAYER 1` | 打字时只看刚敲的字 |
| 3 | `MODERN` | `[==] L96 (LAYER 1) R93 [==]` + 通栏横线 | 两倍大字回显 `Qwerty_`，带闪烁光标 | 仪表盘风格，字最大 |
| 4 | `PIKACHU` | `L 88%` + 电池图标 / `LAYER 0` / `R 92%` + 电池图标（x=37 起） | 左侧皮卡丘头（32×27，x=0）；右侧 44×32 区（x=89..127）为实时字母区：最近 6 个按键字母用 5×7 字体 ×2 放大（10×14 字形、12px 步进），每行 3 个、共 2 行（y=1 / y=17），满了上滚；常亮 2×14 光标；纯静态，按键不切屏 | 萌系，带实时字母 |
| 5 | `GAMEBOY` | `L 80%` + 电池图标 / `LVL 0` / `BASE`，右侧 `R 98%` + `A B` + 信号条 | 十字键（15×15）+ 三颗心 + 底部砖块 + 掌机（20×28）；按键切换成 `+1 COIN` / `WPM 125` / `+100 XP` + 经验条 | 复古掌机 |

## 切换

`keyboard.toml` 的 Base 层第 4 行已经挂好：

```
LCtrl _ LShift Space User10 User9 LT(2,Space) User8 RAlt Delete
                          ↑上一套   ↑下一套          ↑SwitchToDongle
```

（相比旧 v2：`(3,7)` 改成 `User8` = SwitchToDongle，原来的 `RAlt` 挪到 `(3,8)`；主题键不动。）

- `User9` 下一套、`User10` 上一套，`rem_euclid` 循环（`GAMEBOY` → 下一套回 `BONGO`）。
- 键位落在 `3,4` / `3,5`（空格左右两侧）。第 4 行物理键只有 8 个：layout 里 `3,1`、`3,8`
  是 `{'x':1}` / `{'x':2}` 占位，壳子上没有这两个键 —— 早期版本把 `User9` / `User10`
  放在这两个幽灵位上，所以按不到、Vial 里也看不到。
- Vial 的 **User** 面板现在含 `Theme Next` / `Theme Prev`（`customKeycodes` 第 9、10 项 =
  `QK_KB_9` / `QK_KB_10`），可直接拖到任意键。三模架构里左半区就是键盘本体（4×5 矩阵），
  Matrix Tester 在 USB 有线 / BLE 直连 / dongle 转发三种模式下都能用。
- 切换时整屏显示 1.2 s 横幅：`THEME` / `BONGO|FOCUS|MODERN|PIKACHU|GAMEBOY`。
- 主题掉电保存：切换当帧调用 `rmk::storage::store_user_data(THEME_SLOT, &[theme_idx])`
  （槽位 0，1 字节）。三模架构里 dongle 板有自己的干净存储区 `0xF0000..0xF4000`（`[storage]` 是键盘主手的
  `0xEC000..0xF0000`），dongle 用 `new_storage_without_keymap` 建存储任务，user-data 槽位照常可用），
  开机第一帧用 `rmk::storage::read_user_data(THEME_SLOT)` 读回并校验序号后直接显示；
  读回带 200 ms 超时（存储任务未就绪时回退默认 `BONGO`，不卡屏）。用户手动切换优先于读回值。
  dongle 断电重新插数据线后恢复到最后一次使用的主题。

为什么用 `User9` / `User10`：三模 RMK（`num_ble_profiles = 3`）占用 `User0..=User8`：
`User0~2` = BLE 主机槽位 1~3，`User3/4` = 下/上一个槽位，`User5` = 清配对，`User6` = USB↔BLE 切换，
`User7` = 清 peer，`User8` = SwitchToDongle（= User(N+5)）。未注册 handler 的 `User` id 是静默 no-op，
也不发 HID 到电脑，所以这两个 id 既不撞功能也不会打出字符。toml 里写 `User9` 即可
（`rmk-macro` 的 `lower.starts_with("user")` 分支同时认 `User9` 和 `User(9)`）。

## `MODERN` 的状态机

`y=10` 是通栏分隔线，`y=13..27` 是主体。主体优先级从高到低：

| 条件 | 显示 | 常量 |
| --- | --- | --- |
| dongle 未连上键盘（`dongle_state` 不是 `Connected`：`Searching`/`PAIR`） | `CONNECT` + 1~3 个循环点（400 ms/档） | — |
| 任一半 ≤ 20 % | 警告三角（11×10）+ `LOW POWER` | `LOW_BATTERY_PCT` |
| 8 s 无输入 | 爱心 + 16×12 猫脸 + 爱心 | `IDLE_CAT_MS` |
| 其他 | 最近 9 个字符 ×2 放大 + 500 ms 闪烁光标 | `TYPED_CAP` / `CURSOR_BLINK_MS` |

状态行电量数字不带 `%`（`L96` / `R93`）：128 px 内 `L100%` + 居中胶囊 + `R100%` +
两个电池图标放不下。数值仍是百分比，电池图标左侧填充同步表达高低。

## 加 / 改主题

1. `enum Theme` 加一个成员，`THEMES` 数组加进去，`name()` 返回横幅用的名字。
2. 写 `draw_xxx(canvas, ctx, typed, now_ms, idle)`，在 `render()` 的 `match theme` 里挂上。
3. 想换切换键：改 `keyboard.toml` 里的 `User9` / `User10`。

现成的小工具（都在 `dongle/src/bongocat.rs`）：

| 函数 | 用途 |
| --- | --- |
| `draw_text` / `draw_centered` / `draw_right` | 5×7 文字，左/居中/右对齐 |
| `draw_big` / `big_width` | 两倍大字（`Zoom` 把 5×7 放大成 10×14，字宽 12） |
| `draw_battery_icon` | 横向电池图标 8×6 + 正极帽，按百分比填充 |
| `draw_capsule` | 圆角胶囊框（宽 = 文字宽 + 12，高 9） |
| `draw_frame` / `draw_hbar` / `draw_vbar` | 空心框 / 横向条 / 竖直柱 |
| `draw_warn` / `draw_sprite` | 警告三角 / ASCII art（`#` = 亮） |
| `push_battery_str` / `push_battery_short` | `87%` / `87` |

## 尺寸与内存

`SCREEN_W=128`、`SCREEN_H=32`、`FB_BYTES=512`（页式 1 bpp framebuffer，SSD1306 原生布局）。
改成 128×64 的屏需要同时改这三处，并把三行 y 从 `0 / 10 / 21` 放大。

编译体积（`arm-none-eabi-size`，三模架构下 OLED 在 dongle 固件里）：

| 镜像 | text | data | bss |
| --- | --- | --- | --- |
| `rmk-dongle.uf2`（dongle crate + 五主题 OLED） | 346,104 | 796 | 49,160 |
| `rmk-central.uf2`（左半区键盘主手，无 OLED） | 463,816 | 836 | 59,944 |
| `rmk-peripheral.uf2`（右半区） | 283,860 | 460 | 27,264 |
