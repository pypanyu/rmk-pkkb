# dongle OLED 主题（4 套）+ 键位一键切换

适用分支：`Toykit-v2`。实现位置：`src/bongocat.rs`；【唯一配置项：`keyboard.toml` 里那两个 `User` token】。

## 1. 四套主题

面板是 **128×32** SSD1306（只有 32 px 高，三行文字固定 y = `0 / 10 / 21`）。

| # | 主题 | 屏上内容 |
| --- | --- | --- |
| 1 | `BONGO`（默认） | `BLE0 A` / `L:87% R:92%` / `LAYER 1`，右侧 bongo 猫（打字拍鼓） |
| 2 | `COMPACT` | 同样三行文字，右侧两根竖直电量柱（`x=104` / `x=117`，9×28，自底向上填充） |
| 3 | `BARS` | 顶行通道+字母；两条横向电量条 `(2,9,60,5)` / `(66,9,60,5)`；条下 `L 87%` / `R 92%`；底部 `LAYER n` |
| 4 | `FOCUS` | 左上 `BLE0`、右上右对齐 `L87 R92`、中间单个大字符（居中 y=12）、底部居中 `LAYER n` |

三行数据的来源在所有主题里一致：通道 = `ctx.connection.selected`；实时字符 = `ActionEvent`
（`CHAR_HOLD_MS = 1500` 后消失）；左右电量 = `ctx.peripheral_batteries[0]` / `[1]`（各自独立，
上游的 single-battery widget 只有一个槽，后写覆盖前写，所以没用它）；层级 = `ctx.layer`。

## 2. 一键切换

`keyboard.toml` Base 层第 4 行：

```
LCtrl User10 LShift Space _ _ LT(2,Space) RAlt User9 Delete
        ↑ 上一个主题                                   ↑ 下一个主题
```

- `User9` = 下一套，`User10` = 上一套，首尾循环（`FOCUS` → 下一套回到 `BONGO`）。
- 只认 `keyboard_event.pressed`，一次敲击只切一次。
- 切换瞬间整屏显示 1.2 s 横幅：第一行 `THEME`，第二行主题名。
- 为什么用 9 / 10：dongle 版 RMK 在 `user_action.rs` 里已占用 `User0..=User8`
  （`0..=NUM_BLE_PROFILES-1` 选通道、`+0` 下一个、`+1` 上一个、`+2` 清配对、
  `+3` 切 USB/BLE、`+4` 清 peer、`+5` dongle profile）。没注册 handler 的 `User` id
  是静默 no-op，且不会发 HID 到电脑，所以电脑上不会多出一个字符。
- toml 里写 `User9` 就够：`rmk-macro` 的 `action_parser.rs` 对 `lower.starts_with("user")`
  同时接受 `User9` 与 `User(9)`，不需要改 fork 的 pest 文法。

## 3. 实现要点

- `enum Theme { Bongo, Compact, Bars, Focus }` + `const THEMES: [Theme; 4]`；
  `BongoCatRenderer` 新增 `theme_idx: usize`、`theme_hint_until_ms: u64`。
- `poll_events()` 把 `ActionEvent` 一次排空：`User9` → `steps += 1`，`User10` → `steps -= 1`，
  其余 Action 取字符。**【坑】`sub` 持有 `&mut self.action_sub`，循环体内调 `&mut self`
  会报 `E0499`，所以先把 `steps` 收进局部变量，循环外再 `step_theme()`。**
- `step_theme()` 用 `rem_euclid` 循环，并设 `theme_hint_until_ms = now + THEME_HINT_MS(1200)`。
- 新增绘制小工具：`draw_vbar` / `draw_hbar` / `draw_frame` / `draw_centered` / `draw_right` /
  `battery_level` / `push_battery_str`（带 `%`）/ `push_battery_short`（不带 `%`）。
- 主题只存 RAM，断电复位回 `BONGO`（不写 flash，避免反复擦写）。

## 4. 加 / 删主题

1. `enum Theme` 加一个成员；
2. `THEMES` 数组加一项；
3. `name()` 加一行（横幅文字）；
4. 写一个新的 `draw_xxx`，并在 `render()` 的 `match theme` 里接上。

切换键不用动：`User9` / `User10` 走 `rem_euclid`，按 `THEMES.len()` 自动循环。

## 5. 验证

- 本地：`cargo build --release` → `central` text **458,348** / data **844** / bss **67,408**
  （比单主题版多约 1.7 KB，全是 4 套绘制代码）。
- CI：`Build RMK firmware` **#453 SUCCESS**（commit `08849d6`），
  自动发 Release **`fw-20261223-073415`**（central uf2 897 KB，
  sha256 `4c334d317b756726ad0b6162d07ab34ed3e55a955ed1f8e5d04ac1a3112d8570`）。
- 屏上不显示实时字母 / 切主题无效：先查 `keyboard.toml` 的 `[event.action] subs` 是否 ≥ 1
  （= 0 时 RMK 把 ActionEvent 的发布整段优化掉，实时字母与 `User9`/`User10` 一起失效）。
