//! Dongle firmware: split central (USB to host, BLE to the two halves).
//!
//! Everything — keymap, Vial definition, split peripherals, USB device info,
//! battery and the OLED I2C pins — is generated from `keyboard.toml` by the
//! `#[rmk_central]` macro. Do not add config here; edit `keyboard.toml`.

#![no_main]
#![no_std]

use rmk::macros::rmk_central;

#[rmk_central]
mod keyboard_central {}
