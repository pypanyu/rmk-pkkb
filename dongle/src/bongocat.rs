//! Toykit v2 dongle OLED UI — multi-theme renderer.
//!
//! Layout (128x32 SSD1306 - 4 pages, so only 32 px of height). Every theme owns
//! the whole screen; the renderer draws into its own page-major 1-bpp
//! framebuffer and blits it into RMK's `DrawTarget`, so no other scene widget
//! can overwrite a cell.
//!
//! Five themes, cycled by a key on the keyboard (see [`USER_THEME_NEXT`]):
//!
//! ```text
//!  BONGO                     FOCUS
//!  BLE0 A     +-----+        BLE0           L87 R92
//!  L:87% R:92%| cat |                         A
//!  LAYER 1    +-----+        LAYER 1
//!
//!  MODERN
//!  [==] L96      (LAYER 1)      R93 [==]
//!  --------------------------------------
//!  QWERTY_                                <- 5x7 at 2x
//!
//!  PIKACHU                   GAMEBOY
//!  L 88% [==]  KE            +-+   L 80% [==]  (A)(B)
//!  LAYER 0     Y|            <^>   LVL 0   |GB|  ||
//!  R 92% [==]                v v   BASE    (A)(B)
//! ```
//!
//! * `BONGO`   - three text lines + the bongo-cat animation (from the photos).
//! * `FOCUS`   - almost blank: the last typed character in the middle, channel
//!   and battery as small text on the top line.
//! * `MODERN`  - battery icons, a centred `LAYER` capsule, a separator line and
//!   a double-height typed character echo with state machine (link / low
//!   battery / idle cat / typing).
//! * `PIKACHU` - static: Pikachu head on the left, `L` / `LAYER` / `R` column
//!   in the middle, and a live typed-letter echo (5x7 at 2x, 3 chars per row,
//!   2 rows) filling the right-hand area.
//! * `GAMEBOY` - D-pad, hearts and a handheld console; press a key and it turns
//!   into a score screen (`+1 COIN` / `WPM` / `+100 XP`).
//!
//! dongle-receiver context (this crate is the `rmk::dongle` USB receiver, NOT a
//! split central): the OLED is driven by the events the keyboard forwards over
//! the dongle link, so `RenderContext` is read as follows:
//!
//! * Line 1 shows the dongle link state — `2.4G` while the keyboard is linked
//!   (`DongleState::Connected`), `PAIR` during the pairing window, `WAIT` while
//!   searching — plus the character of the most recent key press, shown for
//!   [`CHAR_HOLD_MS`].
//! * Line 2 is the left / right half battery as a percentage (`L:87% R:92%`,
//!   `--` until that half has reported): the left (central) half arrives as
//!   `DongleEvent::Battery` -> `RenderContext::battery`, the right half as
//!   `DongleEvent::PeripheralBattery` -> `RenderContext::peripheral_batteries[0]`.
//! * Line 3 is the current keymap layer.
//!
//! The dongle never receives `KeyboardEvent` (`ctx.key_press_latch` stays
//! false), so the punch window / last-key time is driven from the forwarded
//! `ActionEvent` stream inside `poll_events`.
//!
//! Theme switching: `poll_events` also watches `ActionEvent` for
//! [`USER_THEME_NEXT`] / [`USER_THEME_PREV`], i.e. the `User9` / `User10`
//! keycodes configured in `keyboard.toml`. A switch shows a banner for
//! [`THEME_HINT_MS`] and then the new theme. The choice is written to RMK's
//! flash storage (the board-defined user-data slot [`THEME_SLOT`]) on every
//! switch and read back on the first frame after boot, so unplugging and
//! replugging the dongle comes back on the last theme used.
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
use rmk::types::battery::BatteryStatus;
use rmk::event::DongleState;

/// OLED resolution of the dongle panel (SSD1306 128x32, see `main.rs`).
/// The panel is 128x32, so `FB_BYTES` is 512 (4 pages), not 1024.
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

/// RMK flash user-data slot holding the last selected theme index (one byte).
///
/// These slots are board-defined (`rmk::storage::store_user_data` /
/// `read_user_data`); RMK only keeps them in the same keymap storage map and
/// never interprets their content. `[storage] enabled = true` in
/// `keyboard.toml` is what makes the storage task (and the flash write) exist.
const THEME_SLOT: u8 = 0;

/// How long (ms) the first frame waits for the storage task to answer the
/// persisted-theme read before giving up and keeping the default theme. The
/// answer normally lands in the same executor tick; this only guards against
/// the storage task never running, so the UI never hangs on boot.
const THEME_READ_TIMEOUT_MS: u64 = 200;

/// `MODERN` theme tuning (the dashboard layout: battery icons + layer capsule
/// on top, one huge line of input underneath).
///
/// * typed buffer: 9 chars x 12 px = 108 px, plus a 6 px cursor = 114 px, which
///   fits the 124 px available from `BIG_X = 2`.
/// * the big line is the 5x7 font at 2x, i.e. 10x14 glyphs on 12 px advance.
/// * `LOW_BATTERY_PCT` switches the big line to the warning state.
/// * `IDLE_CAT_MS` switches it to the cat face when nothing is typed for a while.
const TYPED_CAP: usize = 9;
const BIG_SCALE: i16 = 2;
const BIG_X: i16 = 2;
const BIG_Y: i16 = 13;
const BIG_CHAR_W: i16 = 12;
const CURSOR_BLINK_MS: u64 = 500;
const LOW_BATTERY_PCT: u8 = 20;
const IDLE_CAT_MS: u64 = 8_000;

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
    Focus,
    /// Dashboard layout: battery icons + layer capsule + separator + one huge
    /// line of typed input (also drives the low-battery / connecting / idle
    /// cat states).
    Modern,
    /// Static Pikachu head + `L` / `LAYER` / `R` column + a live 2x echo of
    /// the last six typed characters on the right.
    Pikachu,
    /// Game Boy handheld: D-pad, hearts, console sprite, A/B buttons.
    /// Holding a key scores `+1 COIN` / `+100 XP`.
    Gameboy,
}

const THEMES: [Theme; 5] = [
    Theme::Bongo,
    Theme::Focus,
    Theme::Modern,
    Theme::Pikachu,
    Theme::Gameboy,
];

impl Theme {
    /// Shown on the banner and used as the `THEME` argument in the docs.
    fn name(self) -> &'static str {
        match self {
            Theme::Bongo => "BONGO",
            Theme::Focus => "FOCUS",
            Theme::Modern => "MODERN",
            Theme::Pikachu => "PIKACHU",
            Theme::Gameboy => "GAMEBOY",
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

/// Draws into the same page buffer but magnifies every pixel into a
/// `scale` x `scale` block, offset by (`ox`, `oy`). That is how the 5x7 font
/// becomes the `MODERN` theme's 10x14 "big line" without a second font table.
struct Zoom<'a, 'b> {
    inner: &'a mut PageCanvas<'b>,
    scale: i16,
    ox: i16,
    oy: i16,
}

impl Canvas for Zoom<'_, '_> {
    type Color = BinaryColor;

    fn size(&self) -> DSize {
        self.inner.size()
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), CanvasError> {
        self.inner.clear(color)
    }

    fn draw_pixel(&mut self, point: DPoint, color: Self::Color) -> Result<(), CanvasError> {
        for dy in 0..self.scale {
            for dx in 0..self.scale {
                let x = self.ox + point.x * self.scale + dx;
                let y = self.oy + point.y * self.scale + dy;
                self.inner.draw_pixel(DPoint::new(x, y), color)?;
            }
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

/// 16x12 cat face for the `MODERN` theme's idle state ('#' = lit pixel).
const CAT_FACE: [&str; 12] = [
    "..#..........#..",
    "..##........##..",
    "..###......###..",
    "..############..",
    ".#............#.",
    "#...##....##...#",
    "#...##....##...#",
    "#......##......#",
    "#.....#..#.....#",
    ".#....####....#.",
    "..############..",
    ".....#....#.....",
];

/// 7x6 heart, drawn either side of [`CAT_FACE`].
const HEART: [&str; 6] = [
    ".##.##.",
    "#######",
    "#######",
    ".#####.",
    "..###..",
    "...#...",
];

/// 32x27 Pikachu head traced from the reference art ('#' = lit pixel).
const PIKA: [&str; 27] = [
    "###..........................###",
    "#.###......................###.#",
    "#...##....................##...#",
    "#...###..................###...#",
    "##..####................####..#.",
    ".#..#####..............#####..#.",
    ".#.######.............######.##.",
    "..########............########..",
    "...##########################...",
    "....########################....",
    ".....######################.....",
    ".......#################........",
    ".......##################.......",
    ".......##################.......",
    "......###################.......",
    "......####...########...##......",
    "......####...########...##......",
    "......####...########...##......",
    "........#################.......",
    "........########.########.......",
    "......####################......",
    "......#########..#########......",
    "......########.##.########......",
    ".......##################.......",
    "........################........",
    ".........##############.........",
    "...........#########............",
];

/// 20x28 Game Boy handheld for the `GAMEBOY` theme.
const GB: [&str; 28] = [
    ".##################.",
    "#..................#",
    "#..................#",
    "#..##############..#",
    "#..#............#..#",
    "#..#.##.........#..#",
    "#..#.#..........#..#",
    "#..#............#..#",
    "#..#............#..#",
    "#..#............#..#",
    "#..#............#..#",
    "#..#............#..#",
    "#..#............#..#",
    "#..##############..#",
    "#..................#",
    "#....##............#",
    "#....##............#",
    "#..######....###...#",
    "#..######....###...#",
    "#..######....###...#",
    "#....##............#",
    "#....##.........####",
    "#...............####",
    "#...............####",
    "#..................#",
    "#...........#.#.#..#",
    "#..................#",
    ".##################.",
];

/// 15x15 D-pad, drawn at the top-left of `GAMEBOY`.
const DPAD: [&str; 15] = [
    ".....#####.....",
    ".....#####.....",
    ".....#####.....",
    ".....#####.....",
    ".....#####.....",
    "###############",
    "###############",
    "#######.#######",
    "###############",
    "###############",
    ".....#####.....",
    ".....#####.....",
    ".....#####.....",
    ".....#####.....",
    ".....#####.....",
];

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

/// Battery status of one half as seen from the dongle receiver:
///   * index 0 = left half (keyboard central, forwarded as `DongleEvent::Battery`
///     and published as `BatteryStatusEvent` -> `ctx.battery`);
///   * index 1 = right half (peripheral 0, `DongleEvent::PeripheralBattery` ->
///     `ctx.peripheral_batteries[0]`; the array has `NUM_SPLIT_PERIPHERALS = 1` slots).
fn half_battery(ctx: &RenderContext, index: usize) -> Option<&BatteryStatus> {
    if index == 0 {
        Some(&ctx.battery.0)
    } else {
        ctx.peripheral_batteries.first().map(|event| &event.0)
    }
}

/// Battery level of one half, `None` when it has not reported yet.
fn battery_level(ctx: &RenderContext, index: usize) -> Option<u8> {
    match half_battery(ctx, index) {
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

/// Horizontal battery icon for the `MODERN` status row: 8x6 body + 1 px cap on
/// the right, filled from the left by `level`. 8 px keeps the outline readable
/// even at 96-100 %, where a 6 px body would fill up solid.
fn draw_battery_icon(canvas: &mut PageCanvas<'_>, x: i16, y: i16, level: Option<u8>) {
    draw_frame(canvas, x, y, 8, 6);
    for dy in 0..2 {
        let _ = canvas.draw_pixel(DPoint::new(x + 8, y + 2 + dy), BinaryColor::On);
    }
    let Some(level) = level else { return };
    let filled = (i32::from(level.min(100)) * 6 / 100) as i16;
    for dx in 0..filled {
        for dy in 1..5 {
            let _ = canvas.draw_pixel(DPoint::new(x + 1 + dx, y + dy), BinaryColor::On);
        }
    }
}

/// Rounded capsule with centred text, used for the layer badge.
fn draw_capsule(canvas: &mut PageCanvas<'_>, text: &str) {
    let text_w = text_width(text);
    // 6 px padding each side keeps the first/last glyph clear of the outline,
    // which is otherwise unreadable in a 5x7 font.
    let w = text_w + 12;
    let h = 9;
    let x = (SCREEN_W as i16 - w) / 2;
    let y = 0;
    draw_frame(canvas, x, y, w, h);
    // Soften the four corners into a capsule silhouette.
    for corner in [
        (x, y),
        (x + w - 1, y),
        (x, y + h - 1),
        (x + w - 1, y + h - 1),
    ] {
        let _ = canvas.draw_pixel(DPoint::new(corner.0, corner.1), BinaryColor::Off);
    }
    let _ = FONT_5X7.draw(canvas, DPoint::new(x + 6, y + 1), text, BinaryColor::On);
}

/// Warning triangle (11x10) for the low-battery state.
fn draw_warn(canvas: &mut PageCanvas<'_>, x: i16, y: i16) {
    for row in 0..10i16 {
        let span = (row * 5) / 9;
        let _ = canvas.draw_pixel(DPoint::new(x + 5 - span, y + row), BinaryColor::On);
        let _ = canvas.draw_pixel(DPoint::new(x + 5 + span, y + row), BinaryColor::On);
    }
    for dx in 0..11 {
        let _ = canvas.draw_pixel(DPoint::new(x + dx, y + 9), BinaryColor::On);
    }
    // Exclamation mark: stem + dot.
    for dy in 0..5 {
        let _ = canvas.draw_pixel(DPoint::new(x + 5, y + 2 + dy), BinaryColor::On);
    }
    let _ = canvas.draw_pixel(DPoint::new(x + 5, y + 8), BinaryColor::On);
}

/// 1 px circle outline (midpoint algorithm), used for the `GAMEBOY` A/B keys.
fn draw_circle(canvas: &mut PageCanvas<'_>, cx: i16, cy: i16, r: i16) {
    let (mut x, mut y, mut err) = (r, 0i16, 1 - r);
    while x >= y {
        for (dx, dy) in [
            (x, y),
            (y, x),
            (-x, y),
            (-y, x),
            (-x, -y),
            (-y, -x),
            (x, -y),
            (y, -x),
        ] {
            let _ = canvas.draw_pixel(DPoint::new(cx + dx, cy + dy), BinaryColor::On);
        }
        y += 1;
        if err < 0 {
            err += 2 * y + 1;
        } else {
            x -= 1;
            err += 2 * (y - x) + 1;
        }
    }
}

/// Draw an ASCII-art sprite ('#' = lit pixel).
fn draw_sprite(canvas: &mut PageCanvas<'_>, x: i16, y: i16, rows: &[&str]) {
    for (dy, row) in rows.iter().enumerate() {
        for (dx, ch) in row.chars().enumerate() {
            if ch == '#' {
                let _ = canvas.draw_pixel(
                    DPoint::new(x + dx as i16, y + dy as i16),
                    BinaryColor::On,
                );
            }
        }
    }
}

/// The `MODERN` big line: the 5x7 font drawn at [`BIG_SCALE`].
fn draw_big(canvas: &mut PageCanvas<'_>, x: i16, y: i16, text: &str) {
    let mut zoom = Zoom {
        inner: canvas,
        scale: BIG_SCALE,
        ox: x,
        oy: y,
    };
    let _ = FONT_5X7.draw(&mut zoom, DPoint::new(0, 0), text, BinaryColor::On);
}

/// Width in px of `text` on the big line.
fn big_width(chars: usize) -> i16 {
    (chars as i16) * BIG_CHAR_W - BIG_SCALE
}

/// `PIKACHU` right-hand typed-letter echo: the newest six characters of the
/// typed buffer, drawn in the `MODERN` big font (5x7 at 2x), three per row on
/// two rows, with a steady caret after the newest slot. The panel covers
/// x = 89..127, y = 1..31 - the area the old bolt / pokeball artwork used.
/// Older characters scroll off; the theme stays static (no blink, no swap).
fn draw_typed_panel(canvas: &mut PageCanvas<'_>, typed: &str) {
    const PANEL_X: i16 = 89;
    const ROWS_Y: [i16; 2] = [1, 17];
    const PER_ROW: usize = 3;
    const TYPED_SLOTS: usize = PER_ROW * 2;
    const CARET_W: i16 = 2;
    const GLYPH_H: i16 = 7 * BIG_SCALE;

    let mut slots = [' '; TYPED_SLOTS];
    let mut count = 0usize;
    let skip = typed.chars().count().saturating_sub(TYPED_SLOTS);
    for ch in typed.chars().skip(skip) {
        if count < TYPED_SLOTS {
            slots[count] = ch;
            count += 1;
        }
    }

    for (i, ch) in slots[..count].iter().enumerate() {
        let row = i / PER_ROW;
        let col = i % PER_ROW;
        let x = PANEL_X + col as i16 * BIG_CHAR_W;
        let mut buf = [0u8; 4];
        draw_big(canvas, x, ROWS_Y[row], ch.encode_utf8(&mut buf));
    }

    // Caret: at the next free slot, or just right of the last slot on the
    // bottom row once the panel is full. Steady on purpose - the theme is
    // static, so nothing on screen animates.
    let (row, col) = if count < TYPED_SLOTS {
        (count / PER_ROW, count % PER_ROW)
    } else {
        (1, PER_ROW)
    };
    let cx = PANEL_X + col as i16 * BIG_CHAR_W;
    let cy = ROWS_Y[row];
    for dy in 0..GLYPH_H {
        for dx in 0..CARET_W {
            let _ = canvas.draw_pixel(DPoint::new(cx + dx, cy + dy), BinaryColor::On);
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
    /// The persisted theme has not been read back from flash yet. Cleared on
    /// the first frame (or as soon as the user picks a theme explicitly).
    theme_restore_pending: bool,
    /// A theme switch happened since the last flash write.
    theme_dirty: bool,
    /// While `now < theme_hint_until_ms` the banner replaces the normal UI.
    theme_hint_until_ms: u64,
    /// Last [`TYPED_CAP`] printable characters, for the `MODERN` big line.
    typed: [u8; TYPED_CAP],
    typed_len: usize,
    /// When the last printable key arrived, for the idle cat face.
    last_key_ms: u64,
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
            theme_restore_pending: true,
            theme_dirty: false,
            theme_hint_until_ms: 0,
            typed: [0u8; TYPED_CAP],
            typed_len: 0,
            last_key_ms: 0,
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
        let mut pressed = false;
        if let Some(sub) = self.action_sub.as_mut() {
            while let Some(event) = sub.try_next_message_pure() {
                // User keys act on press only, so one tap does not switch twice.
                if !event.keyboard_event.pressed {
                    continue;
                }
                // The dongle never receives `KeyboardEvent`, so `ctx.key_press_latch`
                // stays false here. One forwarded press event = one punch window.
                pressed = true;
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

        if pressed {
            self.punch_until_ms = now_ms.saturating_add(PUNCH_MS);
            self.last_key_ms = now_ms;
        }
        if let Some(ch) = new_char {
            self.last_char = Some(ch);
            self.char_until_ms = now_ms.saturating_add(CHAR_HOLD_MS);
            self.last_key_ms = now_ms;
            self.push_typed(ch);
        }
        if steps != 0 {
            self.step_theme(steps, now_ms);
        }
    }

    /// Append one character to the `MODERN` big line, shifting left when full.
    fn push_typed(&mut self, ch: char) {
        if !ch.is_ascii_graphic() && ch != ' ' {
            return;
        }
        if self.typed_len == TYPED_CAP {
            self.typed.copy_within(1.., 0);
            self.typed_len -= 1;
        }
        self.typed[self.typed_len] = ch as u8;
        self.typed_len += 1;
    }

    /// The `MODERN` big line content.
    fn typed_str(&self) -> &str {
        core::str::from_utf8(&self.typed[..self.typed_len]).unwrap_or("")
    }

    /// Move `delta` themes along the cycle and show the banner.
    fn step_theme(&mut self, delta: isize, now_ms: u64) {
        let count = THEMES.len() as isize;
        let next = (self.theme_idx as isize + delta).rem_euclid(count);
        self.theme_idx = next as usize;
        self.theme_hint_until_ms = now_ms.saturating_add(THEME_HINT_MS);
        // The user made an explicit choice: it wins over any pending flash
        // read and is written back to flash on this frame.
        self.theme_restore_pending = false;
        self.theme_dirty = true;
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

    /// Short label for the dongle's 2.4G link to the keyboard.
    ///
    /// On the dongle receiver there are no host profiles, so `ctx.connection`
    /// is meaningless here; RMK tracks the BLE link to the keyboard (dongle
    /// profile) in `ctx.dongle_state` instead.
    fn link_label(ctx: &RenderContext) -> &'static str {
        #[cfg(feature = "dongle")]
        match ctx.dongle_state {
            DongleState::Connected => "2.4G",
            DongleState::Pairing => "PAIR",
            DongleState::Searching => "WAIT",
        }
        #[cfg(not(feature = "dongle"))]
        {
            let _ = ctx;
            "USB"
        }
    }

    /// Line 1 buffer: `2.4G` / `PAIR` / `WAIT` (dongle link state), optionally
    /// plus the character of the most recent key press.
    fn channel_line(ctx: &RenderContext, last_char: Option<char>, show_char: bool) -> Line {
        let mut line = Line::new();
        line.push_str(Self::link_label(ctx));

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
        push_battery(&mut line, half_battery(ctx, 0));
        line.push_str(" R:");
        push_battery(&mut line, half_battery(ctx, 1));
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

    /// `MODERN`: dashboard layout.
    ///
    /// ```text
    /// [==] L96      (LAYER 2)      R93 [==]
    /// --------------------------------------
    /// QWERTY_                        <- 5x7 at 2x, 9 chars + blinking cursor
    /// ```
    ///
    /// Battery numbers drop the `%` on purpose: `L100%` + a centred capsule +
    /// `R100%` + two icons does not fit in 128 px.
    ///
    /// The big line carries the state:
    /// * BLE profile advertising -> `CONNECT` + animated dots;
    /// * either half <= `LOW_BATTERY_PCT` -> warning triangle + `LOW POWER`;
    /// * no printable key for `IDLE_CAT_MS` -> cat face flanked by hearts;
    /// * otherwise -> the typed buffer + a blinking cursor.
    fn draw_modern(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        typed: &str,
        now_ms: u64,
        idle: bool,
    ) {
        let left = battery_level(ctx, 0);
        let right = battery_level(ctx, 1);

        // ---- status row: [==] L96 (LAYER n) R93 [==] ----
        // No vertical separators: on 128 px they crowd the capsule, and the
        // battery icons already delimit the row visually.
        draw_battery_icon(canvas, 0, 1, left);
        let mut l = Line::new();
        l.push_char('L');
        push_battery_short(&mut l, left);
        let _ = FONT_5X7.draw(canvas, DPoint::new(11, 1), l.as_str(), BinaryColor::On);

        let mut layer = Line::new();
        layer.push_str("LAYER ");
        layer.push_decimal(ctx.layer);
        draw_capsule(canvas, layer.as_str());

        let mut r = Line::new();
        r.push_char('R');
        push_battery_short(&mut r, right);
        let rw = text_width(r.as_str());
        let _ = FONT_5X7.draw(
            canvas,
            DPoint::new(116 - rw, 1),
            r.as_str(),
            BinaryColor::On,
        );
        draw_battery_icon(canvas, 119, 1, right);

        // ---- separator ----
        for x in 0..SCREEN_W as i16 {
            let _ = canvas.draw_pixel(DPoint::new(x, 10), BinaryColor::On);
        }

        // ---- big line ----
        // On the dongle receiver "connecting" = the keyboard is not linked yet
        // (Searching / Pairing); once linked the big line goes back to the idle
        // cat / typed buffer.
        #[cfg(feature = "dongle")]
        let connecting = !matches!(ctx.dongle_state, DongleState::Connected);
        #[cfg(not(feature = "dongle"))]
        let connecting = false;

        let low_power = matches!(left, Some(level) if level <= LOW_BATTERY_PCT)
            || matches!(right, Some(level) if level <= LOW_BATTERY_PCT);

        if connecting {
            draw_big(canvas, 4, BIG_Y, "CONNECT");
            // 1..3 dots cycling at 400 ms, like the reference "CONNECTING...".
            let dots = ((now_ms / 400) % 4).min(3) as i16;
            for i in 0..dots {
                let x = 4 + big_width(7) + 4 + i * 7;
                for dx in 0..4 {
                    for dy in 0..4 {
                        let _ = canvas.draw_pixel(DPoint::new(x + dx, 24 + dy), BinaryColor::On);
                    }
                }
            }
        } else if low_power {
            draw_warn(canvas, 0, 15);
            draw_big(canvas, 15, BIG_Y, "LOW POWER");
        } else if idle {
            draw_sprite(canvas, 44, 16, &HEART);
            draw_sprite(canvas, 56, 14, &CAT_FACE);
            draw_sprite(canvas, 77, 16, &HEART);
        } else {
            draw_big(canvas, BIG_X, BIG_Y, typed);
            // Cursor: a 6x2 bar under the next slot, blinking every 500 ms.
            if (now_ms / CURSOR_BLINK_MS) % 2 == 0 {
                let x = BIG_X + big_width(typed.chars().count()) + 2;
                for dx in 0..6 {
                    for dy in 0..2 {
                        let _ = canvas.draw_pixel(DPoint::new(x + dx, 26 + dy), BinaryColor::On);
                    }
                }
            }
        }
    }

    /// `PIKACHU`: static theme. Pikachu head on the left, battery + layer
    /// column in the middle, and a live echo of the last typed letters in the
    /// 44x32 area on the right (see [`draw_typed_panel`]).
    fn draw_pikachu(canvas: &mut PageCanvas<'_>, ctx: &RenderContext, typed: &str) {
        let left = battery_level(ctx, 0);
        let right = battery_level(ctx, 1);

        draw_sprite(canvas, 0, 1, &PIKA);

        let mut l = Line::new();
        l.push_str("L ");
        push_battery_str(&mut l, left);
        let _ = FONT_5X7.draw(canvas, DPoint::new(37, 0), l.as_str(), BinaryColor::On);
        draw_battery_icon(canvas, 69, 1, left);

        let mut layer = Line::new();
        layer.push_str("LAYER ");
        layer.push_decimal(ctx.layer);
        let _ = FONT_5X7.draw(canvas, DPoint::new(37, 10), layer.as_str(), BinaryColor::On);

        let mut r = Line::new();
        r.push_str("R ");
        push_battery_str(&mut r, right);
        let _ = FONT_5X7.draw(canvas, DPoint::new(37, 21), r.as_str(), BinaryColor::On);
        draw_battery_icon(canvas, 69, 22, right);

        draw_typed_panel(canvas, typed);
    }

    /// `GAMEBOY`: D-pad + hearts + `PLAY` on the left, console in the middle,
    /// A/B buttons and signal bars on the right. While a key is held it turns
    /// into a score screen (`+1 COIN` / `WPM` / `+100 XP`).
    fn draw_gameboy(canvas: &mut PageCanvas<'_>, ctx: &RenderContext, punching: bool) {
        let left = battery_level(ctx, 0);
        let right = battery_level(ctx, 1);

        if punching {
            draw_sprite(canvas, 2, 2, &GB);
            let _ = FONT_5X7.draw(canvas, DPoint::new(26, 0), "+1 COIN", BinaryColor::On);
            let _ = FONT_5X7.draw(canvas, DPoint::new(26, 10), "WPM 125", BinaryColor::On);
            let _ = FONT_5X7.draw(canvas, DPoint::new(26, 21), "+100 XP", BinaryColor::On);
            draw_hbar(canvas, 26, 29, 36, 3, Some(60));
            draw_sprite(canvas, 70, 2, &GB);
            let _ = FONT_5X7.draw(canvas, DPoint::new(94, 4), "TAP", BinaryColor::On);
            draw_circle(canvas, 96, 18, 3);
            draw_circle(canvas, 106, 18, 3);
            return;
        }

        draw_sprite(canvas, 0, 0, &DPAD);
        draw_sprite(canvas, 1, 17, &HEART);
        draw_sprite(canvas, 9, 17, &HEART);
        draw_sprite(canvas, 17, 17, &HEART);
        // ground strip under the D-pad (the brick row of the reference art)
        for bx in [0i16, 6, 12, 18] {
            for dx in 0..4 {
                let _ = canvas.draw_pixel(DPoint::new(bx + dx, 26), BinaryColor::On);
                let _ = canvas.draw_pixel(DPoint::new(bx + dx, 27), BinaryColor::On);
            }
        }

        let mut l = Line::new();
        l.push_str("L ");
        push_battery_str(&mut l, left);
        let _ = FONT_5X7.draw(canvas, DPoint::new(24, 0), l.as_str(), BinaryColor::On);
        draw_battery_icon(canvas, 54, 1, left);

        let mut lvl = Line::new();
        lvl.push_str("LVL ");
        lvl.push_decimal(ctx.layer);
        let _ = FONT_5X7.draw(canvas, DPoint::new(24, 10), lvl.as_str(), BinaryColor::On);
        let _ = FONT_5X7.draw(canvas, DPoint::new(24, 21), "BASE", BinaryColor::On);

        draw_sprite(canvas, 66, 2, &GB);

        let mut r = Line::new();
        r.push_str("R ");
        push_battery_str(&mut r, right);
        let _ = FONT_5X7.draw(canvas, DPoint::new(88, 0), r.as_str(), BinaryColor::On);
        draw_battery_icon(canvas, 118, 1, right);

        draw_circle(canvas, 90, 14, 3);
        draw_circle(canvas, 100, 14, 3);
        let _ = FONT_5X7.draw(canvas, DPoint::new(88, 22), "A B", BinaryColor::On);

        for (i, h) in [2i16, 4, 6, 8].iter().enumerate() {
            for dy in 0..*h {
                let x = 104 + i as i16 * 3;
                let _ = canvas.draw_pixel(DPoint::new(x, 30 - dy), BinaryColor::On);
                let _ = canvas.draw_pixel(DPoint::new(x + 1, 30 - dy), BinaryColor::On);
            }
        }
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

        // First frame after boot: bring back the theme saved in flash, so
        // unplugging / replugging the dongle resumes the last theme used.
        if self.theme_restore_pending {
            self.theme_restore_pending = false;
            let saved = embassy_time::with_timeout(
                embassy_time::Duration::from_millis(THEME_READ_TIMEOUT_MS),
                rmk::storage::read_user_data(THEME_SLOT),
            )
            .await;
            if let Ok(Some(bytes)) = saved {
                if let Some(&raw) = bytes.first() {
                    let idx = raw as usize;
                    if idx < THEMES.len() {
                        self.theme_idx = idx;
                    }
                }
            }
        }

        // Punch window + last-key time come from the forwarded ActionEvents in
        // `poll_events` (the dongle build never sees `KeyboardEvent`, so
        // `ctx.key_press_latch` would always be false here).
        self.poll_events(now_ms);
        // Persist a theme switch right away (fire-and-forget flash write), so
        // a power cut shortly after switching still resumes the new theme.
        if self.theme_dirty {
            self.theme_dirty = false;
            let _ = rmk::storage::store_user_data(THEME_SLOT, &[self.theme_idx as u8]).await;
        }
        self.update_animation(now_ms);

        let theme = THEMES[self.theme_idx.min(THEMES.len() - 1)];
        // `GAMEBOY` reacts to a key press instead of showing the typed
        // character, so it needs the same window the cat uses.
        let punching = now_ms < self.punch_until_ms;
        let show_char = now_ms < self.char_until_ms;
        let hint = now_ms < self.theme_hint_until_ms;
        let last_char = self.last_char;

        // Snapshot what the `MODERN` theme needs before `self.fb` is mutably
        // borrowed by the canvas below.
        let idle = now_ms.saturating_sub(self.last_key_ms) >= IDLE_CAT_MS;
        let mut typed_line = Line::new();
        if let Ok(text) = core::str::from_utf8(&self.typed[..self.typed_len]) {
            typed_line.push_str(text);
        }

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
                    Theme::Focus => Self::draw_focus(&mut canvas, ctx, last_char, show_char),
                    Theme::Pikachu => {
                        Self::draw_pikachu(&mut canvas, ctx, typed_line.as_str())
                    }
                    Theme::Gameboy => Self::draw_gameboy(&mut canvas, ctx, punching),
                    Theme::Modern => Self::draw_modern(
                        &mut canvas,
                        ctx,
                        typed_line.as_str(),
                        now_ms,
                        idle,
                    ),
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
