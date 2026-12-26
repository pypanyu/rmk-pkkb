//! Left-half firmware: keyboard main / split central (4x5 matrix, Left battery,
//! USB wired + BLE host profiles `Toykit 1`~`Toykit 3` + the dedicated dongle slot).
//!
//! Switch to the dongle slot with `User8` (SwitchToDongle = User(N+5), N=3) on (3,7);
//! hold it 5 s to clear the dongle bond and pair a new dongle. The OLED no longer
//! lives here — it is driven by the separate dongle receiver crate (`dongle/`).

#![no_main]
#![no_std]

use rmk::macros::rmk_central;

#[rmk_central]
mod keyboard_central {}
