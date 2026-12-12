//! Toykit 重置固件
//!
//! 把它当普通固件刷进开发板，它会做两件事：
//!   1. 擦掉 RMK 的存储区（键位映射、层配置、行为配置、BLE 绑定信息都在里面）；
//!   2. 置 `GPREGRET = 0x57` 后软复位，让 Adafruit UF2 bootloader 直接进 DFU，
//!      电脑上重新出现那个 U 盘，接着把正式固件拖进去就行。
//!
//! 擦除的页：
//!   - 0x0006_0000 / 0x0006_1000：RMK 0.9 在 nRF + BLE 下的默认存储区（老布局，顺手清掉）
//!   - 0x000E_C000 / 0x000E_D000：本项目 `[storage] start_addr = 0x000EC000` 后的存储区
//! 本固件自身只有几 KB、跑在 0x1000 起的位置，擦这些页不会动到自己。
#![no_std]
#![no_main]

use cortex_m::peripheral::SCB;
use cortex_m_rt::entry;
use panic_halt as _;

const NVMC_BASE: u32 = 0x4001_E000;
/// NVMC 状态寄存器（擦除/写入完成标志）
const NVMC_READY: *mut u32 = (NVMC_BASE + 0x400) as *mut u32;
/// NVMC 配置寄存器：0 = 只读，1 = 写使能，2 = 擦除使能
const NVMC_CONFIG: *mut u32 = (NVMC_BASE + 0x504) as *mut u32;
/// NVMC 页擦除寄存器，写入要擦除的页地址
const NVMC_ERASEPAGE: *mut u32 = (NVMC_BASE + 0x508) as *mut u32;
/// POWER->GPREGRET，bootloader 复位后会读它
const GPREGRET: *mut u32 = (0x4000_0000 + 0x51C) as *mut u32;

/// Adafruit nRF52 bootloader：复位后进入 DFU/UF2 模式的魔法值
const DFU_MAGIC_UF2_RESET: u32 = 0x57;

const CONFIG_REN: u32 = 0;
const CONFIG_EEN: u32 = 2;

const PAGE_SIZE: u32 = 4096;

/// 要擦除的存储区起始地址，必须和 keyboard.toml 里 `[storage] start_addr` 一致
const STORAGE_START: u32 = 0x000E_C000;
/// 新的存储区大小：2 个 sector
const STORAGE_SECTORS: u32 = 2;
/// RMK 在 nRF + BLE 下 start_addr 为空时的默认存储区，老固件把数据写在这里
const LEGACY_STORAGE_START: u32 = 0x0006_0000;
const LEGACY_STORAGE_SECTORS: u32 = 2;

unsafe fn wait_ready() {
    while core::ptr::read_volatile(NVMC_READY) == 0 {
        cortex_m::asm::nop();
    }
}

unsafe fn erase_page(addr: u32) {
    core::ptr::write_volatile(NVMC_CONFIG, CONFIG_EEN);
    wait_ready();
    core::ptr::write_volatile(NVMC_ERASEPAGE, addr);
    wait_ready();
    core::ptr::write_volatile(NVMC_CONFIG, CONFIG_REN);
    wait_ready();
}

unsafe fn erase_region(start: u32, sectors: u32) {
    let mut i = 0;
    while i < sectors {
        erase_page(start + i * PAGE_SIZE);
        i += 1;
    }
}

#[entry]
fn main() -> ! {
    unsafe {
        erase_region(STORAGE_START, STORAGE_SECTORS);
        erase_region(LEGACY_STORAGE_START, LEGACY_STORAGE_SECTORS);

        // 告诉 bootloader：下次启动请停在 UF2 模式
        core::ptr::write_volatile(GPREGRET, DFU_MAGIC_UF2_RESET);
        cortex_m::asm::dsb();
    }

    SCB::sys_reset()
}
