//! Pad firmware: split peripheral 1 (col_offset 10, `Pad` battery) — the third
//! piece of the tri-split set. Same mirrored half PCB as the right half; only
//! the peripheral id / BLE address (keyboard.toml `[[split.peripheral]]` #2)
//! differ. Its 4x5 matrix is mapped to the 5x4 numpad visual layout rotated 90°.

#![no_main]
#![no_std]

use rmk::macros::rmk_peripheral;

#[rmk_peripheral(id = 1)]
mod keyboard_peripheral_pad {}
