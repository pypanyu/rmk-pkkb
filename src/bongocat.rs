//! Toykit v2 dongle OLED UI.
//!
//! Layout (128x32 SSD1306 - 4 pages, so only 32 px of height):
//!
//! ```text
//!   BLE0 A        +-----------+
//!   L:87% R:92%   |  bongo    |
//!   LAYER 1       |   cat     |
//!                 +-----------+
//! ```
//!
//! * line 1 - active BLE channel (`BLE0` / `BLE1` / `BLE2`, `USB` when BLE is
//!   inactive) plus the character of the most recent key press, shown for
//!   [`CHAR_HOLD_MS`] after the press.
//! * line 2 - left / right half battery as a percentage (`L:87% R:92%`,
//!   `--` until the half has reported), each read from its own slot of
//!   `RenderContext::peripheral_batteries` (unlike the stock dongle widgets,
//!   which only keep a single battery slot, so the right half used to
//!   overwrite the left one).
//! * line 3 - current keymap layer.
//! * right side - bongo-cat animation, driven by *real* elapsed time
//!   (`embassy_time::Instant`), not by "one render tick == 40 ms".
//!
//! The renderer draws into its own page-major 1-bpp framebuffer (the SSD1306
//! native layout) and then blits it into RMK's `DrawTarget`. All layout is
//! hand-drawn here, so this file owns the whole screen; no other scene widget
//! can overwrite a cell.
//!
//! Tuning knobs (all `const` at the top of this file):
//!   * [`ANIM_TIME_SCALE`] - how fast the cat plays its frames.
//!   * [`PUNCH_MS`]        - how long one key press keeps the cat punching.
//!   * [`CHAR_HOLD_MS`]    - how long the typed character stays on screen.

#![allow(dead_code)]

use dongle_display::display::{
    AnimatedWidget, Canvas, CanvasError, DisplayState, Font, Point as DPoint, Rect as DRect,
    Size as DSize, StateDiff, Widget,
};
use dongle_display::{BongoAnimation, FONT_5X7};
use embassy_time::Instant;
use embedded_graphics::{pixelcolor::BinaryColor, prelude::*};
use rmk::display::{DisplayRenderer, RenderContext};
use rmk::event::{ActionEvent, PublishableEvent, SubscribableEvent};
use rmk::types::action::Action;
use rmk::types::keycode::{HidKeyCode, KeyCode};
use rmk_types::battery::BatteryStatus;

/// OLED resolution declared in `keyboard.toml` -> `[split.central.display]`.
/// The dongle panel is 128x32, so `FB_BYTES` is 512 (4 pages), not 1024.
const SCREEN_W: u16 = 128;
const SCREEN_H: u16 = 32;

/// Page-major 1-bpp framebuffer size: `128 * 32 / 8`.
const FB_BYTES: usize = (SCREEN_W as usize) * (SCREEN_H as usize / 8);

/// Text column of all three lines.
const TEXT_X: i16 = 2;
/// Vertical origin of each text line. A 5x7 glyph needs 7 px, so on a 32 px
/// high panel the three lines are packed at 0 / 10 / 21 (3-4 px leading).
const LINE1_Y: i16 = 0;
const LINE2_Y: i16 = 10;
const LINE3_Y: i16 = 21;

/// Animation box. `BongoAnimation` draws a 50x26 sprite offset by (3, 3)
/// inside the rect it is handed, so the visible sprite lands at
/// x = 71..120, y = 5..30 - beside the text and still inside 32 px.
/// x = 68 leaves room for the widest battery line `L:88% R:88%`
/// = 11 glyphs = 65 px, which ends at x = 66.
const CAT_X: i16 = 68;
const CAT_Y: i16 = 2;

/// Animation speed multiplier. 1 = the sprite's native cadence, 2 = twice as
/// fast, 3 = three times as fast. This is the knob for "how quickly the cat
/// reacts to typing".
const ANIM_TIME_SCALE: u32 = 1;

/// How long (ms) one key press keeps the cat in its fast punching mode.
/// The fast mode is 4 frames x 50 ms, so ~250 ms plays one full punch.
const PUNCH_MS: u64 = 280;

/// How long (ms) the typed character stays on the first line.
const CHAR_HOLD_MS: u64 = 1500;

/// WPM value fed to `BongoAnimation` while punching: anything >= 70 selects
/// `AnimationMode::Fast`.
const PUNCH_WPM: u16 = 80;

/// Subscriber for `ActionEvent`, which is the only RMK event that carries the
/// resolved `Action` (i.e. the keycode) rather than just a matrix position.
///
/// `keyboard.toml` must reserve a subscriber slot for it under
/// `[event.action]` (`subs = 1` or more). With the upstream default
/// (`subs = 0`) the publisher is optimised away entirely and this type is
/// never instantiated - see [`BongoCatRenderer::poll_typed_char`].
type ActionSub = <ActionEvent as SubscribableEvent>::Subscriber;

/// Small fixed-capacity ASCII line buffer (no heap, no `core::fmt`).
struct Line {
    buf: [u8; 32],
    len: usize,
}

impl Line {
    const fn new() -> Self {
        Self {
            buf: [0; 32],
            len: 0,
        }
    }

    fn push_str(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let room = self.buf.len() - self.len;
        let take = bytes.len().min(room);
        self.buf[self.len..self.len + take].copy_from_slice(&bytes[..take]);
        self.len += take;
    }

    fn push_char(&mut self, ch: char) {
        let mut scratch = [0u8; 4];
        self.push_str(ch.encode_utf8(&mut scratch));
    }

    /// Decimal, no leading zeros, `0..=100`.
    fn push_decimal(&mut self, value: u8) {
        let value = value.min(100);
        if value >= 100 {
            self.push_char(char::from(b'0' + value / 100));
        }
        if value >= 10 {
            self.push_char(char::from(b'0' + (value / 10) % 10));
        }
        self.push_char(char::from(b'0' + value % 10));
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

/// Page-major 1-bpp canvas: byte `page * width + x`, bit `y % 8` inside the
/// byte, LSB is the top row - the SSD1306 native layout.
struct PageCanvas<'a> {
    buf: &'a mut [u8; FB_BYTES],
}

impl Canvas for PageCanvas<'_> {
    type Color = BinaryColor;

    fn size(&self) -> DSize {
        DSize::new(SCREEN_W, SCREEN_H)
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), CanvasError> {
        let fill = if color == BinaryColor::On { 0xFF } else { 0x00 };
        self.buf.fill(fill);
        Ok(())
    }

    fn draw_pixel(&mut self, point: DPoint, color: Self::Color) -> Result<(), CanvasError> {
        // Off-screen pixels are silently dropped: the sprite is drawn from a
        // fixed origin and may stick out of the panel by a pixel or two.
        let (Ok(x), Ok(y)) = (u16::try_from(point.x), u16::try_from(point.y)) else {
            return Ok(());
        };
        if x >= SCREEN_W || y >= SCREEN_H {
            return Ok(());
        }
        let index = (y as usize / 8) * SCREEN_W as usize + x as usize;
        let mask = 1u8 << (y % 8);
        if color == BinaryColor::On {
            self.buf[index] |= mask;
        } else {
            self.buf[index] &= !mask;
        }
        Ok(())
    }

    fn draw_text(
        &mut self,
        position: DPoint,
        text: &str,
        font: &dyn Font<Self::Color>,
        color: Self::Color,
    ) -> Result<(), CanvasError> {
        font.draw(self, position, text, color)
    }
}

/// HID usage id -> printable character. Only glyphs that the 5x7 font in
/// `rmk-dongle-display` actually has are mapped (`A-Z 0-9 space % + - / :`);
/// everything else (arrows, F-keys, media keys...) is ignored.
fn hid_char(code: HidKeyCode) -> Option<char> {
    match code as u8 {
        0x04..=0x1D => Some(char::from(b'A' + (code as u8 - 0x04))),
        0x1E..=0x26 => Some(char::from(b'1' + (code as u8 - 0x1E))),
        0x27 => Some('0'),
        0x2C => Some(' '),
        0x2D => Some('-'),
        0x2E => Some('+'),
        0x2F => Some('/'),
        0x33 => Some(':'),
        _ => None,
    }
}

/// Resolved `Action` -> the character to show on the first line.
fn action_char(action: Action) -> Option<char> {
    match action {
        Action::Key(KeyCode::Hid(hid)) | Action::KeyWithModifier(hid, _) => hid_char(hid),
        Action::OneShotKey(hid) => hid_char(hid),
        _ => None,
    }
}

/// `BatteryStatus` -> `87%` / `--`. The percent sign is kept (the photo and
/// the user request both show percentages); the widest possible line
/// `L:88% R:88%` is 11 glyphs = 65 px, which is why the cat sits at x = 68.
fn push_battery(line: &mut Line, status: Option<&BatteryStatus>) {
    match status {
        Some(BatteryStatus::Available {
            level: Some(level), ..
        }) => {
            line.push_decimal(*level);
            line.push_char('%');
        }
        _ => line.push_str("--"),
    }
}

pub struct BongoCatRenderer {
    fb: [u8; FB_BYTES],
    anim: BongoAnimation,
    /// Scaled animation clock (ms), advanced by real elapsed time.
    anim_clock_ms: u64,
    /// Real timestamp of the previous render, for computing the delta.
    last_real_ms: Option<u64>,
    /// Cat keeps punching until this (real) timestamp.
    punch_until_ms: u64,
    /// Whether the animation is currently in fast mode.
    fast: bool,
    /// Character of the most recent key press.
    last_char: Option<char>,
    /// Character is shown until this (real) timestamp.
    char_until_ms: u64,
    /// Created lazily: `ActionEvent::subscriber()` panics when the configured
    /// `subs` count is already exhausted, and is a no-op channel when
    /// `subs == 0`.
    action_sub: Option<ActionSub>,
}

impl Default for BongoCatRenderer {
    fn default() -> Self {
        Self {
            fb: [0u8; FB_BYTES],
            anim: BongoAnimation::default(),
            anim_clock_ms: 0,
            last_real_ms: None,
            punch_until_ms: 0,
            fast: false,
            last_char: None,
            char_until_ms: 0,
            action_sub: None,
        }
    }
}

impl BongoCatRenderer {
    /// Drain pending `ActionEvent`s and remember the newest printable one.
    fn poll_typed_char(&mut self, now_ms: u64) {
        if self.action_sub.is_none() && !ActionEvent::PUBLISH_IS_NOOP {
            self.action_sub = Some(ActionEvent::subscriber());
        }
        let Some(sub) = self.action_sub.as_mut() else {
            return;
        };
        while let Some(event) = sub.try_next_message_pure() {
            if event.keyboard_event.pressed
                && let Some(ch) = action_char(event.action)
            {
                self.last_char = Some(ch);
                self.char_until_ms = now_ms.saturating_add(CHAR_HOLD_MS);
            }
        }
    }

    /// Advance the cat by the real elapsed time and switch between idle and
    /// punching. `BongoAnimation::update` resets the frame counter whenever a
    /// new mode is selected, so the punch always starts at frame 0.
    fn update_animation(&mut self, now_ms: u64) {
        let delta = self
            .last_real_ms
            .map(|last| now_ms.saturating_sub(last))
            .unwrap_or(0);
        self.last_real_ms = Some(now_ms);
        self.anim_clock_ms = self
            .anim_clock_ms
            .saturating_add(delta.saturating_mul(u64::from(ANIM_TIME_SCALE)));

        let punch = now_ms < self.punch_until_ms;
        if punch != self.fast {
            self.fast = punch;
            let mut state = DisplayState::default();
            state.wpm = if punch { PUNCH_WPM } else { 0 };
            let _ = self.anim.update(&state, StateDiff::WPM);
        }
        let _ = self.anim.tick(self.anim_clock_ms);
    }

    /// Pure drawing helper (associated fn, not `&self`): the caller already
    /// holds a mutable borrow of `self.fb`, so it must not borrow `self`.
    fn draw_lines(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        now_ms: u64,
        last_char: Option<char>,
        char_until_ms: u64,
    ) {
        // ---- line 1: BLE channel + last typed character ----
        let mut line = Line::new();
        #[cfg(feature = "_ble")]
        {
            let profile = ctx.connection.selected;
            if matches!(
                ctx.connection.selected_profile().state,
                rmk_types::ble::BleState::Inactive
            ) {
                line.push_str("USB");
            } else {
                line.push_str("BLE");
                line.push_decimal(profile);
            }
        }
        #[cfg(not(feature = "_ble"))]
        line.push_str("USB");

        if let Some(ch) = last_char
            && now_ms < char_until_ms
        {
            line.push_char(' ');
            line.push_char(ch);
        }
        let _ = FONT_5X7.draw(
            canvas,
            DPoint::new(TEXT_X, LINE1_Y),
            line.as_str(),
            BinaryColor::On,
        );

        // ---- line 2: left / right half battery ----
        let mut line = Line::new();
        line.push_str("L:");
        push_battery(
            &mut line,
            ctx.peripheral_batteries
                .first()
                .map(|event| &event.0),
        );
        line.push_str(" R:");
        push_battery(
            &mut line,
            ctx.peripheral_batteries
                .get(1)
                .map(|event| &event.0),
        );
        let _ = FONT_5X7.draw(
            canvas,
            DPoint::new(TEXT_X, LINE2_Y),
            line.as_str(),
            BinaryColor::On,
        );

        // ---- line 3: current layer ----
        let mut line = Line::new();
        line.push_str("LAYER ");
        line.push_decimal(ctx.layer);
        let _ = FONT_5X7.draw(
            canvas,
            DPoint::new(TEXT_X, LINE3_Y),
            line.as_str(),
            BinaryColor::On,
        );
    }
}

impl DisplayRenderer<BinaryColor> for BongoCatRenderer {
    async fn render<D: DrawTarget<Color = BinaryColor>>(
        &mut self,
        ctx: &RenderContext,
        target: &mut D,
    ) {
        let now_ms = Instant::now().as_millis();

        // One key press = one punch window. `key_press_latch` is cleared by
        // RMK after each render, so this fires exactly once per press even if
        // the key was released before the render ran.
        if ctx.key_press_latch {
            self.punch_until_ms = now_ms.saturating_add(PUNCH_MS);
        }

        self.poll_typed_char(now_ms);
        self.update_animation(now_ms);

        // ---- draw the whole frame into the local framebuffer ----
        let cat = DRect::new(DPoint::new(CAT_X, CAT_Y), DSize::new(56, 32));
        let anim_state = DisplayState::default();
        {
            let mut canvas = PageCanvas { buf: &mut self.fb };
            let _ = canvas.clear(BinaryColor::Off);
            Self::draw_lines(&mut canvas, ctx, now_ms, self.last_char, self.char_until_ms);
            let _ = self.anim.draw(&mut canvas, cat, &anim_state);
        }

        // ---- blit: page-major LSB-top -> embedded-graphics pixels ----
        // `ImageRaw` cannot be used: it is row-major with MSB-first bytes,
        // while both our buffer and the SSD1306 driver target are page-major
        // with the top row in bit 0.
        const BATCH: usize = 256;
        let mut batch: [Pixel<BinaryColor>; BATCH] =
            [Pixel(Point::zero(), BinaryColor::Off); BATCH];
        let mut idx: usize = 0;
        for y in 0..SCREEN_H as i32 {
            for x in 0..SCREEN_W as i32 {
                let on = self.fb[((y / 8) * SCREEN_W as i32 + x) as usize]
                    & (1u8 << (y % 8))
                    != 0;
                batch[idx] = Pixel(
                    Point::new(x, y),
                    if on { BinaryColor::On } else { BinaryColor::Off },
                );
                idx += 1;
                if idx == BATCH {
                    let _ = target.draw_iter(batch.iter().copied());
                    idx = 0;
                }
            }
        }
        if idx > 0 {
            let _ = target.draw_iter(batch[..idx].iter().copied());
        }
    }
}
