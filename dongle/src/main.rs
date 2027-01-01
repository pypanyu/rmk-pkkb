//! Toykit v2 三模 dongle 接收器固件（刷在插电脑 USB 的 nRF52840 dongle 板上）。
//!
//! 角色与 RMK 官方 `examples/use_rust/nrf_dongle/dongle` 相同：
//!   * 对键盘（左半区 central）是 BLE central：扫描并绑定键盘主手的 dongle 槽位；
//!   * 对主机是 USB HID + Vial 透传：把收到的 HID 报告与 Vial 报文原样转发。
//! 只保存一个绑定；键盘按 SwitchToDongle（User8，位于 (3,7)）切到 dongle 槽位后与它配对，
//! 长按 User8 5 秒 = 清绑定重新配对。
//!
//! 和上游三模分支的 dongle 固件相比，这里多了一块 dongle 板载 OLED：
//!   * 0.91 寸 SSD1306 128x32，I2C TWISPI0（scl = P0_17, sda = P0_20, 地址 0x3C）；
//!   * 渲染器是 `bongocat::BongoCatRenderer`（7 套主题 BONGO / FOCUS / MODERN / PIKACHU / VINYL / ORB / DUO，
//!     保留 BongoCat 动画、实时按键字母、左右手电量与主题掉电保存）；
//!   * 事件链路：键盘主手把 Action / Modifier / Layer / Battery / PeripheralBattery 等事件经
//!     DongleEvent 转发到 dongle，dongle 侧 publish_event 重新发布，DisplayProcessor 与渲染器
//!     订阅的就是这些本地事件（dongle 上没有 KeyboardEvent，按键反馈由渲染器自己订阅 ActionEvent）。
//!
//! 启动顺序（沿用上游 v5）：**先启动 USB 枚举，再初始化 MPSL/SDC/存储/OLED**。
//! 本 crate 不开 `ext_adv` / `async_matrix`（见 Cargo.toml 注释），RMK 的扫描/连接走传统 legacy 接口，
//! 和这里的 SDC 能力（support_scan + support_central）一致。
//! 为了把右半区电量转发过来并出现在 RenderContext::peripheral_batteries 里，dongle crate 开了 `split`
//! （只影响事件/上下文类型；SDC 能力不变）。

#![no_std]
#![no_main]

mod bongocat;

use bongocat::BongoCatRenderer;
use defmt::{error, info};
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_nrf::mode::Async;
use embassy_nrf::peripherals::{RNG, TWISPI0, USBD};
use embassy_nrf::usb::vbus_detect::SoftwareVbusDetect;
use embassy_nrf::usb::Driver;
use embassy_nrf::{bind_interrupts, pac, rng, twim, usb};
use embassy_time::Duration;
use nrf_mpsl::Flash;
use nrf_sdc::mpsl::MultiprotocolServiceLayer;
use nrf_sdc::{self as sdc, mpsl};
use panic_probe as _;
use rmk::ble::SDC_PACKET_SIZE;
use rmk::config::{DeviceConfig, StorageConfig};
use rmk::core_traits::Runnable;
use rmk::display::DisplayProcessor;
use rmk::dongle::{Dongle, DongleRouter};
use rmk::run_all;
use rmk::storage::new_storage_without_keymap;
use rmk::usb::UsbTransport;
use static_cell::StaticCell;

type DongleUsbDriver = Driver<'static, &'static SoftwareVbusDetect>;

bind_interrupts!(struct Irqs {
    USBD => usb::InterruptHandler<USBD>;
    TWISPI0 => twim::InterruptHandler<TWISPI0>;
    RNG => rng::InterruptHandler<RNG>;
    EGU0_SWI0 => nrf_sdc::mpsl::LowPrioInterruptHandler;
    CLOCK_POWER => nrf_sdc::mpsl::ClockInterruptHandler;
    RADIO => nrf_sdc::mpsl::HighPrioInterruptHandler;
    TIMER0 => nrf_sdc::mpsl::HighPrioInterruptHandler;
    RTC0 => nrf_sdc::mpsl::HighPrioInterruptHandler;
});

/// dongle OLED 的 I2C 地址（0.91 寸 SSD1306 模块默认 0x3C）。
const OLED_I2C_ADDR: u8 = 0x3C;

#[embassy_executor::task]
async fn mpsl_task(mpsl: &'static MultiprotocolServiceLayer<'static>) -> ! {
    mpsl.run().await
}

/// USB 任务独立于 BLE 启动：一旦 spawn，即使后面 MPSL/SDC 初始化很慢或失败，
/// "Toykit Dongle" 也会先出现在电脑上。
#[embassy_executor::task]
async fn usb_task(mut transport: UsbTransport<'static, DongleUsbDriver, DongleRouter>) -> ! {
    info!("USB task started");
    transport.run().await
}

/// SDC 内存池给足余量：nrf-sdc 的 `build()` 在 N < required_memory() 时会返回 EINVAL，
/// 之前按 RMK 的公式算出来只有 3704 字节，偏小会让整个 BLE 初始化静默失败
/// （USB 正常枚举但永远不扫描/连接）。B-1 多设备：3 条同时链路，给 24KB，并在日志里打印实际需求。
const SDC_MEM_SIZE: usize = 24576;

/// B-1 多设备：3 条 BLE 链路同时在线，每链路 2 个 TX/RX 缓冲有余量（原单链路 3/3）。
const DONGLE_SDC_TX_BUFFERS: u8 = 6;
const DONGLE_SDC_RX_BUFFERS: u8 = 6;

/// Central-only（扫描 + 发起连接）的 SoftDevice Controller 配置：dongle 只找键盘，不广播。
fn build_sdc<'d, const N: usize>(
    p: nrf_sdc::Peripherals<'d>,
    rng: &'d mut rng::Rng<Async>,
    mpsl: &'d MultiprotocolServiceLayer,
    mem: &'d mut sdc::Mem<N>,
) -> Result<nrf_sdc::SoftdeviceController<'d>, nrf_sdc::Error> {
    let builder = sdc::Builder::new()?
        .support_scan()
        .support_central()
        .support_dle_central()
        .support_phy_update_central()
        .support_le_2m_phy()
        // B-1 多设备：同时最多 3 把键盘（3 条链路）。
        .central_count(3)?
        .buffer_cfg(
            SDC_PACKET_SIZE as u16,
            SDC_PACKET_SIZE as u16,
            DONGLE_SDC_TX_BUFFERS,
            DONGLE_SDC_RX_BUFFERS,
        )?;
    match builder.required_memory() {
        Ok(required) => info!("SDC memory required {} bytes, allocated {}", required, N),
        Err(e) => error!("SDC required_memory() error: {:?}", e),
    }
    builder.build(p, rng, mpsl, mem)
}

/// 与 nRF52840 BLE 键盘相同的静态随机地址：FICR deviceid 高 16 位或上 0xC000。
fn ble_addr() -> [u8; 6] {
    let ficr = pac::FICR;
    let high = u64::from(ficr.deviceid(1).read());
    let addr = high << 32 | u64::from(ficr.deviceid(0).read());
    let addr = addr | 0x0000_c000_0000_0000;
    let bytes = addr.to_le_bytes();
    [bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5]]
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    info!("RMK Toykit v2 tri-mode dongle on nRF52840 (USB first, OLED on)");

    // 与键盘固件相同的 nRF52840 时钟/USB 供电配置。
    let mut nrf_config = embassy_nrf::config::Config::default();
    nrf_config.dcdc.reg0_voltage = Some(embassy_nrf::config::Reg0Voltage::_3V3);
    nrf_config.dcdc.reg0 = true;
    nrf_config.dcdc.reg1 = true;
    let p = embassy_nrf::init(nrf_config);

    // ---------- 1. 最先启动 USB：不依赖 MPSL/SDC/存储 ----------
    // dongle 是总线供电设备，VBUS 必然存在；用 SoftwareVbusDetect 直接视为“已上电、电源就绪”，
    // 避免某些板子的 POWER/USBREGSTATUS.VBUSDETECT 检测异常导致 USB 一直不拉取 pull-up、电脑完全看不到设备。
    static VBUS: StaticCell<SoftwareVbusDetect> = StaticCell::new();
    let vbus = &*VBUS.init(SoftwareVbusDetect::new(true, true));
    let driver = Driver::new(p.USBD, Irqs, vbus);

    let device_config = DeviceConfig {
        vid: 0x4c4b,
        pid: 0x4644,
        manufacturer: "rmk",
        product_name: "Toykit Dongle",
        ..DeviceConfig::default()
    };

    // BLE 链路与 USB 主机会话共用同一个 router：dongle 收到的键盘报告经 USB 发给主机。
    static ROUTER: StaticCell<DongleRouter> = StaticCell::new();
    let router: &'static DongleRouter = ROUTER.init(DongleRouter::new());

    let usb_transport = UsbTransport::new(driver, device_config).with_dongle_router(router);
    spawner.spawn(usb_task(usb_transport).unwrap());
    // 让 executor 先 poll 一次 USB 任务（Driver::enable + 拉高 USB pull-up），
    // 避免后面的 Flash 擦写/时钟初始化把 USB 枚举卡在启动阶段。
    embassy_time::Timer::after_millis(20).await;

    // ---------- 2. MPSL / SDC ----------
    let mpsl_p = mpsl::Peripherals::new(p.RTC0, p.TIMER0, p.TEMP, p.PPI_CH19, p.PPI_CH30, p.PPI_CH31);
    let lfclk_cfg = mpsl::raw::mpsl_clock_lfclk_cfg_t {
        source: mpsl::raw::MPSL_CLOCK_LF_SRC_RC as u8,
        rc_ctiv: mpsl::raw::MPSL_RECOMMENDED_RC_CTIV as u8,
        rc_temp_ctiv: mpsl::raw::MPSL_RECOMMENDED_RC_TEMP_CTIV as u8,
        accuracy_ppm: 500,
        skip_wait_lfclk_started: mpsl::raw::MPSL_DEFAULT_SKIP_WAIT_LFCLK_STARTED != 0,
    };
    static MPSL: StaticCell<MultiprotocolServiceLayer> = StaticCell::new();
    static SESSION_MEM: StaticCell<mpsl::SessionMem<1>> = StaticCell::new();
    let mpsl = match mpsl::MultiprotocolServiceLayer::with_timeslots(
        mpsl_p,
        Irqs,
        lfclk_cfg,
        SESSION_MEM.init(mpsl::SessionMem::new()),
    ) {
        Ok(mpsl) => MPSL.init(mpsl),
        Err(e) => {
            error!("MPSL init failed: {:?}; USB stays alive, BLE disabled", e);
            // USB 任务已经在跑；保持主任务常驻，别让 CPU 挂死或复位。
            core::future::pending::<()>().await;
            unreachable!()
        }
    };
    spawner.spawn(mpsl_task(&*mpsl).unwrap());
    info!("MPSL started");

    let sdc_p = sdc::Peripherals::new(
        p.PPI_CH17, p.PPI_CH18, p.PPI_CH20, p.PPI_CH21, p.PPI_CH22, p.PPI_CH23, p.PPI_CH24, p.PPI_CH25, p.PPI_CH26,
        p.PPI_CH27, p.PPI_CH28, p.PPI_CH29,
    );
    let mut rng = rng::Rng::new(p.RNG, Irqs);
    let mut sdc_mem = sdc::Mem::<SDC_MEM_SIZE>::new();
    let sdc = match build_sdc(sdc_p, &mut rng, mpsl, &mut sdc_mem) {
        Ok(sdc) => sdc,
        Err(e) => {
            error!("SDC init failed: {:?}; USB stays alive, BLE disabled", e);
            core::future::pending::<()>().await;
            unreachable!()
        }
    };
    info!("SDC built (central only)");

    // ---------- 3. 存储：0xF0000..0xF4000，独立于键盘存储区 ----------
    let storage_config = StorageConfig {
        start_addr: 0x000F0000,
        num_sectors: 4,
        ..Default::default()
    };

    let flash = Flash::take(mpsl, p.NVMC);
    let mut storage = new_storage_without_keymap(flash, storage_config).await;
    info!("Storage initialized");

    // ---------- 4. dongle OLED（SSD1306 128x32 on TWISPI0）+ 主题渲染器 ----------
    // 与旧 v2 的 `[split.central.display]` 同一套硬件：scl = P0_17, sda = P0_20, 128x32, Rotate0；
    // 这里手写初始化（dongle 不是 rmk_central 宏生成的键盘，keyboard.toml 的 display 块不再生效）。
    static DISPLAY_I2C_BUF: StaticCell<[u8; 256]> = StaticCell::new();
    let display_i2c_buf = DISPLAY_I2C_BUF.init([0u8; 256]);
    let display_i2c = twim::Twim::new(p.TWISPI0, p.P0_17, p.P0_20, Irqs, display_i2c_buf, twim::Config::default());
    let display_interface = rmk::display::ssd1306::I2CDisplayInterface::new_custom_address(display_i2c, OLED_I2C_ADDR);
    let display = rmk::display::ssd1306::Ssd1306Async::new(
        display_interface,
        rmk::display::ssd1306::prelude::DisplaySize128x32,
        rmk::display::ssd1306::prelude::DisplayRotation::Rotate0,
    )
    .into_buffered_graphics_mode();
    // 每 40ms 重绘一次（猫的待机动画），两次渲染之间至少间隔 10ms（快速连键时合并事件）。
    let mut display_processor = DisplayProcessor::with_renderer(display, BongoCatRenderer::default())
        .with_render_interval(Duration::from_millis(40))
        .with_min_render_interval(Duration::from_millis(10));

    // ---------- 5. BLE dongle 任务 + 存储 + OLED ----------
    let mut dongle = Dongle::new(sdc, ble_addr(), router);
    run_all!(dongle, storage, display_processor).await;
}