//! Toykit v2 dongle OLED UI — multi-theme renderer.
//!
//! Layout (128x32 SSD1306 - 4 pages, so only 32 px of height). Every theme owns
//! the whole screen; the renderer draws into its own page-major 1-bpp
//! framebuffer and blits it into RMK's `DrawTarget`, so no other scene widget
//! can overwrite a cell.
//!
//! Four themes, cycled by a key on the keyboard (see [`USER_THEME_NEXT`]):
//!
//! ```text
//!  BONGO                COMPACT              BARS                 FOCUS
//!  BLE0 A     +-----+   BLE0 A      | | |    BLE0 A               BLE0      L87 R92
//!  L:87% R:92%| cat |   L:87% R:92% | | |    [====]  [===]        A
//!  LAYER 1    +-----+   LAYER 1     | | |    L 87%   R 92%        LAYER 1
//!                                       LAYER 1
//! ```
//!
//! * `BONGO`   - three text lines + the bongo-cat animation (from the photos).
//! * `COMPACT` - the same text, but the right side shows two vertical battery
//!   bars instead of the cat.
//! * `BARS`    - horizontal battery bars with their percentage under each bar.
//! * `FOCUS`   - almost blank: the last typed character in the middle, channel
//!   and battery as small text on the top line.
//!
//! Line 1 always shows the active BLE channel (`BLE0` / `BLE1` / `BLE2`, `USB`
//! when BLE is inactive) plus the character of the most recent key press, shown
//! for [`CHAR_HOLD_MS`]. Line 2 is the left / right half battery as a
//! percentage (`L:87% R:92%`, `--` until that half has reported), each read
//! from its own slot of `RenderContext::peripheral_batteries`. Line 3 is the
//! current keymap layer.
//!
//! Theme switching: `poll_events` also watches `ActionEvent` for
//! [`USER_THEME_NEXT`] / [`USER_THEME_PREV`], i.e. the `User9` / `User10`
//! keycodes configured in `keyboard.toml`. A switch shows a banner for
//! [`THEME_HINT_MS`] and then the new theme. The choice lives in RAM, so a
//! power cycle starts again at `BONGO`.
//!
//! Tuning knobs (all `const` at the top of this file):
//!   * [`ANIM_TIME_SCALE`] - how fast the cat plays its frames.
//!   * [`PUNCH_MS`]        - how long one key press keeps the cat punching.
//!   * [`CHAR_HOLD_MS`]    - how long the typed character stays on screen.
//!   * [`THEME_HINT_MS`]   - how long the theme name banner stays up.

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

/// How long (ms) the theme name banner stays on screen after a switch.
const THEME_HINT_MS: u64 = 1200;

/// WPM value fed to `BongoAnimation` while punching: anything >= 70 selects
/// `AnimationMode::Fast`.
const PUNCH_WPM: u16 = 80;

/// `User` key ids that switch the theme.
///
/// On a dongle build RMK already owns `User0..=User8`
/// (`0..=NUM_BLE_PROFILES-1` = pick that BLE profile, then `+0` next profile,
/// `+1` previous, `+2` clear bond, `+3` toggle USB/BLE, `+4` clear peer,
/// `+5` dongle profile), and every id without a handler is a silent no-op. So
/// themes start at 9 and never collide with the BLE keys.
const USER_THEME_NEXT: u8 = 9;
const USER_THEME_PREV: u8 = 10;

/// Subscriber for `ActionEvent`, which is the only RMK event that carries the
/// resolved `Action` (i.e. the keycode) rather than just a matrix position.
///
/// `keyboard.toml` must reserve a subscriber slot for it under
/// `[event.action]` (`subs = 1` or more). With the upstream default
/// (`subs = 0`) the publisher is optimised away entirely and this type is
/// never instantiated - see [`BongoCatRenderer::poll_events`].
type ActionSub = <ActionEvent as SubscribableEvent>::Subscriber;

/// The available dongle themes, in cycle order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Theme {
    Bongo,
    Compact,
    Bars,
    Focus,
}

const THEMES: [Theme; 4] = [Theme::Bongo, Theme::Compact, Theme::Bars, Theme::Focus];

impl Theme {
    /// Shown on the banner and used as the `THEME` argument in the docs.
    fn name(self) -> &'static str {
        match self {
            Theme::Bongo => "BONGO",
            Theme::Compact => "COMPACT",
            Theme::Bars => "BARS",
            Theme::Focus => "FOCUS",
        }
    }
}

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

/// `87%` / `--` from an already-extracted level.
fn push_battery_str(line: &mut Line, level: Option<u8>) {
    match level {
        Some(level) => {
            line.push_decimal(level);
            line.push_char('%');
        }
        None => line.push_str("--"),
    }
}

/// `87` without the percent sign, for the `FOCUS` status line.
fn push_battery_short(line: &mut Line, level: Option<u8>) {
    match level {
        Some(level) => line.push_decimal(level),
        None => line.push_str("--"),
    }
}

/// Battery level of one half, `None` when it has not reported yet.
fn battery_level(ctx: &RenderContext, index: usize) -> Option<u8> {
    match ctx.peripheral_batteries.get(index).map(|event| &event.0) {
        Some(BatteryStatus::Available {
            level: Some(level), ..
        }) => Some(*level),
        _ => None,
    }
}

/// Width in px of `text` in the 5x7 font (6 px per glyph minus the trailing gap).
fn text_width(text: &str) -> i16 {
    (text.chars().count() as i16) * 6 - 1
}

/// Draw `text` centred horizontally.
fn draw_centered(canvas: &mut PageCanvas<'_>, y: i16, text: &str) {
    let x = (SCREEN_W as i16 - text_width(text)) / 2;
    let _ = FONT_5X7.draw(canvas, DPoint::new(x, y), text, BinaryColor::On);
}

/// Draw `text` right-aligned to the right edge (with [`TEXT_X`] as margin).
fn draw_right(canvas: &mut PageCanvas<'_>, y: i16, text: &str) {
    let x = SCREEN_W as i16 - TEXT_X - text_width(text);
    let _ = FONT_5X7.draw(canvas, DPoint::new(x, y), text, BinaryColor::On);
}

/// 1 px rectangle outline.
fn draw_frame(canvas: &mut PageCanvas<'_>, x: i16, y: i16, w: i16, h: i16) {
    for dx in 0..w {
        let _ = canvas.draw_pixel(DPoint::new(x + dx, y), BinaryColor::On);
        let _ = canvas.draw_pixel(DPoint::new(x + dx, y + h - 1), BinaryColor::On);
    }
    for dy in 0..h {
        let _ = canvas.draw_pixel(DPoint::new(x, y + dy), BinaryColor::On);
        let _ = canvas.draw_pixel(DPoint::new(x + w - 1, y + dy), BinaryColor::On);
    }
}

/// Vertical battery bar: outline plus a fill growing from the bottom.
fn draw_vbar(canvas: &mut PageCanvas<'_>, x: i16, y: i16, w: i16, h: i16, level: Option<u8>) {
    draw_frame(canvas, x, y, w, h);
    let Some(level) = level else { return };
    let inner_h = h - 2;
    let filled = (i32::from(level) * i32::from(inner_h) / 100) as i16;
    for dy in 0..filled {
        for dx in 1..w - 1 {
            let _ = canvas.draw_pixel(DPoint::new(x + dx, y + inner_h - dy), BinaryColor::On);
        }
    }
}

/// Horizontal battery bar: outline plus a fill growing from the left.
fn draw_hbar(canvas: &mut PageCanvas<'_>, x: i16, y: i16, w: i16, h: i16, level: Option<u8>) {
    draw_frame(canvas, x, y, w, h);
    let Some(level) = level else { return };
    let inner_w = w - 2;
    let filled = (i32::from(level) * i32::from(inner_w) / 100) as i16;
    for dx in 0..filled {
        for dy in 1..h - 1 {
            let _ = canvas.draw_pixel(DPoint::new(x + 1 + dx, y + dy), BinaryColor::On);
        }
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
    /// Index into [`THEMES`].
    theme_idx: usize,
    /// While `now < theme_hint_until_ms` the banner replaces the normal UI.
    theme_hint_until_ms: u64,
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
            theme_idx: 0,
            theme_hint_until_ms: 0,
        }
    }
}

impl BongoCatRenderer {
    /// Drain pending `ActionEvent`s: switch the theme on `User9` / `User10`,
    /// remember the newest printable key otherwise.
    ///
    /// The queue is drained into locals first: `sub` holds a `&mut` borrow of
    /// `self.action_sub`, so `self` cannot be touched until it is dropped.
    fn poll_events(&mut self, now_ms: u64) {
        if self.action_sub.is_none() && !ActionEvent::PUBLISH_IS_NOOP {
            self.action_sub = Some(ActionEvent::subscriber());
        }
        let mut steps: isize = 0;
        let mut new_char: Option<char> = None;
        if let Some(sub) = self.action_sub.as_mut() {
            while let Some(event) = sub.try_next_message_pure() {
                // User keys act on press only, so one tap does not switch twice.
                if !event.keyboard_event.pressed {
                    continue;
                }
                match event.action {
                    Action::User(USER_THEME_NEXT) => steps += 1,
                    Action::User(USER_THEME_PREV) => steps -= 1,
                    action => {
                        if let Some(ch) = action_char(action) {
                            new_char = Some(ch);
                        }
                    }
                }
            }
        }

        if let Some(ch) = new_char {
            self.last_char = Some(ch);
            self.char_until_ms = now_ms.saturating_add(CHAR_HOLD_MS);
        }
        if steps != 0 {
            self.step_theme(steps, now_ms);
        }
    }

    /// Move `delta` themes along the cycle and show the banner.
    fn step_theme(&mut self, delta: isize, now_ms: u64) {
        let count = THEMES.len() as isize;
        let next = (self.theme_idx as isize + delta).rem_euclid(count);
        self.theme_idx = next as usize;
        self.theme_hint_until_ms = now_ms.saturating_add(THEME_HINT_MS);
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

    /// Line 1 buffer: `BLE0` / `USB`, optionally plus the held character.
    fn channel_line(ctx: &RenderContext, last_char: Option<char>, show_char: bool) -> Line {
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

        if show_char && let Some(ch) = last_char {
            line.push_char(' ');
            line.push_char(ch);
        }
        line
    }

    /// Line 2 buffer: `L:87% R:92%`.
    fn battery_line(ctx: &RenderContext) -> Line {
        let mut line = Line::new();
        line.push_str("L:");
        push_battery(
            &mut line,
            ctx.peripheral_batteries.first().map(|event| &event.0),
        );
        line.push_str(" R:");
        push_battery(
            &mut line,
            ctx.peripheral_batteries.get(1).map(|event| &event.0),
        );
        line
    }

    /// Line 3 buffer: `LAYER 1`.
    fn layer_line(ctx: &RenderContext) -> Line {
        let mut line = Line::new();
        line.push_str("LAYER ");
        line.push_decimal(ctx.layer);
        line
    }

    fn draw_text_line(canvas: &mut PageCanvas<'_>, y: i16, line: &Line) {
        let _ = FONT_5X7.draw(
            canvas,
            DPoint::new(TEXT_X, y),
            line.as_str(),
            BinaryColor::On,
        );
    }

    /// `BONGO`: three lines on the left, the cat is drawn by `render`.
    fn draw_bongo(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        last_char: Option<char>,
        show_char: bool,
    ) {
        Self::draw_text_line(
            canvas,
            LINE1_Y,
            &Self::channel_line(ctx, last_char, show_char),
        );
        Self::draw_text_line(canvas, LINE2_Y, &Self::battery_line(ctx));
        Self::draw_text_line(canvas, LINE3_Y, &Self::layer_line(ctx));
    }

    /// `COMPACT`: same text, two vertical battery bars on the right.
    fn draw_compact(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        last_char: Option<char>,
        show_char: bool,
    ) {
        Self::draw_text_line(
            canvas,
            LINE1_Y,
            &Self::channel_line(ctx, last_char, show_char),
        );
        Self::draw_text_line(canvas, LINE2_Y, &Self::battery_line(ctx));
        Self::draw_text_line(canvas, LINE3_Y, &Self::layer_line(ctx));
        draw_vbar(canvas, 104, 2, 9, 28, battery_level(ctx, 0));
        draw_vbar(canvas, 117, 2, 9, 28, battery_level(ctx, 1));
    }

    /// `BARS`: horizontal bars with the percentage under each half.
    fn draw_bars(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        last_char: Option<char>,
        show_char: bool,
    ) {
        Self::draw_text_line(canvas, 0, &Self::channel_line(ctx, last_char, show_char));

        let left = battery_level(ctx, 0);
        let right = battery_level(ctx, 1);
        draw_hbar(canvas, 2, 9, 60, 5, left);
        draw_hbar(canvas, 66, 9, 60, 5, right);

        let mut line = Line::new();
        line.push_str("L ");
        push_battery_str(&mut line, left);
        let _ = FONT_5X7.draw(canvas, DPoint::new(2, 16), line.as_str(), BinaryColor::On);

        let mut line = Line::new();
        line.push_str("R ");
        push_battery_str(&mut line, right);
        let _ = FONT_5X7.draw(canvas, DPoint::new(66, 16), line.as_str(), BinaryColor::On);

        Self::draw_text_line(canvas, 24, &Self::layer_line(ctx));
    }

    /// `FOCUS`: channel + battery on the top line, the last key in the middle,
    /// layer on the bottom line.
    fn draw_focus(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        last_char: Option<char>,
        show_char: bool,
    ) {
        Self::draw_text_line(canvas, 0, &Self::channel_line(ctx, last_char, false));

        let mut status = Line::new();
        status.push_char('L');
        push_battery_short(&mut status, battery_level(ctx, 0));
        status.push_char(' ');
        status.push_char('R');
        push_battery_short(&mut status, battery_level(ctx, 1));
        draw_right(canvas, 0, status.as_str());

        let mut centre = Line::new();
        match last_char.filter(|_| show_char) {
            Some(ch) => centre.push_char(ch),
            None => centre.push_str("-"),
        }
        draw_centered(canvas, 12, centre.as_str());

        let layer = Self::layer_line(ctx);
        draw_centered(canvas, 24, layer.as_str());
    }

    /// Theme banner: `THEME` over the theme name.
    fn draw_hint(canvas: &mut PageCanvas<'_>, theme: Theme) {
        draw_centered(canvas, 4, "THEME");
        draw_centered(canvas, 18, theme.name());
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

        self.poll_events(now_ms);
        self.update_animation(now_ms);

        let theme = THEMES[self.theme_idx.min(THEMES.len() - 1)];
        let show_char = now_ms < self.char_until_ms;
        let hint = now_ms < self.theme_hint_until_ms;
        let last_char = self.last_char;

        // ---- draw the whole frame into the local framebuffer ----
        let cat = DRect::new(DPoint::new(CAT_X, CAT_Y), DSize::new(56, 32));
        let anim_state = DisplayState::default();
        let anim = &mut self.anim;
        {
            let mut canvas = PageCanvas { buf: &mut self.fb };
            let _ = canvas.clear(BinaryColor::Off);
            if hint {
                Self::draw_hint(&mut canvas, theme);
            } else {
                match theme {
                    Theme::Bongo => {
                        Self::draw_bongo(&mut canvas, ctx, last_char, show_char);
                        let _ = anim.draw(&mut canvas, cat, &anim_state);
                    }
                    Theme::Compact => Self::draw_compact(&mut canvas, ctx, last_char, show_char),
                    Theme::Bars => Self::draw_bars(&mut canvas, ctx, last_char, show_char),
                    Theme::Focus => Self::draw_focus(&mut canvas, ctx, last_char, show_char),
                }
            }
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
