//! Mango Flight. Surf pairs of neon beacons and chain passes through their centers.
//! The simulation and the phone use exactly the same projected positions.
use std::time::{Duration, Instant};

// Each marker is a complete pair of beacons, not a single pixel. Moving a gate
// costs two visibility changes, independent of its height. The remaining 66
// markers give the pilot 33 altitudes and two expressive wing positions.
pub const COLS: usize = 38;
pub const ROWS: usize = 5;
pub const FRAMES: usize = 66;
pub const WIDTH: i32 = 700;
pub const HEIGHT: i32 = 768;
pub const PLAYER_X: i32 = 150;
pub const GATE_W: i32 = 80;
const STRIDE: i32 = 20;
const HALF_HULL: i32 = 17;
const HALF_HEIGHT: i32 = 11;
const SCALE: i32 = 100;
const TICK: Duration = Duration::from_millis(10);
const INTERRUPTED: Duration = Duration::from_millis(1500);
// Hundredths of a screen unit per 10 ms. Taps reset the climb rather than
// stacking velocity. Apex in 250 ms, about 78 units above the takeoff point.
const LIFT: i32 = -624;
const GRAVITY: i32 = 24;
const TERMINAL: i32 = 760;
const START_Y: i32 = 32;
const ALTITUDE_STEP: i32 = 22;

pub fn gate_left(col: i32) -> i32 {
    (col + 1) * STRIDE - GATE_W
}

pub fn opening(lane: usize) -> (i32, i32) {
    let offset = lane as i32 - 2;
    let center = HEIGHT / 2 + offset * 78;
    let radius = 139 - offset.abs() * 11;
    (center - radius, center + radius)
}

pub fn pilot_y(frame: usize) -> i32 {
    START_Y + (frame / 2) as i32 * ALTITUDE_STEP
}

#[derive(Clone, Copy)]
struct Gate {
    col: i32,
    lane: usize,
}

impl Gate {
    fn next(self, seed: &mut u32, ticks: u32) -> Self {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let r = *seed >> 8;
        let mut drift = if r & 1 == 0 { -1 } else { 1 };
        if ticks >= 1350 && r & 6 == 2 {
            drift *= 2;
        }
        let mut lane = self.lane as i32 + drift;
        if !(0..ROWS as i32).contains(&lane) {
            lane = self.lane as i32 - drift;
        }
        Self {
            col: self.col + 19 + ((r >> 4) % 4) as i32,
            lane: lane as usize,
        }
    }

    fn hits(self, y: i32) -> bool {
        let left = gate_left(self.col);
        let (top, bottom) = opening(self.lane);
        left < PLAYER_X + HALF_HULL
            && left + GATE_W > PLAYER_X - HALF_HULL
            && (y - HALF_HEIGHT < top || y + HALF_HEIGHT > bottom)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Flying(Instant),
    Paused,
    Landed,
}

pub struct Flight {
    phase: Phase,
    gates: [Gate; 3],
    seed: u32,
    y: i32,
    velocity: i32,
    scroll: i32,
    remainder: Duration,
    ticks: u32,
    score: u32,
    best: u32,
    record: bool,
    centered: bool,
    streak: u8,
    flash: u8,
    dirty: bool,
}

impl Flight {
    pub fn new(best: u32) -> Self {
        Self::course(best, 0x4d41_4e47)
    }

    fn course(best: u32, mut seed: u32) -> Self {
        // Start with a wide, centered gate. Retrying rolls a fresh route.
        let first = Gate { col: 29, lane: 2 };
        let second = first.next(&mut seed, 0);
        let third = second.next(&mut seed, 0);
        Self {
            phase: Phase::Ready,
            gates: [first, second, third],
            seed,
            y: HEIGHT / 2 * SCALE,
            velocity: 0,
            scroll: 0,
            remainder: Duration::ZERO,
            ticks: 0,
            score: 0,
            best,
            record: false,
            centered: false,
            streak: 0,
            flash: 0,
            dirty: true,
        }
    }

    pub fn best(&self) -> u32 {
        self.best
    }

    pub fn open(&mut self, _now: Instant) {
        if matches!(self.phase, Phase::Flying(_)) {
            self.phase = Phase::Paused;
        }
        self.dirty = true;
    }

    pub fn press(&mut self, button: usize, now: Instant) {
        if button > 1 {
            return;
        }
        // Resolve input on its own timestamp, even if a phone refresh was
        // skipped. Never turn a late tap into an unintended retry.
        if matches!(self.phase, Phase::Flying(_)) {
            self.dirty |= self.advance(now);
            if !matches!(self.phase, Phase::Flying(_)) {
                return;
            }
        }
        match (self.phase, button) {
            (Phase::Ready | Phase::Landed, 0) => {
                if self.phase == Phase::Landed {
                    *self = Self::course(self.best, self.seed);
                }
                self.phase = Phase::Flying(now);
                self.velocity = LIFT;
            }
            (Phase::Flying(_), 0) => {
                let frame = self.frame();
                self.velocity = LIFT;
                // The wing changes pose on the input frame, before the next
                // physics tick. No need to wait for a whole altitude change.
                self.dirty |= frame != self.frame();
                return;
            }
            (Phase::Flying(_), 1) => self.phase = Phase::Paused,
            (Phase::Paused, _) => self.phase = Phase::Flying(now),
            _ => return,
        }
        self.dirty = true;
    }

    pub fn update(&mut self, now: Instant) -> bool {
        let changed = self.advance(now);
        std::mem::take(&mut self.dirty) || changed
    }

    fn advance(&mut self, now: Instant) -> bool {
        let Phase::Flying(last) = self.phase else {
            return false;
        };
        let Some(elapsed) = now.checked_duration_since(last) else {
            return false;
        };
        if elapsed > INTERRUPTED {
            self.phase = Phase::Paused;
            return true;
        }
        self.phase = Phase::Flying(now);
        self.remainder += elapsed;
        let frame = self.frame();
        let mut changed = false;
        while self.remainder >= TICK {
            self.remainder -= TICK;
            changed |= self.step();
            if self.phase == Phase::Landed {
                break;
            }
        }
        changed || self.frame() != frame
    }

    fn frame(&self) -> usize {
        let row = (self.y / SCALE - START_Y + ALTITUDE_STEP / 2) / ALTITUDE_STEP;
        let climbing = self.velocity < -144 && self.phase != Phase::Landed;
        row.clamp(0, FRAMES as i32 / 2 - 1) as usize * 2 + usize::from(climbing)
    }

    fn step(&mut self) -> bool {
        self.velocity = (self.velocity + GRAVITY).min(TERMINAL);
        self.y += self.velocity;
        if self.y < START_Y * SCALE {
            self.y = START_Y * SCALE;
            self.velocity = 0;
        }

        // Scroll from 14 to 22 steps/s. A whole frame on the phone is 20 px,
        // compared with the much larger blocks of the original skyline.
        self.scroll += 280 + (self.ticks / 25).min(160) as i32;
        let moved = self.scroll >= STRIDE * SCALE;
        let y = pilot_y(self.frame());
        let mut cleared = false;
        if moved {
            self.scroll -= STRIDE * SCALE;
            for gate in &mut self.gates {
                gate.col -= 1;
                let right = gate_left(gate.col) + GATE_W;
                if (right - GATE_W / 2..right - GATE_W / 2 + STRIDE).contains(&PLAYER_X) {
                    let (top, bottom) = opening(gate.lane);
                    self.centered = (y - (top + bottom) / 2).abs() <= 2 * ALTITUDE_STEP;
                }
                cleared |= (right..right + STRIDE).contains(&(PLAYER_X - HALF_HULL));
            }
            if self.gates[0].col < 0 {
                let next = self.gates[2].next(&mut self.seed, self.ticks);
                self.gates.rotate_left(1);
                self.gates[2] = next;
            }
        }
        if self.y >= (HEIGHT - HALF_HEIGHT) * SCALE || self.gates.iter().any(|g| g.hits(y)) {
            self.phase = Phase::Landed;
            return true;
        }

        self.ticks = self.ticks.saturating_add(1);
        let second = self.ticks % 100 == 0;
        let fading = self.flash == 1;
        self.flash = self.flash.saturating_sub(1);
        let mut gain = u32::from(second);
        if cleared {
            self.streak = if self.centered {
                (self.streak + 1).min(3)
            } else {
                0
            };
            self.centered = false;
            self.flash = 55;
            gain += 5 + 2 * u32::from(self.streak);
        }
        self.score = self.score.saturating_add(gain);
        if self.score > self.best {
            self.best = self.score;
            self.record = true;
        }
        moved || second || fading
    }

    pub fn fields(&self) -> Vec<String> {
        let (status, primary, secondary) = match self.phase {
            Phase::Ready => ("READY", "START", "PAUSE"),
            Phase::Flying(_) if self.flash > 0 => (
                ["CLEAR +5", "FLOW +7", "FLOW x2 +9", "FLOW x3 +11"][self.streak as usize],
                "LIFT",
                "PAUSE",
            ),
            Phase::Flying(_) => ("GLIDING", "LIFT", "PAUSE"),
            Phase::Paused => ("PAUSED", "RESUME", "RESUME"),
            Phase::Landed if self.record => ("NEW BEST", "RETRY", "PAUSE"),
            Phase::Landed => ("LANDED", "RETRY", "PAUSE"),
        };
        let mut fields = Vec::with_capacity(ROWS + 6);
        fields.extend([
            self.score.to_string(),
            self.best.to_string(),
            status.into(),
            primary.into(),
            secondary.into(),
        ]);
        let mut masks = [[b'0'; COLS]; ROWS];
        for gate in self.gates {
            if let Some(bit) = masks[gate.lane].get_mut(gate.col as usize) {
                *bit = b'1';
            }
        }
        fields.extend(
            masks
                .into_iter()
                .map(|mask| String::from_utf8_lossy(&mask).into_owned()),
        );
        fields.push(self.frame().to_string());
        fields
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn display_contract_and_immediate_wing_response() {
        let now = Instant::now();
        let mut game = Flight::new(72);
        game.open(now);
        assert!(game.update(now));
        assert!(!game.update(now + ms(5000)));
        let fields = game.fields();
        assert_eq!(fields.len(), ROWS + 6);
        assert_eq!(&fields[0..5], ["0", "72", "READY", "START", "PAUSE"]);
        assert_eq!(fields.last().unwrap(), "32");
        for line in &fields[5..5 + ROWS] {
            assert_eq!(line.len(), COLS);
            assert!(line.bytes().all(|b| matches!(b, b'0' | b'1')));
        }
        assert_eq!(fields[7].as_bytes()[29], b'1');
        game.press(1, now);
        game.press(100, now);
        assert_eq!(game.fields(), fields);
        game.press(0, now);
        assert_eq!(game.frame(), 33);
        assert!(game.update(now));
        assert!(!game.update(now + ms(5)));
        assert!(game.update(now + ms(35)));
        assert!(pilot_y(game.frame()) < HEIGHT / 2);
        game.update(now + ms(375));
        let old = game.frame();
        assert_eq!(old % 2, 0);
        game.press(0, now + ms(375));
        assert!(game.update(now + ms(375)));
        assert_eq!(game.frame(), old + 1);
    }

    #[test]
    fn taps_and_irregular_refresh_use_the_same_simulation() {
        let start = Instant::now();
        let mut frequent = Flight::new(0);
        let mut sparse = Flight::new(0);
        frequent.press(0, start);
        sparse.press(0, start);
        for t in (0..1960).step_by(5) {
            let now = start + ms(t);
            frequent.update(now);
            if t % 510 == 0 {
                frequent.press(0, now);
                sparse.press(0, now);
            }
        }
        let end = start + ms(1960);
        frequent.update(end);
        sparse.update(end);
        assert_eq!(frequent.fields(), sparse.fields());
        assert_eq!(frequent.y, sparse.y);
        assert!(matches!(frequent.phase, Phase::Flying(_)));
        assert!(frequent.score >= 6);
    }

    #[test]
    fn pause_reopen_and_long_stalls_freeze_position_and_score() {
        let start = Instant::now();
        let mut game = Flight::new(0);
        game.press(0, start);
        game.press(1, start + ms(175));
        let paused = game.fields();
        assert_eq!(&paused[2..5], ["PAUSED", "RESUME", "RESUME"]);
        game.update(start + ms(6000));
        game.press(0, start + ms(6000));
        game.open(start + ms(8000));
        assert_eq!(game.fields(), paused);
        game.press(1, start + ms(9000));
        game.update(start + ms(10501));
        assert_eq!(game.fields(), paused);
        game.press(1, start + ms(11000));
        game.update(start + ms(11500));
        assert_eq!(game.ticks, 67);
    }

    #[test]
    fn hitbox_matches_lit_gate_edges_and_retry_keeps_best() {
        let start = Instant::now();
        let mut game = Flight::new(71);
        game.press(0, start);
        let original = game.seed;
        game.press(0, start + ms(1200));
        assert_eq!(game.fields()[3], "RETRY");
        game.press(0, start + ms(1500));
        assert_ne!(original, game.seed);
        assert_eq!(game.best(), 71);
        for lane in 0..ROWS {
            let (top, bottom) = opening(lane);
            let gate = Gate { col: 9, lane };
            assert!(gate.hits(top + HALF_HEIGHT - 1));
            assert!(!gate.hits(top + HALF_HEIGHT));
            assert!(!gate.hits(bottom - HALF_HEIGHT));
            assert!(gate.hits(bottom - HALF_HEIGHT + 1));
        }
        game.gates[0] = Gate { col: 9, lane: 0 };
        game.update(start + ms(1510));
        assert!(game.phase == Phase::Landed);
        assert_eq!(game.score, 0);
    }

    #[test]
    fn center_bonus_awarded_once_only_after_full_clear() {
        let mut game = Flight::new(0);
        let start = Instant::now();
        game.press(0, start);
        game.gates[0].col = 9;
        game.update(start + ms(90));
        assert_eq!(game.score, 0);
        assert!(game.centered);
        game.update(start + ms(300));
        assert_eq!(game.score, 7);
        assert_eq!(game.fields()[2], "FLOW +7");
        game.press(0, start + ms(510));
        game.update(start + ms(930));
        assert_eq!(game.fields()[2], "GLIDING");
        assert_eq!(game.best(), 7);
    }

    #[test]
    fn flow_chain_caps_and_a_wide_pass_resets_it() {
        let mut game = Flight::new(0);
        game.press(0, Instant::now());
        for (height, bonus, streak) in [
            (384, 7, 1),
            (406, 9, 2),
            (384, 11, 3),
            (384, 11, 3),
            (472, 5, 0),
        ] {
            let before = game.score;
            game.gates[0] = Gate { col: 9, lane: 2 };
            for _ in 0..4 {
                game.scroll = STRIDE * SCALE - 1;
                game.y = height * SCALE;
                game.velocity = 0;
                game.step();
            }
            assert_eq!(game.score - before, bonus);
            assert_eq!(game.streak, streak);
        }
    }

    #[test]
    fn visibility_budget_and_edge_clipping() {
        assert_eq!(ROWS * COLS + FRAMES, 256);
        assert_eq!(gate_left(0) + GATE_W, STRIDE);
        assert_eq!(gate_left(COLS as i32 - 1), WIDTH - STRIDE);
        assert!(pilot_y(0) >= 30 && pilot_y(FRAMES - 1) <= HEIGHT - 30);
        let mut game = Flight::new(0);
        game.press(0, Instant::now());
        let mut prior = game.fields();
        for _ in 0..800 {
            game.y = HEIGHT / 2 * SCALE;
            game.velocity = 0;
            game.step();
            let next = game.fields();
            let range = 5..5 + ROWS;
            let changed = next[range.clone()]
                .iter()
                .zip(&prior[range])
                .map(|(a, b)| a.bytes().zip(b.bytes()).filter(|(x, y)| x != y).count())
                .sum::<usize>();
            assert!(changed <= 4, "expected at most two moving gate pairs");
            prior = next;
        }
    }

    #[test]
    fn simple_lift_strategy_can_clear_even_the_fastest_stage() {
        let start = Instant::now();
        let mut game = Flight::new(0);
        game.press(0, start);
        for t in (30..=120_000).step_by(30) {
            let now = start + ms(t);
            game.update(now);
            assert!(matches!(game.phase, Phase::Flying(_)), "landed at {t} ms");
            let target = game
                .gates
                .iter()
                .find(|g| gate_left(g.col) + GATE_W > PLAYER_X - HALF_HULL)
                .unwrap();
            let (top, bottom) = opening(target.lane);
            if game.velocity > 0 && game.y >= ((top + bottom) / 2 + 34) * SCALE {
                game.press(0, now);
            }
        }
        assert!(game.score > 650);
    }
}
