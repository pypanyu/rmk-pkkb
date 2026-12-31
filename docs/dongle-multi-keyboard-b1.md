# 方案 B-1：一个 dongle 同时连 3 把分体键盘（3 设备 / Vial 跟随最近打字 / OLED 最近打字带 KBn 角标）

确认参数：**N = 3**；**Vial = V2（自动跟随最近打字的那把）**；**OLED = 显示最近打字的那把，带 `KB1/KB2/KB3` 角标**。

> 基线：RMK rev `55b3a66`（本地 checkout）+ `patches/rmk-dongle-autofallback.patch`（571 行，含 Vial 透传修复、2.4G Clear、dongle 自动回退、配对自愈）。
> 所有 rmk 侧改动继续经 `git diff` 导出回该 patch；键盘 central 与 dongle 因 `DongleEvent` / HID 协议变更必须**同版本配套刷写**，peripheral 不需要重刷。

---

## 0. 总体效果

- dongle 同时维护 3 条到各键盘左半区（central）的 BLE 链路、3 份绑定；
- 电脑上枚举为 **3 个独立键盘 HID 接口**（KB1/KB2/KB3），三把可以同时打字，OS 自己合并按键，dongle 内**不做**按键合并；
- Vial 会话路由到"最近有按键输入的那把"键盘；OLED 同样显示最近打字的那把 + 角落 `KB1/KB2/KB3` 角标（含它的左右手电量、Layer、实时字母）。

---

## 1. dongle 多链路 + 多绑定

文件：`rmk/src/dongle/mod.rs`、`rmk/src/ble_stack/profile.rs`、`rmk/src/event/*`、`rmk/src/ble/dongle_event.rs`

| 项 | 现状 | 改为 |
|---|---|---|
| `DONGLE_CONNECTIONS_MAX` | `1` | `3`（`DONGLE_DEVICES`） |
| `DongleBleResources` | `HostResources<..., 1, 0, 1, 2>` | `HostResources<..., 3, 0, 1, 5>`（BONDS = N+1 临时换绑槽） |
| `profile_manager` | `ProfileManager<1>`，`KEYBOARD_PROFILE = 0` | `ProfileManager<3>`，槽位 `0..3`；存储键 `StorageKey::BondInfo(0..3)` 原本就按 profile 索引，无需改存储结构 |
| `ScanHandler::bonded_addr` | `Cell<Option<BdAddr>>` | `Cell<[Option<BdAddr>; 3]>`；`bonded_seen` / `bonded_asked` 改为带 slot 的事件（`Channel<_, (slot, kind), 8>` 或 `Signal<_, u8>` + bitmap） |
| `DongleCentral::run` | 单循环状态机 | 每槽一个 `run_slot(slot)` future，`join` 3 个；每槽独立 `scan→connect→secure→relay`，互不阻塞 |
| 配对窗口 | 有绑定时只开机开一次；新键盘替换旧绑定 | 有空槽时任何 `Adv::DongleSeeking` 直接进空槽；3 槽满时保留开机窗口替换（或按 dongle 启动时选择替换最久未用的槽） |
| `Peer` | `Bonded` / `New` | `Bonded(slot)` / `New(slot)`，`secure_connection` 失败时清对应 slot 的绑定 |

文件：`dongle/src/main.rs`

- `build_sdc`：`.central_count(1)` → `.central_count(3)`；`SDC_MEM_SIZE` 8192 → 按 `required_memory()` 日志实测定（预计 ~11–13KB）；必要时增大 `SDC_TX_BUFFERS/SDC_RX_BUFFERS`。
- `Dongle::new(sdc, ble_addr(), router)` 签名不变或加 `DONGLE_DEVICES` 常量；存储区 `0xF0000..0xF4000` 不变（4 页放 3 个 bond 足够）。

---

## 2. 每设备独立 HID 接口（USB 描述符 + 报告分发）

文件：`rmk/src/usb/mod.rs`、`rmk/src/state.rs`、`rmk/src/channel.rs`、`rmk/src/hid.rs`

- **描述符**：`UsbTransport` 新增 `keyboard_writers: [HidWriter<'static, D, 8>; 2]`（slot 1、2；slot 0 继续用现有 interface 0 的 `keyboard_writer`），三个接口都是 Boot Keyboard / 8 字节 / 无 report ID；interface 号、endpoint 由 embassy-usb 自动接续，composite/steno/vendor 接口保持在后面（注意 128 字节 config descriptor 缓冲 `CONFIG_DESC_SIZE` 需按 +2 个 HID 接口重算并验证不溢出）。
- **通道**：`channel.rs` 增加 `DONGLE_REPORT_CHANNELS: [ReportChannel; 3]`；`state.rs` 增加 `send_hid_report_slot(slot, report)`（dongle 专用，绕过 `active_report_channel` 的全局单通道）；`Report` 的鼠标/媒体/系统控制类仍走现有 composite writer（slot 0）。
- **写任务**：`UsbTransport::run` 里额外 spawn 2 个 writer task，各自消费 `DONGLE_REPORT_CHANNELS[1..3]` 写对应 `keyboard_writers`；slot 0 沿用现有 keyboard writer 消费路径（dongle 下通过 `DONGLE_REPORT_CHANNELS[0]` 或现有 `USB_REPORT_CHANNEL` 均可，实现时统一为 slot 通道）。
- **键盘→dongle**：`dongle/mod.rs` `run_connection` 的 `keyboard_to_host` 中 `send_hid_report(report)` → `send_hid_report_slot(slot, report)`；断开时给该 slot 补发一份全零键盘报告（防止残留按键卡住）。
- **LED 反馈**：`current_led_indicator()` 目前全局单份 → 改为按 slot 保存（`[LedIndicator; 3]`），`run_connection` 的 LED 读回路径按 slot 取。

---

## 3. 最近打字 = 活动 slot（Vial V2 + OLED 选择）

文件：`rmk/src/dongle/mod.rs`、`rmk/src/dongle/vial_router.rs`、`dongle/src/bongocat.rs`、`dongle/src/main.rs`

- dongle 内新增 `ACTIVE_SLOT: AtomicU8`（初值 0）与 `ACTIVE_SLOT_CHANGED: Signal<_, u8>`；任一 slot 收到键盘的按键通知（非零键盘报告 / 非空 Action 事件）时：`ACTIVE_SLOT.store(slot)` + signal。
- **Vial V2**：`vial_router.rs` 的 `DongleRouter` 从单 bool + 单 `to_keyboard` 通道改为 3 槽数组：
  - `link_connected: [AtomicBool; 3]`、`to_keyboard: [Channel; 3]`、`to_host: Channel`（保留）；
  - host→keyboard 方向只写给 `ACTIVE_SLOT` 对应槽；目标槽未连接时按原逻辑（Vial 修复版：等 `LINK_WAIT` 后静默丢包，**不回显 0xFF**，避免 LZMAError）；
  - 键盘→host 通知仅转发 `ACTIVE_SLOT` 槽的（其它槽的 Vial 通知丢弃）；`link_up_sig` 语义改为"活动槽就绪"。
- **DongleEvent 带 slot**：`rmk/src/ble/dongle_event.rs` 与 `event` 发布处增加 slot 字段（或新增 `DongleSlottedEvent` 包装）；dongle 收到后若 `slot != ACTIVE_SLOT` 就丢弃不 publish，等于 OLED 永远只画最近打字的那把 → `bongocat.rs` 渲染器主体不用重写，只在屏幕上加 `KB1/KB2/KB3` 角标（读 `ACTIVE_SLOT`）。
- **OLED 角标**：右上/左上角 5×7 字体画 `KB1`/`KB2`/`KB3`；切换活动 slot 时触发一次重绘（订阅 `ACTIVE_SLOT_CHANGED`）。皮卡丘主题等 5 套主题的布局、动画保持不动，角标放固定角落，不推翻原 UI。

---

## 4. 键盘 central / peripheral 侧

- central：不改行为；只随 `DongleEvent` 编码变更重编。`2.4G`（User8）/ 长按 5s / `2.4G Clear`（User11）/ 5s 定向探测自愈逻辑继续一对多兼容（每把键盘只记同一个 dongle 地址）。
- peripheral：零改动。
- `Adv::DongleSeeking` 无需带身份：dongle 按"有空槽就收、满了替换"处理即可，不需要键盘侧区分槽位。
- 注意：3 把键盘各自配对顺序——每把首次使用 `2.4G` 进入 seeking，dongle 顺次收进 KB1/KB2/KB3；新键盘按 `2.4G Clear` 只清它自己的 dongle 绑定。

---

## 5. 分阶段实施与验证

| 阶段 | 内容 | 产物 | 验收 |
|---|---|---|---|
| P1 | dongle 3 链路 + 3 绑定 + 分配槽；先只走 slot0 单 HID 接口（三把依次可切） | dongle uf2 | 3 把键盘都能各自按 2.4G 绑上，dongle 能同时保持 3 条链路（日志/OLED 可见） |
| P2 | 3 个独立键盘 HID 接口 + per-slot 报告通道 + 零报告收尾 | dongle uf2 | 电脑设备管理器出现 3 个键盘；两把/三把同时打字不丢键、不互相覆盖 |
| P3 | ACTIVE_SLOT（最近打字）；DongleEvent 带 slot；Vial 按活动槽路由；OLED 角标 KB1/2/3 | dongle uf2 + central uf2（配套） | Vial 打开的是刚打字那把的键位；OLED 切到刚打字那把并显示 KBn 角标 |

每阶段都是：改 rmk checkout → `git diff > patches/rmk-dongle-autofallback.patch` → 本地 `cargo build --release --offline`（改 rmk 后先 `cargo clean -p rmk --release --offline`，根与 dongle 两处）→ 生成 uf2 → 交付刷写 → 你确认后再进下一阶段；全部确认后统一推送 `Toykit-v2` 并发 Release。

## 6. 兼容性与风险

- **必须同版本刷写**：dongle（新）+ central（新，含 DongleEvent slot 字段）；`vial.json`/键位/主题不变，peripheral 不重刷。
- USB 描述符增加 2 个 HID 接口后，Windows 可能出现新设备提示（3 个 HID Keyboard Device 属正常）；`CONFIG_DESC_SIZE` 与 `DeviceInterfaceGUIDs` 缓冲需同步核对。
- 3 条 BLE 链路同时在线时 nRF52840 功耗/调度压力增大（dongle USB 供电无续航问题），每条链路保持 7.5ms 连接间隔，预计打字延迟无明显变化；若注意到丢包可把非活动槽连接间隔放宽到 15–30ms（后续可选优化）。
- 三把键盘都在范围内且同时按 `2.4G` 时，空槽先到先得；可在日志中打印 `slot=K, addr=...` 便于确认哪把进了哪个槽。