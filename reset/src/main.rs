//! Toykit 重置固件（reset.uf2）
//!
//! 把它当普通固件刷进任意一块板子（左半区 central / 右半区 peripheral / dongle 接收器），它会：
//!   1. 擦掉 RMK 的存储区（键位映射、层/行为配置、BLE 主机绑定、split 配对、dongle 绑定、OLED 主题记忆）；
//!   2. 置 `GPREGRET = 0x57` 后软复位，让 Adafruit UF2 bootloader 直接进 DFU：
//!      电脑上重新出现 `NRF52BOOT` U 盘，接着把正式固件拖进去即可。
//!
//! 擦除的页（与仓库当前存储布局一一对应）：
//!   - `0x000E_C000 .. 0x000F_0000`（4 页）：`keyboard.toml` 的 `[storage] start_addr = 0xEC000, num_sectors = 4`，
//!     左半区（central，键盘主手）与右半区（peripheral）的 RMK 存储；
//!   - `0x000F_0000 .. 0x000F_4000`（4 页）：`dongle/src/main.rs` 的 `start_addr = 0xF0000, num_sectors = 4`，
//!     dongle 接收器的独立存储（dongle 绑定、主题 slot）。
//! 本固件自身只有 1.5 KB 左右、跑在 0x1000 起的位置，擦这些页不会动到自己；
//! Adafruit UF2 bootloader 在 0xF4000 以上，也不受影响。
//!
//! 改存储地址 / 扇区数时记得同步下面的 `STORAGE_START` / `STORAGE_SECTORS`。
#![no_std]
#![no_main]

use cortex_m::peripheral::SCB;
use cortex_m_rt::entry;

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

/// 要擦除的存储区起始地址：键盘存储（0xEC000..0xF0000）+ dongle 存储（0xF0000..0xF4000）连成一片
const STORAGE_START: u32 = 0x000E_C000;
/// 8 个 4KB 扇区 = 0xEC000..0xF4000（键盘 4 + dongle 4）
const STORAGE_SECTORS: u32 = 8;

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

        // 告诉 bootloader：下次启动请停在 UF2 模式
        core::ptr::write_volatile(GPREGRET, DFU_MAGIC_UF2_RESET);
        cortex_m::asm::dsb();
    }

    SCB::sys_reset()
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {
        cortex_m::asm::wfi();
    }
}