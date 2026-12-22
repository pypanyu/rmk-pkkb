//! Dongle firmware: the split central (USB to host, BLE to the two halves).
//!
//! NOTE: this file is the expansion of `#[rmk_central]` for RMK main
//! (64b308e) with one upstream bug patched by hand: the macro emits
//! `embassy_nrf::twim::Twim::new` with the old argument order, which no
//! longer matches embassy-nrf 0.11. Only the `Twim::new` call differs from
//! the macro output; regenerate with `cargo expand --bin central` if you
//! change `keyboard.toml`.
#![no_main]
#![no_std]
use panic_probe as _;
use defmt_rtt as _;
pub(crate) const COL: usize = 10usize;
pub(crate) const ROW: usize = 4usize;
pub(crate) const NUM_LAYER: usize = 8usize;
pub(crate) const NUM_ENCODER: usize = 0usize;
#[allow(clippy::redundant_static_lifetimes)]
#[allow(clippy::redundant_static_lifetimes)]
pub const VIAL_KEYBOARD_DEF: &'static [u8] = &[
    253u8, 55u8, 122u8, 88u8, 90u8, 0u8, 0u8, 4u8, 230u8, 214u8, 180u8, 70u8, 2u8, 0u8,
    33u8, 1u8, 22u8, 0u8, 0u8, 0u8, 116u8, 47u8, 229u8, 163u8, 224u8, 4u8, 95u8, 1u8,
    161u8, 93u8, 0u8, 61u8, 136u8, 137u8, 198u8, 84u8, 54u8, 195u8, 23u8, 79u8, 228u8,
    230u8, 193u8, 151u8, 217u8, 185u8, 182u8, 163u8, 103u8, 251u8, 13u8, 159u8, 91u8,
    195u8, 202u8, 156u8, 142u8, 59u8, 103u8, 85u8, 8u8, 7u8, 232u8, 53u8, 152u8, 52u8,
    122u8, 101u8, 27u8, 44u8, 57u8, 117u8, 253u8, 152u8, 219u8, 73u8, 22u8, 208u8, 20u8,
    156u8, 38u8, 18u8, 50u8, 16u8, 159u8, 106u8, 61u8, 251u8, 98u8, 195u8, 157u8, 124u8,
    137u8, 168u8, 52u8, 157u8, 207u8, 36u8, 106u8, 173u8, 201u8, 61u8, 146u8, 45u8, 75u8,
    114u8, 84u8, 254u8, 152u8, 9u8, 22u8, 144u8, 127u8, 91u8, 90u8, 178u8, 19u8, 154u8,
    57u8, 196u8, 184u8, 18u8, 25u8, 83u8, 71u8, 36u8, 163u8, 135u8, 99u8, 109u8, 111u8,
    42u8, 207u8, 53u8, 146u8, 118u8, 49u8, 226u8, 135u8, 240u8, 236u8, 252u8, 114u8,
    37u8, 140u8, 116u8, 211u8, 155u8, 232u8, 24u8, 163u8, 69u8, 169u8, 245u8, 101u8,
    98u8, 244u8, 171u8, 70u8, 223u8, 106u8, 143u8, 171u8, 199u8, 10u8, 227u8, 51u8, 61u8,
    31u8, 60u8, 196u8, 228u8, 170u8, 14u8, 71u8, 122u8, 160u8, 200u8, 125u8, 131u8,
    101u8, 243u8, 75u8, 39u8, 253u8, 134u8, 202u8, 127u8, 161u8, 116u8, 56u8, 84u8,
    220u8, 1u8, 138u8, 74u8, 124u8, 94u8, 188u8, 179u8, 226u8, 72u8, 159u8, 199u8, 87u8,
    107u8, 212u8, 8u8, 57u8, 16u8, 96u8, 18u8, 11u8, 244u8, 116u8, 186u8, 253u8, 63u8,
    208u8, 85u8, 8u8, 138u8, 108u8, 36u8, 114u8, 235u8, 219u8, 63u8, 102u8, 210u8, 12u8,
    207u8, 86u8, 186u8, 80u8, 212u8, 94u8, 234u8, 254u8, 209u8, 146u8, 90u8, 170u8,
    203u8, 246u8, 84u8, 237u8, 21u8, 210u8, 50u8, 140u8, 206u8, 190u8, 32u8, 186u8,
    226u8, 60u8, 242u8, 117u8, 40u8, 55u8, 0u8, 99u8, 77u8, 14u8, 123u8, 71u8, 23u8,
    221u8, 205u8, 208u8, 139u8, 93u8, 91u8, 107u8, 16u8, 62u8, 134u8, 47u8, 253u8, 7u8,
    179u8, 210u8, 140u8, 220u8, 32u8, 202u8, 215u8, 237u8, 17u8, 253u8, 35u8, 200u8,
    208u8, 203u8, 82u8, 23u8, 230u8, 112u8, 5u8, 210u8, 50u8, 228u8, 158u8, 192u8, 71u8,
    163u8, 19u8, 177u8, 37u8, 159u8, 97u8, 73u8, 64u8, 137u8, 195u8, 92u8, 119u8, 22u8,
    159u8, 26u8, 253u8, 29u8, 238u8, 213u8, 19u8, 173u8, 167u8, 235u8, 203u8, 231u8, 1u8,
    161u8, 238u8, 253u8, 181u8, 30u8, 207u8, 92u8, 28u8, 169u8, 174u8, 41u8, 125u8, 32u8,
    170u8, 6u8, 149u8, 239u8, 87u8, 70u8, 245u8, 226u8, 240u8, 59u8, 17u8, 214u8, 0u8,
    197u8, 172u8, 178u8, 160u8, 97u8, 48u8, 69u8, 251u8, 62u8, 142u8, 73u8, 100u8, 65u8,
    148u8, 38u8, 195u8, 35u8, 253u8, 210u8, 229u8, 179u8, 71u8, 214u8, 126u8, 194u8,
    163u8, 168u8, 91u8, 253u8, 250u8, 126u8, 84u8, 185u8, 205u8, 99u8, 75u8, 29u8, 41u8,
    23u8, 41u8, 10u8, 97u8, 175u8, 31u8, 182u8, 86u8, 105u8, 212u8, 114u8, 36u8, 76u8,
    186u8, 29u8, 37u8, 162u8, 135u8, 226u8, 28u8, 14u8, 124u8, 162u8, 109u8, 158u8, 67u8,
    109u8, 208u8, 37u8, 232u8, 109u8, 100u8, 47u8, 165u8, 74u8, 8u8, 106u8, 31u8, 149u8,
    235u8, 215u8, 136u8, 42u8, 94u8, 143u8, 169u8, 248u8, 82u8, 237u8, 105u8, 146u8, 0u8,
    0u8, 0u8, 0u8, 0u8, 176u8, 192u8, 93u8, 69u8, 43u8, 108u8, 12u8, 111u8, 0u8, 1u8,
    189u8, 3u8, 224u8, 8u8, 0u8, 0u8, 38u8, 190u8, 205u8, 250u8, 177u8, 196u8, 103u8,
    251u8, 2u8, 0u8, 0u8, 0u8, 0u8, 4u8, 89u8, 90u8,
];
#[allow(clippy::redundant_static_lifetimes)]
#[allow(clippy::redundant_static_lifetimes)]
pub const VIAL_KEYBOARD_ID: &'static [u8] = &[
    185u8, 188u8, 9u8, 178u8, 157u8, 55u8, 76u8, 234u8,
];
const VIAL_CONFIG: ::rmk::config::VialConfig = ::rmk::config::VialConfig {
    vial_keyboard_id: &VIAL_KEYBOARD_ID,
    vial_keyboard_def: &VIAL_KEYBOARD_DEF,
    unlock_keys: &[],
    insecure: true,
};
pub const fn get_default_keymap() -> [[[::rmk::types::action::KeyAction; COL]; ROW]; NUM_LAYER] {
    [
        [
            [
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Q,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::W,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::E,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::R,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::T,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Y,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::U,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::I,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::O,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::P,
                        ),
                    ),
                ),
            ],
            [
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::A,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::S,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::D,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::F,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::G,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::H,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::J,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::K,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::L,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Enter,
                        ),
                    ),
                ),
            ],
            [
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Z,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::X,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::C,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::V,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::B,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::N,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::M,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Comma,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Dot,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Delete,
                        ),
                    ),
                ),
            ],
            [
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::LCtrl,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::LShift,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Space,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::TapHold(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Space,
                        ),
                    ),
                    ::rmk::types::action::Action::LayerOn(2u8),
                    ::core::primitive::u8::MAX,
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::RAlt,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Delete,
                        ),
                    ),
                ),
            ],
        ],
        [
            [
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc1,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc2,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc3,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc4,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc5,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc6,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc7,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc8,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc9,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc0,
                        ),
                    ),
                ),
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
        ],
        [
            [
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc1,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc2,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc3,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc4,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc5,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc6,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc7,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc8,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc9,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc0,
                        ),
                    ),
                ),
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
        ],
        [
            [
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc1,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc2,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc3,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc4,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc5,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc6,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc7,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc8,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc9,
                        ),
                    ),
                ),
                ::rmk::types::action::KeyAction::Single(
                    ::rmk::types::action::Action::Key(
                        ::rmk::types::keycode::KeyCode::Hid(
                            ::rmk::types::keycode::HidKeyCode::Kc0,
                        ),
                    ),
                ),
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
        ],
        [
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
        ],
        [
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
        ],
        [
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
        ],
        [
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
            [
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
                ::rmk::types::action::KeyAction::Transparent,
            ],
        ],
    ]
}
pub const fn get_default_encoder_map() -> [[::rmk::types::action::EncoderAction; NUM_ENCODER]; NUM_LAYER] {
    [
        [::rmk::types::action::EncoderAction::new(
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
        ); NUM_ENCODER],
        [::rmk::types::action::EncoderAction::new(
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
        ); NUM_ENCODER],
        [::rmk::types::action::EncoderAction::new(
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
        ); NUM_ENCODER],
        [::rmk::types::action::EncoderAction::new(
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
        ); NUM_ENCODER],
        [::rmk::types::action::EncoderAction::new(
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
        ); NUM_ENCODER],
        [::rmk::types::action::EncoderAction::new(
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
        ); NUM_ENCODER],
        [::rmk::types::action::EncoderAction::new(
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
        ); NUM_ENCODER],
        [::rmk::types::action::EncoderAction::new(
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
            ::rmk::types::action::KeyAction::Single(
                ::rmk::types::action::Action::Key(
                    ::rmk::types::keycode::KeyCode::Hid(
                        ::rmk::types::keycode::HidKeyCode::No,
                    ),
                ),
            ),
        ); NUM_ENCODER],
    ]
}
use ::embassy_nrf::bind_interrupts;
struct Irqs;
#[automatically_derived]
impl ::core::marker::Copy for Irqs {}
#[automatically_derived]
#[doc(hidden)]
#[automatically_derived]
impl ::core::clone::Clone for Irqs {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
unsafe extern "C" fn USBD() {
    unsafe {
        <::embassy_nrf::usb::InterruptHandler<
            ::embassy_nrf::peripherals::USBD,
        > as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::USBD,
        >>::on_interrupt();
    }
}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::USBD,
    ::embassy_nrf::usb::InterruptHandler<::embassy_nrf::peripherals::USBD>,
> for Irqs {}
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
unsafe extern "C" fn CLOCK_POWER() {
    unsafe {
        <::nrf_sdc::mpsl::ClockInterruptHandler as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::CLOCK_POWER,
        >>::on_interrupt();
        <::embassy_nrf::usb::vbus_detect::InterruptHandler as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::CLOCK_POWER,
        >>::on_interrupt();
    }
}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::CLOCK_POWER,
    ::nrf_sdc::mpsl::ClockInterruptHandler,
> for Irqs {}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::CLOCK_POWER,
    ::embassy_nrf::usb::vbus_detect::InterruptHandler,
> for Irqs {}
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
unsafe extern "C" fn RNG() {
    unsafe {
        <::embassy_nrf::rng::InterruptHandler<
            ::embassy_nrf::peripherals::RNG,
        > as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::RNG,
        >>::on_interrupt();
    }
}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::RNG,
    ::embassy_nrf::rng::InterruptHandler<::embassy_nrf::peripherals::RNG>,
> for Irqs {}
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
unsafe extern "C" fn EGU0_SWI0() {
    unsafe {
        <::nrf_sdc::mpsl::LowPrioInterruptHandler as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::EGU0_SWI0,
        >>::on_interrupt();
    }
}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::EGU0_SWI0,
    ::nrf_sdc::mpsl::LowPrioInterruptHandler,
> for Irqs {}
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
unsafe extern "C" fn RADIO() {
    unsafe {
        <::nrf_sdc::mpsl::HighPrioInterruptHandler as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::RADIO,
        >>::on_interrupt();
    }
}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::RADIO,
    ::nrf_sdc::mpsl::HighPrioInterruptHandler,
> for Irqs {}
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
unsafe extern "C" fn TIMER0() {
    unsafe {
        <::nrf_sdc::mpsl::HighPrioInterruptHandler as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::TIMER0,
        >>::on_interrupt();
    }
}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::TIMER0,
    ::nrf_sdc::mpsl::HighPrioInterruptHandler,
> for Irqs {}
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
unsafe extern "C" fn RTC0() {
    unsafe {
        <::nrf_sdc::mpsl::HighPrioInterruptHandler as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::RTC0,
        >>::on_interrupt();
    }
}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::RTC0,
    ::nrf_sdc::mpsl::HighPrioInterruptHandler,
> for Irqs {}
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
unsafe extern "C" fn TWISPI0() {
    unsafe {
        <::embassy_nrf::twim::InterruptHandler<
            ::embassy_nrf::peripherals::TWISPI0,
        > as ::embassy_nrf::interrupt::typelevel::Handler<
            ::embassy_nrf::interrupt::typelevel::TWISPI0,
        >>::on_interrupt();
    }
}
unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
    ::embassy_nrf::interrupt::typelevel::TWISPI0,
    ::embassy_nrf::twim::InterruptHandler<::embassy_nrf::peripherals::TWISPI0>,
> for Irqs {}
#[doc(hidden)]
fn __mpsl_task_task(
    mpsl: &'static ::nrf_sdc::mpsl::MultiprotocolServiceLayer<'static>,
) -> impl ::core::future::Future<Output = ::embassy_executor::_export::Never> {
    async fn __mpsl_task_task_inner_function(
        mpsl: &'static ::nrf_sdc::mpsl::MultiprotocolServiceLayer<'static>,
    ) -> ! {
        mpsl.run().await
    }
    { __mpsl_task_task_inner_function(mpsl) }
}
fn mpsl_task(
    mpsl: &'static ::nrf_sdc::mpsl::MultiprotocolServiceLayer<'static>,
) -> ::core::result::Result<
    ::embassy_executor::SpawnToken<impl Sized>,
    ::embassy_executor::SpawnError,
> {
    const fn __task_pool_get<F, Args, Fut>(
        _: F,
    ) -> &'static ::embassy_executor::raw::TaskPool<Fut, POOL_SIZE>
    where
        F: ::embassy_executor::_export::TaskFn<Args, Fut = Fut>,
        Fut: ::core::future::Future + 'static,
    {
        unsafe { &*POOL.get().cast() }
    }
    const POOL_SIZE: usize = 1;
    static POOL: ::embassy_executor::_export::TaskPoolHolder<
        {
            ::embassy_executor::_export::task_pool_size::<
                _,
                _,
                _,
                POOL_SIZE,
            >(__mpsl_task_task)
        },
        {
            ::embassy_executor::_export::task_pool_align::<
                _,
                _,
                _,
                POOL_SIZE,
            >(__mpsl_task_task)
        },
    > = unsafe {
        ::core::mem::transmute(
            ::embassy_executor::_export::task_pool_new::<
                _,
                _,
                _,
                POOL_SIZE,
            >(__mpsl_task_task),
        )
    };
    unsafe {
        __task_pool_get(__mpsl_task_task)._spawn_async_fn(move || __mpsl_task_task(mpsl))
    }
}
use ::rmk::ble::{SDC_PACKET_SIZE, SDC_RX_BUFFERS, SDC_TX_BUFFERS};
fn build_sdc<'d, const N: usize>(
    p: ::nrf_sdc::Peripherals<'d>,
    rng: &'d mut ::embassy_nrf::rng::Rng<::embassy_nrf::mode::Async>,
    mpsl: &'d ::nrf_sdc::mpsl::MultiprotocolServiceLayer,
    mem: &'d mut ::nrf_sdc::Mem<N>,
) -> Result<::nrf_sdc::SoftdeviceController<'d>, ::nrf_sdc::Error> {
    ::nrf_sdc::Builder::new()?
        .support_central()
        .support_adv()
        .support_peripheral()
        .support_dle_peripheral()
        .support_dle_central()
        .support_phy_update_central()
        .support_phy_update_peripheral()
        .support_le_2m_phy()
        .central_count(2u8)?
        .peripheral_count(::rmk::ble::NUM_HOST_LINKS as u8)?
        .buffer_cfg(
            SDC_PACKET_SIZE as u16,
            SDC_PACKET_SIZE as u16,
            SDC_TX_BUFFERS,
            SDC_RX_BUFFERS,
        )?
        .build(p, rng, mpsl, mem)
}
#[doc(hidden)]
fn ____embassy_main_task(
    spawner: ::embassy_executor::Spawner,
) -> impl ::core::future::Future<Output = ()> {
    #[allow(clippy::future_not_send)]
    async fn ____embassy_main_task_inner_function(spawner: ::embassy_executor::Spawner) {
        use embassy_nrf::interrupt::InterruptExt;
        let mut config = ::embassy_nrf::config::Config::default();
        config.dcdc.reg0_voltage = Some(::embassy_nrf::config::Reg0Voltage::_3V3);
        config.dcdc.reg0 = false;
        config.dcdc.reg1 = false;
        {
            ::core::option::Option::Some("debug");
            match (&("3V3"), &(false), &(false)) {
                (arg0, arg1, arg2) => {
                    if {
                        const CHECK: bool = {
                            const fn check() -> bool {
                                let module_path = "central".as_bytes();
                                if if 7usize > module_path.len() {
                                    false
                                } else {
                                    module_path[0usize] == 99u8 && module_path[1usize] == 101u8
                                        && module_path[2usize] == 110u8
                                        && module_path[3usize] == 116u8
                                        && module_path[4usize] == 114u8
                                        && module_path[5usize] == 97u8
                                        && module_path[6usize] == 108u8
                                        && if 7usize == module_path.len() {
                                            true
                                        } else {
                                            module_path[7usize] == b':'
                                        }
                                } {
                                    return true;
                                }
                                false
                            }
                            check()
                        };
                        CHECK
                    } {
                        unsafe {
                            defmt::export::acquire_and_header(
                                &{
                                    defmt::export::make_istr({
                                        #[unsafe(link_section = ".defmt.info.{\"package\":\"toykit-dongle\",\"tag\":\"defmt_info\",\"data\":\"DCDC config: reg0_voltage={}, reg0={}, reg1={}\",\"disambiguator\":\"12249902346577078403\",\"crate_name\":\"central\"}")]
                                        #[unsafe(export_name = "{\"package\":\"toykit-dongle\",\"tag\":\"defmt_info\",\"data\":\"DCDC config: reg0_voltage={}, reg0={}, reg1={}\",\"disambiguator\":\"12249902346577078403\",\"crate_name\":\"central\"}")]
                                        static DEFMT_LOG_STATEMENT: u8 = 0;
                                        &DEFMT_LOG_STATEMENT as *const u8 as u16
                                    })
                                },
                            );
                        };
                        defmt::export::fmt(arg0);
                        defmt::export::fmt(arg1);
                        defmt::export::fmt(arg2);
                        unsafe { defmt::export::release() }
                    }
                }
            }
        };
        let p = ::embassy_nrf::init(config);
        let mpsl_p = ::nrf_sdc::mpsl::Peripherals::new(
            p.RTC0,
            p.TIMER0,
            p.TEMP,
            p.PPI_CH19,
            p.PPI_CH30,
            p.PPI_CH31,
        );
        let lfclk_cfg = ::nrf_sdc::mpsl::raw::mpsl_clock_lfclk_cfg_t {
            source: ::nrf_sdc::mpsl::raw::MPSL_CLOCK_LF_SRC_RC as u8,
            rc_ctiv: ::nrf_sdc::mpsl::raw::MPSL_RECOMMENDED_RC_CTIV as u8,
            rc_temp_ctiv: ::nrf_sdc::mpsl::raw::MPSL_RECOMMENDED_RC_TEMP_CTIV as u8,
            accuracy_ppm: 500,
            skip_wait_lfclk_started: ::nrf_sdc::mpsl::raw::MPSL_DEFAULT_SKIP_WAIT_LFCLK_STARTED
                != 0,
        };
        static MPSL: ::static_cell::StaticCell<
            ::nrf_sdc::mpsl::MultiprotocolServiceLayer,
        > = ::static_cell::StaticCell::new();
        static SESSION_MEM: ::static_cell::StaticCell<::nrf_sdc::mpsl::SessionMem<1>> = ::static_cell::StaticCell::new();
        let mpsl = MPSL
            .init(
                match defmt::export::into_result(
                    ::nrf_sdc::mpsl::MultiprotocolServiceLayer::with_timeslots(
                        mpsl_p,
                        Irqs,
                        lfclk_cfg,
                        SESSION_MEM.init(::nrf_sdc::mpsl::SessionMem::new()),
                    ),
                ) {
                    ::core::result::Result::Ok(res) => res,
                    ::core::result::Result::Err(_unwrap_err) => {
                        {
                            ::core::option::Option::Some("debug");
                            match (&(_unwrap_err)) {
                                (arg0) => {
                                    if {
                                        const CHECK: bool = {
                                            const fn check() -> bool {
                                                let module_path = "central".as_bytes();
                                                if if 7usize > module_path.len() {
                                                    false
                                                } else {
                                                    module_path[0usize] == 99u8 && module_path[1usize] == 101u8
                                                        && module_path[2usize] == 110u8
                                                        && module_path[3usize] == 116u8
                                                        && module_path[4usize] == 114u8
                                                        && module_path[5usize] == 97u8
                                                        && module_path[6usize] == 108u8
                                                        && if 7usize == module_path.len() {
                                                            true
                                                        } else {
                                                            module_path[7usize] == b':'
                                                        }
                                                } {
                                                    return true;
                                                }
                                                false
                                            }
                                            check()
                                        };
                                        CHECK
                                    } {
                                        unsafe {
                                            defmt::export::acquire_and_header(
                                                &{
                                                    defmt::export::make_istr({
                                                        #[unsafe(link_section = ".defmt.error.{\"package\":\"toykit-dongle\",\"tag\":\"defmt_error\",\"data\":\"panicked at 'unwrap failed: :: nrf_sdc :: mpsl :: MultiprotocolServiceLayer ::\\nwith_timeslots(mpsl_p, Irqs, lfclk_cfg,\\nSESSION_MEM.init(:: nrf_sdc :: mpsl :: SessionMem :: new()))'\\nerror: `{:?}`\",\"disambiguator\":\"10754042721752438150\",\"crate_name\":\"central\"}")]
                                                        #[unsafe(export_name = "{\"package\":\"toykit-dongle\",\"tag\":\"defmt_error\",\"data\":\"panicked at 'unwrap failed: :: nrf_sdc :: mpsl :: MultiprotocolServiceLayer ::\\nwith_timeslots(mpsl_p, Irqs, lfclk_cfg,\\nSESSION_MEM.init(:: nrf_sdc :: mpsl :: SessionMem :: new()))'\\nerror: `{:?}`\",\"disambiguator\":\"10754042721752438150\",\"crate_name\":\"central\"}")]
                                                        static DEFMT_LOG_STATEMENT: u8 = 0;
                                                        &DEFMT_LOG_STATEMENT as *const u8 as u16
                                                    })
                                                },
                                            );
                                        };
                                        defmt::export::fmt(arg0);
                                        unsafe { defmt::export::release() }
                                    }
                                }
                            }
                        };
                        defmt::export::panic()
                    }
                },
            );
        spawner.spawn(mpsl_task(&*mpsl).unwrap());
        let sdc_p = ::nrf_sdc::Peripherals::new(
            p.PPI_CH17,
            p.PPI_CH18,
            p.PPI_CH20,
            p.PPI_CH21,
            p.PPI_CH22,
            p.PPI_CH23,
            p.PPI_CH24,
            p.PPI_CH25,
            p.PPI_CH26,
            p.PPI_CH27,
            p.PPI_CH28,
            p.PPI_CH29,
        );
        let mut rng = ::embassy_nrf::rng::Rng::new(p.RNG, Irqs);
        let mut sdc_mem = ::nrf_sdc::Mem::<
            {
                ::rmk::ble::calculate_sdc_memory_size(
                    2usize,
                    ::rmk::ble::NUM_HOST_LINKS,
                    SDC_PACKET_SIZE,
                    SDC_TX_BUFFERS,
                    SDC_RX_BUFFERS,
                )
            },
        >::new();
        let ble_controller = match defmt::export::into_result(
            build_sdc(sdc_p, &mut rng, &*mpsl, &mut sdc_mem),
        ) {
            ::core::result::Result::Ok(res) => res,
            ::core::result::Result::Err(_unwrap_err) => {
                {
                    ::core::option::Option::Some("debug");
                    match (&(_unwrap_err)) {
                        (arg0) => {
                            if {
                                const CHECK: bool = {
                                    const fn check() -> bool {
                                        let module_path = "central".as_bytes();
                                        if if 7usize > module_path.len() {
                                            false
                                        } else {
                                            module_path[0usize] == 99u8 && module_path[1usize] == 101u8
                                                && module_path[2usize] == 110u8
                                                && module_path[3usize] == 116u8
                                                && module_path[4usize] == 114u8
                                                && module_path[5usize] == 97u8
                                                && module_path[6usize] == 108u8
                                                && if 7usize == module_path.len() {
                                                    true
                                                } else {
                                                    module_path[7usize] == b':'
                                                }
                                        } {
                                            return true;
                                        }
                                        false
                                    }
                                    check()
                                };
                                CHECK
                            } {
                                unsafe {
                                    defmt::export::acquire_and_header(
                                        &{
                                            defmt::export::make_istr({
                                                #[unsafe(link_section = ".defmt.error.{\"package\":\"toykit-dongle\",\"tag\":\"defmt_error\",\"data\":\"panicked at 'unwrap failed: build_sdc(sdc_p, & mut rng, & * mpsl, & mut sdc_mem)'\\nerror: `{:?}`\",\"disambiguator\":\"9928352225856015498\",\"crate_name\":\"central\"}")]
                                                #[unsafe(export_name = "{\"package\":\"toykit-dongle\",\"tag\":\"defmt_error\",\"data\":\"panicked at 'unwrap failed: build_sdc(sdc_p, & mut rng, & * mpsl, & mut sdc_mem)'\\nerror: `{:?}`\",\"disambiguator\":\"9928352225856015498\",\"crate_name\":\"central\"}")]
                                                static DEFMT_LOG_STATEMENT: u8 = 0;
                                                &DEFMT_LOG_STATEMENT as *const u8 as u16
                                            })
                                        },
                                    );
                                };
                                defmt::export::fmt(arg0);
                                unsafe { defmt::export::release() }
                            }
                        }
                    }
                };
                defmt::export::panic()
            }
        };
        let ble_addr = {
            let ficr = ::embassy_nrf::pac::FICR;
            let high = u64::from(ficr.deviceid(1).read());
            let addr = high << 32 | u64::from(ficr.deviceid(0).read());
            let addr = addr | 0x0000_c000_0000_0000;
            let ble_addr = addr
                .to_le_bytes()[..6]
                .try_into()
                .expect("Failed to read BLE address from FICR");
            ble_addr
        };
        let keyboard_device_config = ::rmk::config::DeviceConfig {
            vid: 19531u16,
            pid: 17987u16,
            bcd_version: 16u16,
            manufacturer: "rmk",
            product_name: "Toykit v2 Dongle",
            serial_number: ::rmk::config::DeviceConfig::default().serial_number,
        };
        let driver = ::embassy_nrf::usb::Driver::new(
            p.USBD,
            Irqs,
            ::embassy_nrf::usb::vbus_detect::HardwareVbusDetect::new(Irqs),
        );
        let mut behavior_config = ::rmk::config::BehaviorConfig::default();
        behavior_config.tri_layer = ::core::option::Option::None::<[u8; 3]>;
        behavior_config.one_shot = ::rmk::config::OneShotConfig::default();
        behavior_config.one_shot_modifiers = ::rmk::config::OneShotModifiersConfig {
            activate_on_keypress: false,
            quick_release: false,
        };
        behavior_config.keyboard_macros = &[];
        behavior_config.mouse_key = ::rmk::config::MouseKeyConfig::DEFAULT;
        behavior_config.auto_mouse_layer = ::core::default::Default::default();
        let direct_pins: [[Option<
            ::embassy_nrf::gpio::Input<'static, ::embassy_nrf::mode::Async>,
        >; 0usize]; 0usize] = {
            let direct_pins = [];
            direct_pins
        };
        let storage_config = ::rmk::config::StorageConfig {
            num_sectors: 8u8,
            start_addr: 655360usize,
            clear_storage: false,
            clear_layout: false,
        };
        let storage_partition = ::nrf_mpsl::Flash::take(mpsl, p.NVMC);
        #[allow(clippy::needless_update)]
        let rmk_config = ::rmk::config::RmkConfig {
            device_config: keyboard_device_config,
            vial_config: VIAL_CONFIG,
            storage_config,
            ..Default::default()
        };
        let per_key_config = ::rmk::config::PositionalConfig::default();
        let mut keymap_data = ::rmk::KeymapData::new(get_default_keymap());
        let (keymap, mut storage) = ::rmk::initialize_keymap_and_storage(
                &mut keymap_data,
                storage_partition,
                &rmk_config.storage_config,
                &mut behavior_config,
                &per_key_config,
            )
            .await;
        let mut keyboard = ::rmk::keyboard::Keyboard::new(&keymap);
        let debouncer = ::rmk::debounce::default_debouncer::DefaultDebouncer::new();
        let mut matrix = ::rmk::matrix::direct_pin::DirectPinMatrix::<
            _,
            _,
            0usize,
            0usize,
            0usize,
            0usize,
            0usize,
        >::new(direct_pins, debouncer, true);
        let host_service = ::rmk::host::HostService::new(&keymap, &rmk_config);
        let mut adc_device = {
            use embassy_time::Duration;
            use embassy_nrf::saadc::{self, Input as _};
            struct SaadcIrqs;
            #[automatically_derived]
            impl ::core::marker::Copy for SaadcIrqs {}
            #[automatically_derived]
            #[doc(hidden)]
                        #[automatically_derived]
            impl ::core::clone::Clone for SaadcIrqs {
                #[inline]
                fn clone(&self) -> Self {
                    *self
                }
            }
            #[allow(non_snake_case)]
            #[unsafe(no_mangle)]
            unsafe extern "C" fn SAADC() {
                unsafe {
                    <::embassy_nrf::saadc::InterruptHandler as ::embassy_nrf::interrupt::typelevel::Handler<
                        ::embassy_nrf::interrupt::typelevel::SAADC,
                    >>::on_interrupt();
                }
            }
            unsafe impl ::embassy_nrf::interrupt::typelevel::Binding<
                ::embassy_nrf::interrupt::typelevel::SAADC,
                ::embassy_nrf::saadc::InterruptHandler,
            > for SaadcIrqs {}
            let saadc_config = saadc::Config::default();
            embassy_nrf::interrupt::SAADC
                .set_priority(embassy_nrf::interrupt::Priority::P3);
            let adc = saadc::Saadc::new(
                p.SAADC,
                SaadcIrqs,
                saadc_config,
                [
                    saadc::ChannelConfig::single_ended(
                        saadc::VddhDiv5Input.degrade_saadc(),
                    ),
                ],
            );
            adc.calibrate().await;
            rmk::input_device::adc::NrfAdc::new(
                adc,
                [::rmk::input_device::adc::AnalogEventType::Battery],
                [0u8],
                Duration::from_millis(30000u16 as u64),
                None,
            )
        };
        let mut battery_processor = const {
            ::rmk::input_device::battery::BatteryProcessor::new(1u32, 5u32)
        };
        static DISPLAY_I2C_BUF: ::static_cell::StaticCell<[u8; 256]> = ::static_cell::StaticCell::new();
        let display_i2c_buf = DISPLAY_I2C_BUF.init([0u8; 256]);
        let display_i2c = ::embassy_nrf::twim::Twim::new(
            p.TWISPI0,
            p.P1_02,
            p.P1_07,
            Irqs,
            display_i2c_buf,
            ::embassy_nrf::twim::Config::default(),
        );
        let display_interface = ::rmk::display::ssd1306::I2CDisplayInterface::new_custom_address(
            display_i2c,
            60u8,
        );
        let display = ::rmk::display::ssd1306::Ssd1306Async::new(
                display_interface,
                ::rmk::display::ssd1306::prelude::DisplaySize128x64,
                ::rmk::display::ssd1306::prelude::DisplayRotation::Rotate0,
            )
            .into_buffered_graphics_mode();
        let mut display_processor = ::rmk::display::DisplayProcessor::with_renderer(
                display,
                toykit_dongle::BongoCatRenderer::default(),
            )
            .with_render_interval(::embassy_time::Duration::from_millis(40u64))
            .with_min_render_interval(::embassy_time::Duration::from_millis(10u64));
        let mut watchdog_runner = ::rmk::watchdog::Nrf52Watchdog::default_runner(p.WDT);
        use ::rmk::core_traits::Runnable;
        let mut wpm_processor = ::rmk::processor::builtin::wpm::WpmProcessor::new();
        let mut usb_transport = ::rmk::usb::UsbTransport::new(
                driver,
                rmk_config.device_config.clone(),
            )
            .with_host_service(&host_service);
        let mut ble_transport = ::rmk::ble::BleTransport::new(
                ble_controller,
                ble_addr,
                rmk_config,
                [
                    ::rmk::split::PeripheralMatrixConfig {
                        rows: 4u8,
                        cols: 5u8,
                        row_offset: 0u8,
                        col_offset: 0u8,
                    },
                    ::rmk::split::PeripheralMatrixConfig {
                        rows: 4u8,
                        cols: 5u8,
                        row_offset: 0u8,
                        col_offset: 5u8,
                    },
                ],
            )
            .with_host_service(&host_service);
        ::rmk::embassy_futures::join::join(
                ::rmk::embassy_futures::join::join(
                    ::rmk::embassy_futures::join::join(
                        ::rmk::embassy_futures::join::join(
                            ::rmk::embassy_futures::join::join(
                                ::rmk::embassy_futures::join::join(
                                    ::rmk::embassy_futures::join::join(
                                        {
                                            use ::rmk::core_traits::Runnable as _;
                                            ::rmk::embassy_futures::join::join3(
                                                adc_device.run(),
                                                matrix.run(),
                                                storage.run(),
                                            )
                                        },
                                        keyboard.run(),
                                    ),
                                    display_processor.run(),
                                ),
                                usb_transport.run(),
                            ),
                            ble_transport.run(),
                        ),
                        wpm_processor.run(),
                    ),
                    watchdog_runner.run(),
                ),
                {
                    use ::rmk::core_traits::Runnable as _;
                    battery_processor.run()
                },
            )
            .await;
    }
    { ____embassy_main_task_inner_function(spawner) }
}
#[allow(clippy::future_not_send)]
fn __embassy_main(
    spawner: ::embassy_executor::Spawner,
) -> ::core::result::Result<
    ::embassy_executor::SpawnToken<impl Sized>,
    ::embassy_executor::SpawnError,
> {
    const fn __task_pool_get<F, Args, Fut>(
        _: F,
    ) -> &'static ::embassy_executor::raw::TaskPool<Fut, POOL_SIZE>
    where
        F: ::embassy_executor::_export::TaskFn<Args, Fut = Fut>,
        Fut: ::core::future::Future + 'static,
    {
        unsafe { &*POOL.get().cast() }
    }
    const POOL_SIZE: usize = 1;
    static POOL: ::embassy_executor::_export::TaskPoolHolder<
        {
            ::embassy_executor::_export::task_pool_size::<
                _,
                _,
                _,
                POOL_SIZE,
            >(____embassy_main_task)
        },
        {
            ::embassy_executor::_export::task_pool_align::<
                _,
                _,
                _,
                POOL_SIZE,
            >(____embassy_main_task)
        },
    > = unsafe {
        ::core::mem::transmute(
            ::embassy_executor::_export::task_pool_new::<
                _,
                _,
                _,
                POOL_SIZE,
            >(____embassy_main_task),
        )
    };
    unsafe {
        __task_pool_get(____embassy_main_task)
            ._spawn_async_fn(move || ____embassy_main_task(spawner))
    }
}
#[doc(hidden)]
#[unsafe(export_name = "main")]
pub unsafe extern "C" fn __cortex_m_rt_main_trampoline() {
    #[allow(static_mut_refs)] __cortex_m_rt_main()
}
fn __cortex_m_rt_main() -> ! {
    unsafe fn __make_static<T>(t: &mut T) -> &'static mut T {
        unsafe { ::core::mem::transmute(t) }
    }
    let mut executor = ::embassy_executor::Executor::new();
    let executor = unsafe { __make_static(&mut executor) };
    executor
        .run(|spawner| {
            let main_task = __embassy_main(spawner).unwrap();
            spawner.spawn(main_task);
        })
}
