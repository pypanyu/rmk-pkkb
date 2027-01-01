//! Toykit v2 dongle OLED UI — multi-theme renderer.
//!
//! Layout (128x32 SSD1306 - 4 pages, so only 32 px of height). Every theme owns
//! the whole screen; the renderer draws into its own page-major 1-bpp
//! framebuffer and blits it into RMK's `DrawTarget`, so no other scene widget
//! can overwrite a cell.
//!
//! Seven themes, cycled by a key on the keyboard (see [`USER_THEME_NEXT`]):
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
//!  PIKACHU                   VINYL
//!  L 88% [==]  KE            (@)  L0       L:82
//!  LAYER 0     Y|            /   |||.|.||  R:91
//!  R 92% [==]                \__  ||||.|||
//!
//!  ORB (reference dashboard)
//!  [icon] TOYKIT   WPM |||| 81
//!  LAYER 0   +---------+  +---+
//!  QWERT     |L ### 72%|  |bot|
//!            +---------+  +---+
//!            |R ### 100%|
//!            +---------+
//!
//!  DUO (dual-cat typing)
//!  /\_/\  L:88 R:93  /\_/\
//!  (o.o)     L0      (o.o)
//!  _/ \_             _/ \_
//! ```
//!
//! * `BONGO`   - three text lines + the bongo-cat animation (from the photos).
//! * `FOCUS`   - almost blank: the last typed character in the middle, channel
//!   and battery as small text on the top line.
//! * `MODERN`  - battery icons, a centred `LAYER` capsule, a separator line and
//!   a double-height typed character echo with state machine (link / low
//!   battery / idle cat / typing).
//! * `PIKACHU` - Pikachu head on the left (bounces, squints happily, opens its
//!   mouth and sparks a tiny bolt while typing), `L` / `LAYER` / `R` column in
//!   the middle, and a live typed-letter echo (5x7 at 2x, 3 chars per row, 2
//!   rows) filling the right-hand area.
//! * `VINYL`   - vinyl record (spins, faster while typing) + tonearm on the
//!   left, big `L<layer>` over a 12-band equalizer in the middle, `L:82` /
//!   `R:91` on the right. The equalizer bars dance irregularly while typing.
//! * `ORB`     - reference dashboard: inverted bar with keyboard name `TOYKIT`,
//!   live WPM bar chart + number; below: current layer, newest 5 typed chars
//!   (2x), L/R battery boxes and the robot mascot.
//! * `DUO`     - dual bongo cats facing each other, `L:88 R:93` on top and big
//!   `L<layer>` between them. Uses the same WPM / punch animation modes as the
//!   BONGO cat (idle 2500 ms, slow 222 ms, medium 83 ms, fast 50 ms; a key
//!   press resets the 280 ms fast window to frame 0).
//!
//! `GAMEBOY` was removed in this revision and replaced by `VINYL` at slot 4;
//! `ORB` keeps slot 5 and `DUO` is appended at slot 6, so a flash-saved `ORB`
//! choice stays valid.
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

/// Typing-animation tuning for `PIKACHU` / `VINYL` / `DUO`.
///
/// * `TYPER_MS` keeps the animation alive for a short tail after the last key
///   press, so short pauses between keystrokes do not freeze the motion.
/// * `PIKA_FRAME_MS` is one beat of the Pikachu hop / happy-face / spark loop.
/// * `VINYL_BAR_TICK_MS` advances the pseudo-random equalizer pattern;
///   `VINYL_SPIN_FAST_MS` / `VINYL_SPIN_SLOW_MS` step the record notch around
///   its 16-point ring (typing / idle).
///
/// `DUO` does not use these: it mirrors `BongoAnimation`'s WPM modes and
/// periods (see `draw_duo`).
const TYPER_MS: u64 = 900;
const PIKA_FRAME_MS: u64 = 130;
const VINYL_BAR_TICK_MS: u64 = 55;
const VINYL_SPIN_FAST_MS: u64 = 70;
const VINYL_SPIN_SLOW_MS: u64 = 300;

/// Frame cadence copied from `BongoAnimation` for the `DUO` theme.
const DUO_IDLE_MS: u64 = 2_500;
const DUO_SLOW_MS: u64 = 222;
const DUO_MEDIUM_MS: u64 = 83;
const DUO_FAST_MS: u64 = 50;

/// 16 integer points on a radius-8 ring, used for the rotating vinyl notch.
const VINYL_RING: [(i16, i16); 16] = [
    (8, 0),
    (7, 3),
    (6, 6),
    (3, 7),
    (0, 8),
    (-3, 7),
    (-6, 6),
    (-7, 3),
    (-8, 0),
    (-7, -3),
    (-6, -6),
    (-3, -7),
    (0, -8),
    (3, -7),
    (6, -6),
    (7, -3),
];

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
    /// Pikachu head (animated while typing) + `L` / `LAYER` / `R` column + a
    /// live 2x echo of the last six typed characters on the right.
    Pikachu,
    /// Vinyl record + tonearm, big `L<layer>`, 12-band equalizer that dances
    /// irregularly while typing, and `L:82` / `R:91` on the right.
    Vinyl,
    /// Reference dashboard (ORB-34 layout): inverted title bar with keyboard
    /// name, live WPM bars + number; lower area with layer, the newest five
    /// typed characters, L/R battery boxes and the robot icon.
    Orb,
    /// Dual bongo cats: two mirrored cats slapping the table alternately while
    /// typing, with `L:88 R:93` on top and big `L<layer>` in the middle.
    Duo,
}

/// Slot 4 is `VINYL` (was `GAMEBOY`); `ORB` deliberately stays at slot 5 so
/// the persisted theme index written by the previous build keeps working.
const THEMES: [Theme; 7] = [
    Theme::Bongo,
    Theme::Focus,
    Theme::Modern,
    Theme::Pikachu,
    Theme::Vinyl,
    Theme::Orb,
    Theme::Duo,
];

impl Theme {
    /// Shown on the banner and used as the `THEME` argument in the docs.
    fn name(self) -> &'static str {
        match self {
            Theme::Bongo => "BONGO",
            Theme::Focus => "FOCUS",
            Theme::Modern => "MODERN",
            Theme::Pikachu => "PIKACHU",
            Theme::Vinyl => "VINYL",
            Theme::Orb => "ORB",
            Theme::Duo => "DUO",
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

    /// Decimal, no leading zeros, capped to `999` (for WPM).
    fn push_u16_decimal(&mut self, value: u16) {
        let value = value.min(999);
        if value >= 100 {
            self.push_char(char::from(b'0' + (value / 100) as u8));
        }
        if value >= 10 {
            self.push_char(char::from(b'0' + ((value / 10) % 10) as u8));
        }
        self.push_char(char::from(b'0' + (value % 10) as u8));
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

/// 36x30 left bongo cat for the `DUO` theme, traced from the reference art.
/// Line-art paw is a small half-circle on the table edge (`rest` frame). Extra
/// rows below the table line hold the hanging paw arc and impact dashes.
const DUO_CAT_REST: [&str; 30] = [
    "...................##...............",
    ".....#............##.#..............",
    "....###..........##..#..............",
    "....#.#..........#...#..............",
    "...#...#..#######....#..............",
    "...#....######.......#..............",
    "...#....##...........#..............",
    "...#.................##.............",
    "...#..................#.............",
    "...#..................##............",
    "...#...................#............",
    "...#...................##...........",
    "..#................##...#...........",
    "..#................##...#...........",
    "..#......##........##...#...........",
    "..#......##....#.#......#...........",
    ".#.......##..#.###..................",
    ".#............#........#............",
    ".#.....................#............",
    ".#....###..............#............",
    "#.....####..............##..........",
    "#........#................#######...",
    "#.........#................#.....#..",
    "##..#.....##..............#.......#.",
    "......####................#.......#.",
    "....................................",
    "....................................",
    "....................................",
    "....................................",
    "....................................",
];

/// Same cat with the arm line reaching down past the table line; the paw is a
/// small half-circle arc hanging below the line (tap frame). The right-hand cat
/// in `DUO` is this sprite mirrored horizontally.
const DUO_CAT_TAP: [&str; 30] = [
    "...................##...............",
    ".....#............##.#..............",
    "....###..........##..#..............",
    "....#.#..........#...#..............",
    "...#...#..#######....#..............",
    "...#....######.......#..............",
    "...#....##...........#..............",
    "...#.................##.............",
    "...#..................#.............",
    "...#..................##............",
    "...#...................#............",
    "...#...................##...........",
    "..#................##...#...........",
    "..#................##...#...........",
    "..#......##........##...#...........",
    "..#......##....#.#......#...........",
    ".#.......##..#.###..................",
    ".#............#........#............",
    ".#.....................##...........",
    ".#....###...............#...........",
    "#.....####...............#..........",
    "#........#...............#..........",
    "#.........#..............#..........",
    "##..#.....##..............#.........",
    "......####................#.........",
    "......................#......#......",
    ".......................#....#.......",
    "........................####........",
    "....................................",
    "....................................",
];

/// 4x8 lightning spark shown beside Pikachu on the typing beat.
const PIKA_BOLT: [&str; 8] = [
    "...#",
    "..#.",
    "..#.",
    ".###",
    "..#.",
    ".#..",
    ".#..",
    "#...",
];

/// 7x7 robot/keyboard face for the `ORB` top bar (drawn black on the white bar).
const ORB_ICON: [&str; 7] = [
    "#######",
    "#.....#",
    "#.#.#.#",
    "#.#.#.#",
    "#.....#",
    "#.###.#",
    "#######",
];

/// 15x18 robot mascot for the `ORB` lower-right corner.
const ORB_ROBOT: [&str; 18] = [
    "...............",
    "....#######....",
    "....#.....#....",
    ".#..#.#.#.#..#.",
    ".#..#.#.#.#..#.",
    ".#..#.#.#.#..#.",
    "....#.....#....",
    "....#.###.#....",
    "....#######....",
    ".......#.......",
    "..###########..",
    "..#.........#..",
    "..#.........#..",
    "..#..#####..#..",
    "..#.........#..",
    "..#..#...#..#..",
    "..#.........#..",
    "..###########..",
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
        0x37 => Some('.'),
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

/// 1 px circle outline (midpoint algorithm), used for the `VINYL` record,
/// groove/label rings and tonearm pivot.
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

/// Filled rectangle with inclusive corners, used by `VINYL` (record label,
/// rotating notch, tonearm head) and `DUO` (table line).
fn fill_rect(canvas: &mut PageCanvas<'_>, x0: i16, y0: i16, x1: i16, y1: i16) {
    fill_rect_color(canvas, x0, y0, x1, y1, BinaryColor::On);
}

/// Filled rectangle with an explicit colour, used to erase the table line
/// under `DUO`'s slapping paw before drawing the tap frame.
fn fill_rect_color(
    canvas: &mut PageCanvas<'_>,
    x0: i16,
    y0: i16,
    x1: i16,
    y1: i16,
    color: BinaryColor,
) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            let _ = canvas.draw_pixel(DPoint::new(x, y), color);
        }
    }
}

/// 1 px Bresenham line, used for the `VINYL` tonearm.
fn draw_line(canvas: &mut PageCanvas<'_>, x0: i16, y0: i16, x1: i16, y1: i16) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let (mut x, mut y) = (x0, y0);
    loop {
        let _ = canvas.draw_pixel(DPoint::new(x, y), BinaryColor::On);
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Draw an ASCII-art sprite ('#' = lit pixel).
fn draw_sprite(canvas: &mut PageCanvas<'_>, x: i16, y: i16, rows: &[&str]) {
    draw_sprite_color(canvas, x, y, rows, BinaryColor::On);
}

/// Draw a sprite mirrored horizontally: `x` is the left edge of the sprite's
/// bounding box, used for the right-hand cat in `DUO`.
fn draw_sprite_mirror(canvas: &mut PageCanvas<'_>, x: i16, y: i16, rows: &[&str]) {
    for (dy, row) in rows.iter().enumerate() {
        let width = row.chars().count() as i16;
        for (dx, ch) in row.chars().enumerate() {
            if ch == '#' {
                let _ = canvas.draw_pixel(
                    DPoint::new(x + width - 1 - dx as i16, y + dy as i16),
                    BinaryColor::On,
                );
            }
        }
    }
}

/// Draw an ASCII-art sprite using `color` (so it can be cleared to Off on the
/// inverted `ORB` top bar).
fn draw_sprite_color(
    canvas: &mut PageCanvas<'_>,
    x: i16,
    y: i16,
    rows: &[&str],
    color: BinaryColor,
) {
    for (dy, row) in rows.iter().enumerate() {
        for (dx, ch) in row.chars().enumerate() {
            if ch == '#' {
                let _ = canvas.draw_pixel(
                    DPoint::new(x + dx as i16, y + dy as i16),
                    color,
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

/// The 2x `MODERN`/`ORB` big font with a locally drawn `.` glyph (FONT_5X7
/// lacks `.` and would fall back to `?`). `.` is a 2x2 dot at the baseline,
/// i.e. a 4x4 block after the 2x zoom.
fn draw_big_text_dot(canvas: &mut PageCanvas<'_>, x: i16, y: i16, text: &str) {
    let mut zoom = Zoom {
        inner: canvas,
        scale: BIG_SCALE,
        ox: x,
        oy: y,
    };
    let mut cursor: i16 = 0;
    for ch in text.chars() {
        if ch == '.' {
            for px in 1..3 {
                for py in 5..7 {
                    let _ = zoom.draw_pixel(DPoint::new(cursor + px, py), BinaryColor::On);
                }
            }
        } else {
            let mut buf = [0u8; 4];
            let glyph = ch.encode_utf8(&mut buf);
            let _ = FONT_5X7.draw(&mut zoom, DPoint::new(cursor, 0), glyph, BinaryColor::On);
        }
        cursor += 6;
    }
}

/// Draw `text` with the 5x7 font in the given colour, right-aligned so its
/// last pixel lands on `right_x`.
fn draw_right_color(
    canvas: &mut PageCanvas<'_>,
    right_x: i16,
    y: i16,
    text: &str,
    color: BinaryColor,
) {
    let w = text_width(text);
    let x = right_x - w + 1;
    let _ = FONT_5X7.draw(canvas, DPoint::new(x, y), text, color);
}

/// One `ORB` battery box: `L/R` + 3-cell bar + percentage.
fn draw_orb_battery_box(
    canvas: &mut PageCanvas<'_>,
    x: i16,
    y: i16,
    label: &str,
    level: Option<u8>,
) {
    draw_frame(canvas, x, y, 45, 10);
    let _ = FONT_5X7.draw(canvas, DPoint::new(x + 2, y + 2), label, BinaryColor::On);

    let blocks = match level {
        Some(l) if l >= 67 => 3u8,
        Some(l) if l >= 34 => 2,
        Some(l) if l > 0 => 1,
        _ => 0,
    };
    // Three 3x5 cells with 1 px gaps, at x+8..x+18. Filled = lit segment,
    // frame-only = empty segment (a 2 px wide cell cannot show a hollow frame).
    for i in 0..3i16 {
        let cx = x + 8 + i * 4;
        let cy = y + 2;
        if (i as u8) < blocks {
            for dx in 0..3 {
                for dy in 0..5 {
                    let _ = canvas.draw_pixel(DPoint::new(cx + dx, cy + dy), BinaryColor::On);
                }
            }
        } else {
            draw_frame(canvas, cx, cy, 3, 5);
        }
    }

    let mut pct = Line::new();
    push_battery_str(&mut pct, level);
    // Right inner edge x+42 keeps 1 px padding before the right border.
    draw_right_color(canvas, x + 42, y + 2, pct.as_str(), BinaryColor::On);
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
        Self::draw_text_dot(canvas, DPoint::new(TEXT_X, y), line.as_str());
    }

    /// Draw `text` with the 5x7 font, adding the one glyph `FONT_5X7` lacks:
    /// `.` (the bundled font maps unknown characters to `?`, which turned the
    /// link label `2.4G` into `2?4G`). `.` advances 6 px like every other glyph
    /// and is drawn as a 2x2 dot sitting on the baseline (rows 5-6).
    fn draw_text_dot(canvas: &mut PageCanvas<'_>, pos: DPoint, text: &str) {
        let mut x = pos.x;
        for ch in text.chars() {
            if ch == '.' {
                for dx in 1..3 {
                    for dy in 5..7 {
                        let _ = canvas.draw_pixel(
                            DPoint::new(x + dx, pos.y + dy),
                            BinaryColor::On,
                        );
                    }
                }
            } else {
                let mut buf = [0u8; 4];
                let glyph = ch.encode_utf8(&mut buf);
                let _ = FONT_5X7.draw(canvas, DPoint::new(x, pos.y), glyph, BinaryColor::On);
            }
            x = x.saturating_add(6);
        }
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

    /// `PIKACHU`: Pikachu head + `L` / `LAYER` / `R` column + the 2x typed
    /// echo. While a key was pressed within [`TYPER_MS`] the head runs a
    /// three-beat loop: neutral -> hop 1 px + happy `^ ^` eyes -> happy eyes +
    /// open mouth + a small lightning spark beside the cheek.
    fn draw_pikachu(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        typed: &str,
        now_ms: u64,
        last_key_ms: u64,
    ) {
        let left = battery_level(ctx, 0);
        let right = battery_level(ctx, 1);

        let typing = last_key_ms > 0 && now_ms.saturating_sub(last_key_ms) < TYPER_MS;
        let phase = if typing {
            ((now_ms / PIKA_FRAME_MS) % 3) as u8
        } else {
            0
        };
        // Beat 1 hops 1 px up; idle and the other beats sit at y = 1.
        let pika_y: i16 = if phase == 1 { 0 } else { 1 };
        draw_sprite(canvas, 0, pika_y, &PIKA);

        if phase >= 1 {
            // Happy eyes: replace each 3x3 dark eye block with a thin `^`
            // (one dark pixel on top, two dark pixels below on the sides).
            for ex in [10i16, 21] {
                let ey = pika_y + 15;
                for dy in 0..3 {
                    for dx in 0..3 {
                        let _ = canvas.draw_pixel(
                            DPoint::new(ex + dx, ey + dy),
                            BinaryColor::On,
                        );
                    }
                }
                for (dx, dy) in [(1i16, 0i16), (0, 1), (2, 1)] {
                    let _ = canvas.draw_pixel(
                        DPoint::new(ex + dx, ey + dy),
                        BinaryColor::Off,
                    );
                }
            }
        }
        if phase == 2 {
            // Open mouth: a 5x2 dark oval plus a 3 px lower lip.
            for yy in 21..=22i16 {
                for xx in 14..=18i16 {
                    let _ = canvas.draw_pixel(
                        DPoint::new(xx, pika_y + yy),
                        BinaryColor::Off,
                    );
                }
            }
            for xx in 15..=17i16 {
                let _ = canvas.draw_pixel(
                    DPoint::new(xx, pika_y + 23),
                    BinaryColor::Off,
                );
            }
            // Small lightning bolt between the cheek and the `LAYER` column.
            draw_sprite(canvas, 32, 8, &PIKA_BOLT);
        }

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

    /// Stable 32-bit mix used to derive the `VINYL` equalizer heights.
    fn mix32(mut v: u32) -> u32 {
        v ^= v >> 16;
        v = v.wrapping_mul(0x7feb_352d);
        v ^= v >> 15;
        v = v.wrapping_mul(0x846c_a68b);
        v ^= v >> 16;
        v
    }

    /// `VINYL`: vinyl record + tonearm, big `L<layer>` over a 12-band
    /// equalizer, and `L:82` / `R:91` on the right.
    ///
    /// ```text
    ///    .-.        L0        L:82
    ///   (o o)   ||.|.|||.|.|  R:91
    ///    `-'     ||||.||||.||
    /// ```
    ///
    /// While a key was pressed within [`TYPER_MS`] the bars re-roll every
    /// [`VINYL_BAR_TICK_MS`] from a hash of (band, tick), with the energy
    /// fading from 100 % to 25 % after the last key, so the motion is
    /// irregular rather than a steady sine wave. The record notch steps around
    /// [`VINYL_RING`] slowly when idle and about 4x faster while typing.
    fn draw_vinyl(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        now_ms: u64,
        last_key_ms: u64,
    ) {
        let active = last_key_ms > 0 && now_ms.saturating_sub(last_key_ms) < TYPER_MS;

        // ---- left: vinyl record (center 16,16; radius 12) ----
        let (cx, cy) = (16i16, 16i16);
        draw_circle(canvas, cx, cy, 12);
        // Label ring: outer ring r=4, inner hole r=2 cleared, then a 2x2
        // spindle dot in the middle.
        draw_circle(canvas, cx, cy, 4);
        for dy in -2..=2i16 {
            for dx in -2..=2i16 {
                if dx * dx + dy * dy <= 4 {
                    let _ = canvas.draw_pixel(
                        DPoint::new(cx + dx, cy + dy),
                        BinaryColor::Off,
                    );
                }
            }
        }
        fill_rect(canvas, cx - 1, cy - 1, cx, cy);

        // Rotating notch: two opposite 2x2 blocks on the r=8 ring.
        let spin_ms = if active {
            VINYL_SPIN_FAST_MS
        } else {
            VINYL_SPIN_SLOW_MS
        };
        let step = ((now_ms / spin_ms) % 16) as usize;
        for offset in [0usize, 8] {
            let (dx, dy) = VINYL_RING[(step + offset) % VINYL_RING.len()];
            fill_rect(
                canvas,
                cx + dx - 1,
                cy + dy - 1,
                cx + dx,
                cy + dy,
            );
        }

        // Tonearm: pivot block, arm down-left and the cartridge head.
        fill_rect(canvas, 29, 3, 31, 5);
        draw_line(canvas, 30, 6, 22, 19);
        fill_rect(canvas, 20, 19, 22, 21);

        // ---- middle top: big L<layer>, centered around x = 63 ----
        let mut layer = Line::new();
        layer.push_char('L');
        layer.push_decimal(ctx.layer);
        let chars = layer.as_str().chars().count() as i16;
        draw_big(canvas, 63 - big_width(chars as usize) / 2, 0, layer.as_str());

        // ---- middle bottom: 12 equalizer bands (2 px wide, 1 px gap) ----
        // x = 45..80, baseline y = 30, max height 11 px (top y = 20).
        const BANDS: usize = 12;
        const IDLE_BARS: [i16; BANDS] = [2, 1, 2, 1, 3, 2, 1, 2, 3, 1, 2, 1];
        let since = now_ms.saturating_sub(last_key_ms).min(TYPER_MS);
        // 100 % -> 25 % energy while the typing tail decays.
        let energy = 100 - since * 75 / TYPER_MS;
        let tick = now_ms / VINYL_BAR_TICK_MS;
        for (i, idle_h) in IDLE_BARS.iter().enumerate() {
            let h = if active {
                let seed = Self::mix32(
                    (tick as u32)
                        .wrapping_mul(0x9e37_79b1)
                        ^ (i as u32).wrapping_mul(0x85eb_ca77),
                );
                let mut h = (1 + seed % 11) as u64 * energy / 100;
                if h < 1 {
                    h = 1;
                }
                h.min(11) as i16
            } else {
                *idle_h
            };
            let bx = 45 + i as i16 * 3;
            for dy in 0..h {
                fill_rect(canvas, bx, 30 - dy, bx + 1, 30 - dy);
            }
        }

        // ---- right: L / R battery without the percent sign ----
        let mut l = Line::new();
        l.push_str("L:");
        push_battery_short(&mut l, battery_level(ctx, 0));
        let _ = FONT_5X7.draw(canvas, DPoint::new(98, 5), l.as_str(), BinaryColor::On);

        let mut r = Line::new();
        r.push_str("R:");
        push_battery_short(&mut r, battery_level(ctx, 1));
        let _ = FONT_5X7.draw(canvas, DPoint::new(98, 19), r.as_str(), BinaryColor::On);
    }

    /// Pick `(left_tap, right_tap, sink)` for the `DUO` cats.
    ///
    /// Mirrors `BongoAnimation`'s four WPM modes exactly (thresholds, period
    /// and frame count), mapped onto the two cat poses we have:
    ///
    /// * Idle  (WPM 0..=4, 4 frames x 2500 ms): rest, and on frame 3 both cats
    ///   settle 1 px ("breathing") instead of Bongo's slow blink.
    /// * Slow  (WPM 5..=29, 9 x 222 ms): left slap on frames 0 & 6, right slap
    ///   on frame 3, otherwise rest.
    /// * Medium (WPM 30..=69, 6 x 83 ms): left slap frames 0-1, rest frame 2,
    ///   right slap frames 3-4, rest frame 5.
    /// * Fast  (WPM >= 70, 4 x 50 ms): frame 0 both cats slap together, frame
    ///   1 left, frame 2 right, frame 3 rest.
    ///
    /// A key press opens the same 280 ms punch window as BONGO and forces
    /// Fast mode starting at frame 0 (elapsed since the last press), so every
    /// key produces the same `both -> left -> right -> rest` drum roll.
    fn duo_pose(
        wpm: u16,
        now_ms: u64,
        anim_clock_ms: u64,
        punch_until_ms: u64,
    ) -> (bool, bool, bool) {
        if now_ms < punch_until_ms {
            let elapsed = PUNCH_MS.saturating_sub(punch_until_ms.saturating_sub(now_ms));
            return match (elapsed / DUO_FAST_MS) % 4 {
                0 => (true, true, false),
                1 => (true, false, false),
                2 => (false, true, false),
                _ => (false, false, false),
            };
        }
        match wpm {
            0..=4 => {
                let sink = (anim_clock_ms / DUO_IDLE_MS) % 4 == 3;
                (false, false, sink)
            }
            5..=29 => match (anim_clock_ms / DUO_SLOW_MS) % 9 {
                0 | 6 => (true, false, false),
                3 => (false, true, false),
                _ => (false, false, false),
            },
            30..=69 => match (anim_clock_ms / DUO_MEDIUM_MS) % 6 {
                0 | 1 => (true, false, false),
                3 | 4 => (false, true, false),
                _ => (false, false, false),
            },
            _ => match (anim_clock_ms / DUO_FAST_MS) % 4 {
                0 => (true, true, false),
                1 => (true, false, false),
                2 => (false, true, false),
                _ => (false, false, false),
            },
        }
    }

    /// `DUO`: dual bongo cats on the left/right (the right one mirrored), with
    /// `L:88 R:93` on top and big `L<layer>` between them.
    ///
    /// The animation uses the same WPM modes, frame cadence and key-punch
    /// reset as the `BONGO` theme's `BongoAnimation` (see [`Self::duo_pose`]).
    fn draw_duo(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        now_ms: u64,
        anim_clock_ms: u64,
        punch_until_ms: u64,
    ) {
        let (left_tap, right_tap, sink) =
            Self::duo_pose(ctx.wpm, now_ms, anim_clock_ms, punch_until_ms);
        let cat_y = 2 + i16::from(sink);
        const GROUND_Y: i16 = 26;

        // Table lines under each cat (y = 26), with a gap for the centre text.
        fill_rect(canvas, 0, GROUND_Y, 36, GROUND_Y);
        fill_rect(canvas, 91, GROUND_Y, 127, GROUND_Y);
        // When a paw slaps, erase the table line under its footprint so the
        // half-circle arc hangs cleanly below the line instead of looking
        // like a closed cup.
        if left_tap {
            fill_rect_color(canvas, 23, GROUND_Y, 32, GROUND_Y, BinaryColor::Off);
        }
        if right_tap {
            fill_rect_color(canvas, 95, GROUND_Y, 104, GROUND_Y, BinaryColor::Off);
        }

        draw_sprite(
            canvas,
            2,
            cat_y,
            if left_tap {
                &DUO_CAT_TAP
            } else {
                &DUO_CAT_REST
            },
        );
        draw_sprite_mirror(
            canvas,
            90,
            cat_y,
            if right_tap {
                &DUO_CAT_TAP
            } else {
                &DUO_CAT_REST
            },
        );

        // Impact burst lines, only on the frame where that paw slaps down:
        // two short slashes on each side of the contact point plus two dashes
        // directly under the paw.
        if left_tap {
            for &(x0, y0, x1, y1) in &[
                (18, 27, 21, 28),
                (19, 31, 22, 30),
                (26, 31, 28, 31),
                (34, 28, 37, 27),
                (33, 30, 36, 31),
                (30, 31, 31, 31),
            ] {
                draw_line(canvas, x0, y0, x1, y1);
            }
        }
        if right_tap {
            for &(x0, y0, x1, y1) in &[
                (109, 27, 106, 28),
                (108, 31, 105, 30),
                (101, 31, 99, 31),
                (93, 28, 90, 27),
                (94, 30, 91, 31),
                (97, 31, 96, 31),
            ] {
                draw_line(canvas, x0, y0, x1, y1);
            }
        }

        // ---- centre top: L:88 R:93 (9 chars, 53 px, x = 37..89) ----
        let mut status = Line::new();
        status.push_str("L:");
        push_battery_short(&mut status, battery_level(ctx, 0));
        status.push_str(" R:");
        push_battery_short(&mut status, battery_level(ctx, 1));
        let _ = FONT_5X7.draw(canvas, DPoint::new(37, 1), status.as_str(), BinaryColor::On);

        // ---- centre bottom: big L<layer> ----
        let mut layer = Line::new();
        layer.push_char('L');
        layer.push_decimal(ctx.layer);
        let chars = layer.as_str().chars().count();
        draw_big(canvas, 64 - big_width(chars) / 2, 12, layer.as_str());
    }

    /// `ORB`: reference dashboard theme.
    ///
    /// ```text
    /// [icon] TOYKIT   WPM |||| 81    <- inverted 9 px top bar
    /// LAYER 0   +---------+  +---+
    /// QWERT     |L ### 72%|  |bot|
    ///           +---------+  +---+
    ///           |R ### 100%|
    ///           +---------+
    /// ```
    ///
    /// * Top-left: keyboard name `TOYKIT` + face icon.
    /// * Top-right: live WPM bar chart (4 bars, 25-WPM steps) + `ctx.wpm`.
    /// * Lower-left: `LAYER n` and the newest five typed characters at 2x.
    /// * Lower-right: L/R battery boxes (3 blocks + percent) and robot mascot.
    fn draw_orb(
        canvas: &mut PageCanvas<'_>,
        ctx: &RenderContext,
        typed: &str,
        now_ms: u64,
    ) {
        let wpm = ctx.wpm.min(999);

        // ---- inverted title bar: y = 0..=8 (9 px) ----
        for y in 0..9i16 {
            for x in 0..SCREEN_W as i16 {
                let _ = canvas.draw_pixel(DPoint::new(x, y), BinaryColor::On);
            }
        }
        draw_sprite_color(canvas, 2, 1, &ORB_ICON, BinaryColor::Off);
        let _ = FONT_5X7.draw(canvas, DPoint::new(13, 1), "TOYKIT", BinaryColor::Off);
        let _ = FONT_5X7.draw(canvas, DPoint::new(68, 1), "WPM", BinaryColor::Off);

        // 4 ascending bars (heights 2/4/6/7 px, baseline y = 7), one bar per
        // 25 WPM step; inactive bars stay as a 1 px baseline tick. Baseline 7
        // leaves the white margin row 8 clear above the black lower area.
        let level = match wpm {
            0 => 0usize,
            1..=24 => 1,
            25..=49 => 2,
            50..=74 => 3,
            _ => 4,
        };
        for (i, h) in [2i16, 4, 6, 7].iter().enumerate() {
            let bx = 88 + i as i16 * 3;
            let h = if i < level { *h } else { 1 };
            for dy in 0..h {
                for dx in 0..2 {
                    let _ = canvas.draw_pixel(DPoint::new(bx + dx, 7 - dy), BinaryColor::Off);
                }
            }
        }
        let mut wpm_line = Line::new();
        wpm_line.push_u16_decimal(wpm);
        draw_right_color(canvas, 126, 1, wpm_line.as_str(), BinaryColor::Off);

        // ---- lower area: y = 9..=31 ----
        let layer = Self::layer_line(ctx);
        let _ = FONT_5X7.draw(canvas, DPoint::new(2, 10), layer.as_str(), BinaryColor::On);

        // newest five typed characters, 2x font at x = 1 -> ends at x = 58
        let mut slots = [' '; 5];
        let mut count = 0usize;
        let total = typed.chars().count();
        for ch in typed.chars().skip(total.saturating_sub(5)) {
            if count < 5 {
                slots[count] = ch;
                count += 1;
            }
        }
        let mut big_line = Line::new();
        for ch in slots[..count].iter() {
            big_line.push_char(*ch);
        }
        draw_big_text_dot(canvas, 1, 18, big_line.as_str());
        // Blinking caret at the next free slot while fewer than 5 chars.
        if count < 5 && (now_ms / CURSOR_BLINK_MS) % 2 == 0 {
            let cx = 1 + count as i16 * BIG_CHAR_W + 2;
            for dx in 0..4 {
                for dy in 0..2 {
                    let _ = canvas.draw_pixel(DPoint::new(cx + dx, 30 + dy), BinaryColor::On);
                }
            }
        }

        // battery boxes + robot mascot
        draw_orb_battery_box(canvas, 60, 10, "L", battery_level(ctx, 0));
        draw_orb_battery_box(canvas, 60, 21, "R", battery_level(ctx, 1));
        draw_sprite(canvas, 109, 12, &ORB_ROBOT);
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
                    Theme::Pikachu => Self::draw_pikachu(
                        &mut canvas,
                        ctx,
                        typed_line.as_str(),
                        now_ms,
                        self.last_key_ms,
                    ),
                    Theme::Modern => Self::draw_modern(
                        &mut canvas,
                        ctx,
                        typed_line.as_str(),
                        now_ms,
                        idle,
                    ),
                    Theme::Orb => Self::draw_orb(
                        &mut canvas,
                        ctx,
                        typed_line.as_str(),
                        now_ms,
                    ),
                    Theme::Vinyl => Self::draw_vinyl(
                        &mut canvas,
                        ctx,
                        now_ms,
                        self.last_key_ms,
                    ),
                    Theme::Duo => Self::draw_duo(
                        &mut canvas,
                        ctx,
                        now_ms,
                        self.anim_clock_ms,
                        self.punch_until_ms,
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
