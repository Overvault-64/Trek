//! Who does what in a row of characters: most of the time, nothing but stand and breathe. Now
//! and then one of them does one thing, and it spreads: a glance a neighbour notices, a look two
//! of them share, something off to one side that they turn to one after the other. A hop is
//! rare and has a reason. A pointer that moves is followed, the nearest first; the one it comes
//! to greets it in its own way; and the one a card speaks of stands up straight.

use crate::actor::{Actor, Attention, Blink, Dice, Greeting, Hold};
use crate::rig::sstep;

/// What is going on around the row at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Around {
    /// Where the pointer is on the page, if it is over it.
    pub pointer: Option<(f32, f32)>,
    /// It moved a moment ago.
    pub moving: bool,
    /// Which of them it is on.
    pub over: Option<usize>,
    /// Which of them something else on the page speaks of, as a card under the pointer does.
    pub perk: Option<usize>,
}

/// A look the stage asks of one of them for a while.
#[derive(Clone, Copy, Debug)]
struct Cue {
    from: f64,
    until: f64,
    at: Attention,
    pace: f32,
    /// It goes before the pointer.
    first: bool,
}

#[derive(Debug, Default)]
struct Seat {
    cues: Vec<Cue>,
    /// From when it follows the pointer: it notices in its turn.
    follows: Option<f64>,
    /// Until when it stays with the pointer after that has come to rest.
    lingers: f64,
    /// When the pointer came to it, if it hasn't made up its mind about that yet.
    came: Option<f64>,
    /// When it greeted the pointer that is on it, and when it last greeted one.
    greeted: Option<f64>,
    last_greeting: f64,
    /// What it attended to last, to tell a new look from a held one.
    looked: Option<Attention>,
}

/// Blinks nearer than this to each other read as one.
const APART: f64 = 0.32;
/// From one hop to the next, at least.
const BETWEEN_HOPS: f64 = 45.;
/// A pointer has to stay this long with one of them to be greeted: one that only passes is
/// looked at.
const DWELL: f64 = 0.45;
/// Two heads that set off within this of each other turn in step.
const IN_STEP: f64 = 0.34;

pub struct Stage {
    t: f64,
    dice: Dice,
    seats: Vec<Seat>,
    /// Until when the row's own business lasts, and when the next begins.
    busy_until: f64,
    next: f64,
    /// A hop still to come: when, whose, and who stands with it.
    hop: Option<(f64, usize, usize)>,
    /// Who looked somewhere last.
    last: Option<usize>,
    last_hop: f64,
    moving: bool,
    over: Option<usize>,
    perk: Option<usize>,
    /// Blinks the stage asked for, by when they begin.
    blinks: Vec<f64>,
    seed: u64,
}

impl Stage {
    /// A row of `count`. `seed` sets what happens when.
    pub fn new(count: usize, seed: u64) -> Self {
        let mut dice = Dice::new(seed);
        let next = dice.between(2., 3.2) as f64;
        let seat = || Seat {
            last_greeting: -60.,
            ..Seat::default()
        };
        Stage {
            t: 0.,
            dice,
            seats: (0..count).map(|_| seat()).collect(),
            busy_until: 0.,
            next,
            hop: None,
            last: None,
            last_hop: -BETWEEN_HOPS / 2.,
            moving: false,
            over: None,
            perk: None,
            blinks: vec![],
            seed,
        }
    }

    /// A number for the one in `seat` to blink and breathe by: its own, and another each time
    /// the row is made, so a page doesn't open the same way twice.
    pub fn number(&self, seat: usize) -> u32 {
        let mut dice = Dice::new(
            self.seed
                .wrapping_add(1 + seat as u64)
                .wrapping_mul(0x2545_f491),
        );
        (dice.roll() * 16_000_000.) as u32 + 1 + seat as u32
    }

    /// `dt` seconds on: tells each of `actors` what to attend to and how to hold itself. Whoever
    /// draws them steps them afterwards.
    pub fn direct(&mut self, actors: &mut [&mut Actor], dt: f32, around: Around) {
        let count = actors.len();
        if count != self.seats.len() {
            return;
        }
        self.t += dt.clamp(0., 0.1) as f64;
        let t = self.t;
        let pointer = around.pointer;
        let moving = around.moving && pointer.is_some();
        let (over, perk) = (
            around.over.filter(|i| *i < count),
            around.perk.filter(|i| *i < count),
        );

        // A pointer that starts to move is noticed by the nearest first, and what the row was
        // doing by itself is over.
        if moving && !self.moving {
            let x = pointer.map_or(0., |p| p.0);
            let mut order: Vec<usize> = (0..count).collect();
            order.sort_by(|a, b| {
                let far = |i: &usize| (actors[*i].place.x - x).abs();
                far(a).total_cmp(&far(b))
            });
            for (rank, i) in order.into_iter().enumerate() {
                let late = 0.04 + 0.085 * rank as f32 + self.dice.between(0., 0.05);
                self.seats[i].follows = Some(t + late as f64);
                self.seats[i].cues.retain(|cue| cue.first);
            }
            self.busy_until = t;
            self.hop = None;
        }
        // Once it rests they come home one by one.
        if !moving && self.moving {
            for seat in &mut self.seats {
                seat.follows = None;
                seat.lingers = t + self.dice.between(0., 0.9) as f64;
            }
            self.next = t + self.dice.between(3., 5.) as f64;
        }
        self.moving = moving;

        // The one a card speaks of stands up straight, and those beside it look who it is.
        if perk != self.perk {
            if let Some(i) = perk {
                actors[i].bob(-0.045, 0.02);
                let face = actors[i].face();
                for (side, late) in [(-1isize, 0.26), (1, 0.62)] {
                    if let Some(n) = i.checked_add_signed(side).filter(|n| *n < count) {
                        self.seats[n].cues.push(Cue {
                            from: t + late,
                            until: t + late + 1.15,
                            at: Attention::At(face.0, face.1),
                            pace: 0.85,
                            first: true,
                        });
                    }
                }
            }
            self.perk = perk;
        }

        // The one the pointer stays with greets it, if it hasn't just done so.
        if over != self.over {
            if let Some(i) = self.over {
                self.seats[i].greeted = None;
                self.seats[i].came = None;
            }
            if let Some(i) = over {
                self.seats[i].came = Some(t);
            }
            self.over = over;
        }
        if let Some(i) = over.filter(|i| self.seats[*i].came.is_some_and(|at| t - at >= DWELL)) {
            self.seats[i].came = None;
            if t - self.seats[i].last_greeting > 6. {
                self.seats[i].greeted = Some(t);
                self.seats[i].last_greeting = t;
                self.greet(actors, i, pointer);
            }
        }

        // Left alone, the row has its own small business, one thing at a time.
        let alone = !moving && perk.is_none() && over.is_none();
        if alone && t >= self.next && t >= self.busy_until {
            // Not as somebody blinks: that would be two things at once. A blink that is its
            // own to come waits for the look; one under way or asked for doesn't.
            let blinking = |actor: &&mut Actor| {
                let mut due = actor.blinks_due();
                if actor.hold.blinks {
                    due.pop();
                }
                due.into_iter().any(|due| (-0.32..0.45).contains(&due))
            };
            if !actors.iter().any(blinking) {
                self.begin(actors);
            }
        }
        if let Some((_, who, with)) = self.hop.filter(|(at, ..)| *at <= t) {
            self.hop = None;
            if alone {
                // Only the one it looked at feels it land: the rest stand as they stood.
                actors[who].hop(Some(actors[who].temper.hop * 0.8));
                actors[with].bob(0.05, 0.66);
                self.last_hop = t;
            }
        }

        let due: Vec<Vec<f32>> = actors.iter().map(|actor| actor.blinks_due()).collect();
        for (i, (seat, actor)) in self.seats.iter_mut().zip(actors.iter_mut()).enumerate() {
            seat.cues.retain(|cue| cue.until > t);
            let cue = seat.cues.iter().rev().find(|cue| cue.from <= t).copied();
            let mine = over == Some(i) || perk == Some(i);
            let (at, pace) = match cue {
                Some(cue) if cue.first => (cue.at, cue.pace),
                _ if pointer.is_some() && mine => (Attention::Pointer, 1.),
                _ if moving && seat.follows.is_some_and(|from| t >= from) => {
                    (Attention::Pointer, 1.)
                }
                // It stays with a pointer that has just come to rest a moment longer.
                _ if !moving && pointer.is_some() && t < seat.lingers => (Attention::Pointer, 1.),
                Some(cue) => (cue.at, cue.pace),
                None => (Attention::Toward(0., 0.), 0.85),
            };
            actor.look(at, pace);
            // Eyes that go somewhere new often blink on the way, if nobody else is about to.
            let new = seat.looked.is_some_and(|was| was != at) && at != Attention::Pointer;
            let when = t + 0.04;
            let others = due.iter().enumerate().filter(|(n, _)| *n != i);
            // Nor if it is about to blink anyway: two in a row read as a flutter.
            let own = due[i].iter().any(|own| (-0.7..1.1).contains(own));
            let clear = !own
                && free(&self.blinks, when)
                && others
                    .flat_map(|(_, due)| due)
                    .all(|other| (t + *other as f64 - when).abs() >= APART);
            if new && clear && self.dice.roll() < 0.4 {
                actor.blink(0.04, Blink::Full);
                self.blinks.push(when);
            }
            seat.looked = Some(at);
            actor.hold = hold(
                actor.temper.greeting,
                seat,
                over == Some(i),
                perk == Some(i),
                t,
            );
        }

        // No two blink together: of two that would, the later one's own next blink waits. And
        // nobody blinks just as another's look begins.
        let looks: Vec<(f64, usize)> = (self.seats.iter().enumerate())
            .flat_map(|(i, seat)| seat.cues.iter().map(move |cue| (cue.from, i)))
            .collect();
        self.blinks.retain(|at| *at > t - 1.);
        let mut taken = self.blinks.clone();
        let mut own = vec![];
        for (i, actor) in actors.iter().enumerate() {
            let mut due = actor.blinks_due();
            if actor.hold.blinks {
                own.extend(due.pop().map(|at| (t + at as f64, i)));
            }
            taken.extend(due.into_iter().map(|at| t + at as f64));
        }
        own.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (at, i) in own {
            let mut others = looks.iter().filter(|(_, who)| *who != i);
            if free(&taken, at) && !others.any(|(from, _)| (-0.5..0.45).contains(&(at - from))) {
                taken.push(at);
            } else {
                let wait = self.dice.between(0.4, 0.9);
                actors[i].put_off_blink(wait);
                taken.push(at + wait as f64);
            }
        }
    }

    /// `i` hops, and those beside it feel it land.
    fn hop_now(&mut self, actors: &mut [&mut Actor], i: usize, height: Option<f32>) {
        actors[i].hop(height);
        self.last_hop = self.t;
        for n in [i.wrapping_sub(1), i + 1] {
            if n < actors.len() {
                actors[n].bob(0.05, 0.66);
            }
        }
    }

    /// What `i` does for the pointer that has stayed with it.
    fn greet(&mut self, actors: &mut [&mut Actor], i: usize, pointer: Option<(f32, f32)>) {
        let t = self.t;
        // One slow blink, and its own next one waits until that is well over.
        let mut slow_blink = |actor: &mut Actor, after: f32| {
            if free(&self.blinks, t + after as f64) {
                actor.blink(after, Blink::Slow);
                self.blinks.push(t + after as f64);
                let own = actor.blinks_due().pop().unwrap_or(9.);
                actor.put_off_blink((after + 1.6 - own).max(0.));
            }
        };
        match actors[i].temper.greeting {
            Greeting::Hop => self.hop_now(actors, i, None),
            Greeting::EarsUp => self.hop_now(actors, i, Some(0.075)),
            Greeting::SlowBlink => slow_blink(actors[i], 0.3),
            Greeting::Shy => {
                // Down and away first, then back up at it from under its brows.
                let away = match pointer {
                    Some((x, _)) if x > actors[i].place.x => -1.,
                    _ => 1.,
                };
                slow_blink(actors[i], 0.12);
                self.seats[i].cues.push(Cue {
                    from: t + 0.08,
                    until: t + 1.5,
                    at: Attention::Toward(0.62 * away, 0.6),
                    pace: 0.75,
                    first: true,
                });
                actors[i].bob(0.05, 0.1);
            }
            Greeting::Wiggle => {
                actors[i].bob(0.05, 0.05);
                actors[i].bob(0.04, 0.42);
            }
            Greeting::Nod => actors[i].bob(0.045, 0.14),
            Greeting::Croak => actors[i].bob(0.05, 0.08),
            Greeting::Puff => actors[i].bob(-0.06, 0.03),
        }
    }

    /// Asks `i` for a look, from `from` for `held` seconds. When it ends.
    fn cue(&mut self, i: usize, from: f64, held: f32, at: Attention, pace: f32) -> f64 {
        let until = from + held as f64;
        self.seats[i].cues.push(Cue {
            from,
            until,
            at,
            pace,
            first: false,
        });
        until
    }

    /// Starts one small moment of the row's own: one of them looks somewhere, and about every
    /// third time the one beside it notices. Now and then two share a look and one of them hops.
    fn begin(&mut self, actors: &mut [&mut Actor]) {
        let t = self.t;
        let count = actors.len();
        if count == 0 {
            return;
        }
        // They take turns: not the one who looked last.
        let mut who = ((self.dice.roll() * count as f32) as usize).min(count - 1);
        if Some(who) == self.last && count > 1 {
            who = (who + 1 + (self.dice.roll() * (count - 1) as f32) as usize) % count;
        }
        self.last = Some(who);
        let side: isize = match who {
            0 => 1,
            w if w + 1 == count => -1,
            _ if self.dice.roll() < 0.5 => -1,
            _ => 1,
        };
        let beside = who.checked_add_signed(side).filter(|n| *n < count);
        // When the head of `next` may be told to go, so that it doesn't set off with the head
        // of `who`, which is told now: each has its own wait before its head moves.
        let after = |pace: f32, next: usize, next_pace: f32, least: f32| {
            let head = t + (actors[who].head_delay() / pace) as f64;
            (t + least as f64).max(head + IN_STEP - (actors[next].head_delay() / next_pace) as f64)
        };
        let hop = t > 12. && t - self.last_hop > BETWEEN_HOPS && self.dice.roll() < 0.35;
        let mut end;
        match beside {
            Some(n) if hop => {
                // Two of them share a look, and that is reason enough for a hop.
                let (a, b) = (actors[who].face(), actors[n].face());
                let held = self.dice.between(1.9, 2.4);
                end = self.cue(who, t, held, Attention::At(b.0, b.1), 0.85);
                let from = after(0.85, n, 0.8, 0.46);
                end = end.max(self.cue(n, from, held + 0.1, Attention::At(a.0, a.1), 0.8));
                let off = from + 0.6;
                self.hop = Some((off, who, n));
                self.last_hop = off;
                end = end.max(off + 1.6);
            }
            _ => {
                // A look off to one side, or at the one beside it.
                let to = match beside {
                    Some(n) if self.dice.roll() < 0.25 => {
                        let face = actors[n].face();
                        Attention::At(face.0, face.1)
                    }
                    _ => Attention::Toward(
                        side as f32 * self.dice.between(0.5, 0.9),
                        self.dice.between(-0.3, 0.2),
                    ),
                };
                let held = self.dice.between(1.6, 2.8);
                end = self.cue(who, t, held, to, 0.8);
                if let Some(n) = beside.filter(|_| self.dice.roll() < 0.3) {
                    let face = actors[who].face();
                    let from = after(0.8, n, 0.9, self.dice.between(0.5, 0.8));
                    let held = self.dice.between(1., 1.5);
                    end = end.max(self.cue(n, from, held, Attention::At(face.0, face.1), 0.9));
                }
            }
        }
        self.busy_until = end + 0.9;
        self.next = (t + self.dice.between(6., 9.) as f64).max(self.busy_until + 0.6);
    }
}

/// Whether a blink at `at` would be by itself.
fn free(taken: &[f64], at: f64) -> bool {
    taken.iter().all(|other| (other - at).abs() >= APART)
}

/// How one of them holds itself: the pointer on it, a card speaking of it, or neither.
fn hold(greeting: Greeting, seat: &Seat, over: bool, perk: bool, t: f64) -> Hold {
    let mut hold = Hold::default();
    if perk {
        // Ready: taller, brows and ears up, eyes wide.
        hold.tall = 0.13;
        hold.brow = 5.;
        hold.pop = 0.05;
        hold.ears = (1.5, -4.);
        hold.cheek = 0.4;
        return hold;
    }
    let since = match seat.greeted {
        Some(at) if over => (t - at) as f32,
        _ => return hold,
    };
    hold.cheek = 0.7;
    match greeting {
        Greeting::Hop => hold.brow = 1.5,
        Greeting::EarsUp => {
            // Ears together and up, as one that listens.
            hold.ears = (-2.5, -4.);
            hold.brow = 3.;
            hold.tall = 0.03;
        }
        Greeting::SlowBlink => {
            hold.tilt = 0.055;
            hold.lids = (0.1, 0.22);
            hold.lid_speed = 7.;
            hold.cheek = 0.9;
        }
        Greeting::Shy => {
            // Smaller, chin down.
            hold.tall = -0.05;
            hold.tilt = -0.06;
            hold.nod = 0.3;
            hold.lids = (0.08, 0.25);
            hold.lid_speed = 7.;
        }
        Greeting::Wiggle => {
            // Hips and head from side to side, and it dies away.
            let ring = (-1.1 * since).exp();
            hold.ears = (4.5, -1.5);
            hold.cheek = 1.;
            hold.sway = 22. * ring * (6. * since).sin();
            hold.tilt = 0.09 * ring * (6. * since + 0.6).sin();
        }
        Greeting::Nod => {
            // Down, held a moment, and up again; then it listens.
            let down = sstep(0., 0.22, since) * (1. - sstep(0.6, 1.05, since));
            hold.nod = 1.2 * down;
            hold.dip = 14. * down;
            hold.tall = -0.04 * down;
            hold.brow = 1.5;
        }
        Greeting::Croak => {
            // Twice, low in its body, and then it only looks.
            let swell =
                |at: f32| sstep(at, at + 0.14, since) * (1. - sstep(at + 0.34, at + 0.6, since));
            let full = swell(0.1) + swell(0.85);
            hold.chest = 0.34 * full;
            // Its chin comes up as its throat fills.
            hold.nod = -0.35 * full;
            hold.tall = -0.03;
            hold.pop = 0.06;
            hold.brow = 2.;
        }
        Greeting::Puff => {
            // Chest out, a little taller, eyes wide.
            hold.chest = 0.2;
            hold.tall = 0.06;
            hold.nod = -0.3;
            hold.pop = 0.06;
            hold.brow = 4.;
            hold.lean = -0.015;
        }
    }
    hold
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::{Place, temper};
    use crate::rig::{NAMES, rig};
    use crate::warp::Pose;
    use crate::warp::tests::puppet;

    const FRAME: f32 = 1. / 60.;

    fn row() -> Vec<Actor> {
        let one = |(i, name): (usize, &&str)| {
            let puppet = puppet(rig(name).unwrap(), 124);
            let mut actor = Actor::new(temper(name).unwrap(), &puppet, i as u32 + 1);
            actor.place = Place {
                x: 60. + 90. * i as f32,
                floor: 200.,
                size: 82.,
            };
            actor
        };
        NAMES.iter().enumerate().map(one).collect()
    }

    /// The row for `seconds` with `around` it; every frame's poses.
    fn play(stage: &mut Stage, row: &mut [Actor], seconds: f32, around: Around) -> Vec<Vec<Pose>> {
        let frame = |_| {
            let mut all: Vec<&mut Actor> = row.iter_mut().collect();
            stage.direct(&mut all, FRAME, around);
            (all.iter_mut())
                .map(|actor| actor.step(FRAME, around.pointer))
                .collect()
        };
        (0..(seconds * 60.) as usize).map(frame).collect()
    }

    /// The frames in which something starts for one of them, and for whom.
    fn starts(frames: &[Vec<Pose>], began: fn(&Pose, &Pose) -> bool) -> Vec<(usize, usize)> {
        let mut all = vec![];
        for (f, pair) in frames.windows(2).enumerate() {
            for (i, (was, is)) in pair[0].iter().zip(&pair[1]).enumerate() {
                if began(was, is) {
                    all.push((f, i));
                }
            }
        }
        all
    }

    /// How near in frames two of them come to starting together.
    fn nearest(starts: &[(usize, usize)]) -> usize {
        let apart =
            |pair: &[(usize, usize)]| (pair[0].1 != pair[1].1).then(|| pair[1].0 - pair[0].0);
        starts
            .windows(2)
            .filter_map(apart)
            .min()
            .unwrap_or(usize::MAX)
    }

    #[test]
    fn no_two_blink_together_in_five_minutes() {
        for seed in [1, 2, 3] {
            let (mut stage, mut row) = (Stage::new(8, seed), row());
            let frames = play(&mut stage, &mut row, 300., Around::default());
            let blinks = starts(&frames, |was, is| was.lid < 0.5 && is.lid >= 0.5);
            assert!(blinks.len() > 300, "they do blink: {}", blinks.len());
            assert!(nearest(&blinks) >= 12, "{} frames apart", nearest(&blinks));
        }
    }

    /// Whether one of them is doing anything but stand, breathe and blink.
    fn moving(pose: &Pose) -> bool {
        pose.yaw.abs() >= 0.05 || pose.gx.abs() >= 0.2 || pose.lift > 0. || pose.squash.abs() > 0.02
    }

    #[test]
    fn left_alone_the_row_keeps_its_pace() {
        let (mut noticed, mut all) = (0, 0);
        for seed in 1..=8 {
            let (mut stage, mut row) = (Stage::new(8, seed), row());
            let frames = play(&mut stage, &mut row, 300., Around::default());
            // A look begins with the eyes, the head still where it was.
            let looks = starts(&frames, |was, is| {
                was.gx.abs() < 0.2 && is.gx.abs() >= 0.2 && is.yaw.abs() < 0.03
            });
            // The first comes soon after the page opens.
            let first = looks[0].0 as f32 / 60.;
            assert!(
                (2. ..4.3).contains(&first),
                "seed {seed}: the first look at {first} s"
            );
            // A moment is one look and what follows it closely. One about every 6 to 9
            // seconds, and about every third time the one beside notices.
            let mut moments: Vec<(usize, usize)> = vec![];
            for &(frame, _) in &looks {
                match moments.last_mut() {
                    Some((from, many)) if frame - *from < 150 => *many += 1,
                    _ => moments.push((frame, 1)),
                }
            }
            let gaps: Vec<f32> = (moments.windows(2))
                .map(|pair| (pair[1].0 - pair[0].0) as f32 / 60.)
                .collect();
            let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
            assert!(
                (6.5..8.5).contains(&mean),
                "seed {seed}: a moment every {mean} s"
            );
            let (least, most) = gaps
                .iter()
                .fold((f32::MAX, 0f32), |(a, b), gap| (a.min(*gap), b.max(*gap)));
            assert!(
                least > 5. && most < 11.,
                "seed {seed}: from {least} to {most} s apart"
            );
            noticed += moments.iter().filter(|(_, many)| *many > 1).count();
            all += moments.len();
            // Never more than two of them at once, and never twelve seconds of nothing.
            let busy = |poses: &Vec<Pose>| poses.iter().filter(|pose| moving(pose)).count();
            let most = frames.iter().map(busy).max().unwrap_or(0);
            assert!(most <= 2, "seed {seed}: {most} at once");
            let mut still = 0;
            for poses in &frames {
                still = if busy(poses) == 0 { still + 1 } else { 0 };
                assert!(still < 12 * 60, "seed {seed}: twelve seconds of nothing");
            }
            // No two start a look or turn a head in step.
            assert!(nearest(&looks) >= 12, "{} frames apart", nearest(&looks));
            let turns = starts(&frames, |was, is| {
                was.yaw.abs() < 0.05 && is.yaw.abs() >= 0.05
            });
            assert!(nearest(&turns) >= 6, "{} frames apart", nearest(&turns));
            // Nor does one of them blink as another's look begins.
            let mut both = starts(&frames, |was, is| was.lid < 0.5 && is.lid >= 0.5);
            both.extend(&looks);
            both.sort();
            assert!(nearest(&both) >= 9, "{} frames apart", nearest(&both));
            // And still it is calm: nearly always nearly all of them only stand.
            let standing = frames.iter().flatten().filter(|pose| !moving(pose)).count();
            assert!(
                standing * 10 > frames.len() * 8 * 9,
                "seed {seed}: {standing}"
            );
        }
        // About every third time the one beside it notices.
        let share = noticed as f32 / all as f32;
        assert!((0.25..0.42).contains(&share), "noticed {share} of the time");
    }

    #[test]
    fn a_hop_is_rare_and_one_at_a_time() {
        let (mut stage, mut row) = (Stage::new(8, 9), row());
        let frames = play(&mut stage, &mut row, 600., Around::default());
        let up = |poses: &Vec<Pose>| poses.iter().filter(|pose| pose.lift > 1.).count();
        assert!(frames.iter().all(|poses| up(poses) <= 1));
        let hops = starts(&frames, |was, is| was.lift <= 1. && is.lift > 1.);
        assert!((1..=20).contains(&hops.len()), "{hops:?}");
        for pair in hops.windows(2) {
            assert!(pair[1].0 - pair[0].0 > 40 * 60, "{hops:?}");
        }
    }

    #[test]
    fn a_moving_pointer_is_noticed_by_the_nearest_first() {
        let (mut stage, mut row) = (Stage::new(8, 4), row());
        play(&mut stage, &mut row, 2., Around::default());
        // It comes in at the far left.
        let there = Around {
            pointer: Some((0., 120.)),
            moving: true,
            ..Around::default()
        };
        let frames = play(&mut stage, &mut row, 1.5, there);
        let when = |i: usize| frames.iter().position(|poses| poses[i].gx < -0.3);
        let (near, far) = (
            when(0).expect("the nearest looks"),
            when(7).expect("the furthest"),
        );
        assert!(far >= near + 20, "{near} then {far}");
        // Once it has rested they are home again, before the row is back at its own business.
        let rested = Around {
            moving: false,
            ..there
        };
        let frames = play(&mut stage, &mut row, 2.7, rested);
        let last = frames.last().unwrap();
        assert!(last.iter().all(|pose| pose.yaw.abs() < 0.12), "{last:?}");
    }

    #[test]
    fn a_pointer_that_only_passes_is_looked_at_and_no_more() {
        let (mut stage, mut row) = (Stage::new(8, 4), row());
        play(&mut stage, &mut row, 1.5, Around::default());
        let mut frames = vec![];
        // Across all of them, a third of a second on each.
        for i in 0..8 {
            let on = Around {
                pointer: Some((row[i].place.x, 150.)),
                moving: true,
                over: Some(i),
                perk: None,
            };
            frames.extend(play(&mut stage, &mut row, 0.33, on));
        }
        frames.extend(play(&mut stage, &mut row, 1.5, Around::default()));
        let poses = || frames.iter().flatten();
        assert!(poses().all(|pose| pose.lift == 0. && pose.cheek.abs() < 0.05));
        assert!(poses().all(|pose| pose.lid_lo < 0.02 && pose.squash.abs() < 0.03));
        assert!(poses().any(|pose| pose.gx.abs() > 0.3), "they did look");
    }

    #[test]
    fn time_away_brings_no_jump_and_no_burst() {
        let (mut stage, mut row) = (Stage::new(8, 2), row());
        let before = play(&mut stage, &mut row, 20., Around::default())
            .pop()
            .unwrap();
        // An hour on another page, or asleep, comes as one long step.
        let mut all: Vec<&mut Actor> = row.iter_mut().collect();
        stage.direct(&mut all, 3600., Around::default());
        let after: Vec<Pose> = all
            .iter_mut()
            .map(|actor| actor.step(3600., None))
            .collect();
        for (was, is) in before.iter().zip(&after) {
            assert!((is.yaw - was.yaw).abs() < 0.1 && (is.lift - was.lift).abs() < 1.);
            assert!((is.sway - was.sway).abs() < 2. && (is.squash - was.squash).abs() < 0.05);
        }
        // And what follows is as calm as ever.
        let frames = play(&mut stage, &mut row, 4., Around::default());
        let blinks = starts(&frames, |was, is| was.lid < 0.5 && is.lid >= 0.5);
        assert!(blinks.len() <= 14 && nearest(&blinks) >= 12, "{blinks:?}");
        assert!(frames.iter().flatten().all(|pose| pose.lift == 0.));
        let turned = |poses: &Vec<Pose>| poses.iter().filter(|pose| pose.yaw.abs() > 0.05).count();
        assert!(frames.iter().all(|poses| turned(poses) <= 3));
    }

    #[test]
    fn each_greets_the_pointer_in_its_own_way() {
        let mut ways = vec![];
        for i in 0..8 {
            let (mut stage, mut row) = (Stage::new(8, 4), row());
            play(&mut stage, &mut row, 1.5, Around::default());
            let on = Around {
                pointer: Some((row[i].place.x, 150.)),
                moving: true,
                over: Some(i),
                perk: None,
            };
            let frames = play(&mut stage, &mut row, 2.2, on);
            let most = |of: fn(&Pose) -> f32| {
                let all = frames.iter().map(|poses| of(&poses[i]));
                all.fold(0f32, f32::max)
            };
            assert!(most(|p| p.cheek) > 0.4, "{} is glad", NAMES[i]);
            ways.push((
                most(|p| p.lift) > 50.,
                most(|p| p.lift) > 4.,
                most(|p| p.roll.abs()) > 0.03,
                most(|p| p.pitch) > 0.1,
                most(|p| p.breath) > 0.18,
                most(|p| p.squash) > 0.035,
                most(|p| p.lid_lo) > 0.1,
                most(|p| p.sway.abs()) > 5.,
            ));
        }
        // Each in a way of its own that shows: no two alike.
        let all = ways.len();
        ways.sort();
        ways.dedup();
        assert_eq!(ways.len(), all, "{ways:?}");
    }

    #[test]
    fn the_one_a_card_speaks_of_stands_up_and_its_neighbours_look() {
        let (mut stage, mut row) = (Stage::new(8, 4), row());
        play(&mut stage, &mut row, 1.5, Around::default());
        let card = Around {
            pointer: Some((330., 420.)),
            moving: true,
            over: None,
            perk: Some(3),
        };
        let frames = play(&mut stage, &mut row, 1.4, card);
        let most = |i: usize, of: fn(&Pose) -> f32| {
            let all = frames.iter().map(|poses| of(&poses[i]));
            all.fold(f32::MIN, f32::max)
        };
        assert!(most(3, |p| p.brow) > 2.5 && most(3, |p| -p.squash) > 0.01);
        // The one on its left looks right at it, though the pointer is elsewhere.
        assert!(most(2, |p| p.gx) > 0.3, "{}", most(2, |p| p.gx));
        assert!(most(6, |p| p.brow) < 0.5);
        // The card left alone, it is at ease again.
        let frames = play(&mut stage, &mut row, 2., Around::default());
        assert!(frames.last().unwrap()[3].brow.abs() < 0.2);
    }
}
