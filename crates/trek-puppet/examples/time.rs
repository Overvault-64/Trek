//! How long the row of eight takes to draw, on this computer.
//!
//!     cargo run --release -p trek-puppet --example time -- <folder> [points to a pixel]
//!
//! The folder holds `fox-dressed.rgba` and `.eyes`, and the same for `kitten-dressed`: the
//! app's pictures as bare bytes and their baked eyes.

use std::time::{Duration, Instant};

use trek_puppet::{
    Actor, Attention, Eyes, FOX, FOX_TEMPER, KITTEN, KITTEN_TEMPER, Order, Place, Puppet,
};

/// The row on the empty Bots page, in points.
const ROW: [f32; 8] = [62., 72., 82., 102., 102., 82., 72., 62.];

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("the folder with the pictures");
    let scale: f32 = args.next().map_or(2., |s| s.parse().expect("a number"));
    // One scene only, by its number, or none of them with 9: for counting a scene's work from outside.
    let only: Option<usize> = args.next().map(|s| s.parse().expect("a scene's number"));
    let read = |name: &str| std::fs::read(format!("{folder}/{name}")).expect(name);
    let pictures = [
        (
            FOX,
            FOX_TEMPER,
            read("fox-dressed.rgba"),
            read("fox-dressed.eyes"),
        ),
        (
            KITTEN,
            KITTEN_TEMPER,
            read("kitten-dressed.rgba"),
            read("kitten-dressed.eyes"),
        ),
    ];

    let from = Instant::now();
    let mut row: Vec<(Puppet, Actor, Vec<u8>)> = vec![];
    let mut x = 0.;
    for (i, points) in ROW.into_iter().enumerate() {
        let (rig, temper, picture, eyes) = &pictures[i % 2];
        let side = (points * scale).round();
        let eyes = Eyes::from_bytes(eyes).expect("baked eyes");
        let puppet = Puppet::new(rig, picture, eyes, side as u32, Order::Bgra);
        let mut actor = Actor::new(*temper, &puppet, i as u32 + 1);
        actor.place = Place {
            x: x + side / 2.,
            floor: 300. * scale / 2.,
            size: side,
        };
        x += side + 8. * scale;
        let (w, h) = puppet.size();
        row.push((puppet, actor, vec![0; (w * h * 4) as usize]));
    }
    let made = from.elapsed();
    let held: usize = row.iter().map(|(p, ..)| p.bytes()).sum();
    let sent: usize = row.iter().map(|(.., out)| out.len()).sum();
    println!(
        "eight characters at {scale} pixels a point, sides {:?}",
        ROW.map(|p| (p * scale).round())
    );
    println!(
        "made in {:.1} ms; they hold {:.1} MB; a frame of all eight is {:.2} MB of pixels",
        ms(made),
        mb(held),
        mb(sent)
    );

    // Settle, as a page that has been open a moment.
    for _ in 0..180 {
        for (puppet, actor, out) in &mut row {
            let pose = actor.step(1. / 60., None);
            puppet.draw(&pose, out);
        }
    }

    let wide = x;
    let scenes: [(&str, fn(&mut Actor, usize)); 3] = [
        ("standing and breathing", |actor, _| {
            actor.look(Attention::Toward(0., 0.), 1.)
        }),
        ("all eight after the pointer", |actor, _| {
            actor.look(Attention::Pointer, 1.)
        }),
        (
            "after the pointer, each hopping every 2 s",
            |actor, frame| {
                actor.look(Attention::Pointer, 1.);
                if frame % 120 == (actor.place.x as usize * 7) % 120 {
                    actor.hop(None);
                }
            },
        ),
    ];
    println!(
        "\n{:<44}{:>9}{:>9}{:>9}{:>9}{:>12}",
        "600 frames of", "best 10%", "mean ms", "95% ms", "worst ms", "poses only"
    );
    for (name, cue) in scenes
        .into_iter()
        .enumerate()
        .filter(|(i, _)| only.is_none_or(|o| o == *i))
        .map(|(_, s)| s)
    {
        let (mut frames, mut poses) = (vec![], Duration::ZERO);
        for frame in 0..600 {
            let t = frame as f32 / 60.;
            let pointer = Some((
                wide * (0.5 + 0.45 * (t * 1.3).sin()),
                120. * scale * (0.6 + 0.5 * (t * 0.9).cos()),
            ));
            let from = Instant::now();
            for (puppet, actor, out) in &mut row {
                cue(actor, frame);
                let stepped = Instant::now();
                let pose = actor.step(1. / 60., pointer);
                poses += stepped.elapsed();
                puppet.draw(&pose, out);
            }
            frames.push(from.elapsed());
        }
        frames.sort();
        let mean = frames.iter().sum::<Duration>() / 600;
        println!(
            "{name:<44}{:>9.2}{:>9.2}{:>9.2}{:>9.2}{:>12.3}",
            ms(frames[60]),
            ms(mean),
            ms(frames[570]),
            ms(frames[599]),
            ms(poses / 600)
        );
        std::hint::black_box(&row);
    }

    if only.is_some_and(|o| o != 8) {
        return;
    }
    // A minute of the row at rest, drawn as a page draws it: a new picture only once it would
    // look different by `fine` of a pixel, and the eyes alone when only they changed.
    for (puppet, actor, _) in &mut row {
        actor.look(Attention::Toward(0., 0.), 1.);
        puppet.forget();
    }
    for _ in 0..240 {
        for (_, actor, _) in &mut row {
            actor.step(1. / 60., None);
        }
    }
    println!(
        "\n{:<34}{:>10}{:>10}{:>12}{:>14}",
        "a minute at rest", "pictures", "eyes", "MB/s", "% of a core"
    );
    for (looks, fine) in [
        (60, 0.),
        (60, 0.1),
        (30, 0.),
        (30, 0.05),
        (30, 0.1),
        (30, 0.15),
        (30, 0.25),
        (20, 0.1),
    ] {
        let mut shown: Vec<Option<trek_puppet::Pose>> = vec![None; row.len()];
        let (mut pictures, mut eyes, mut bytes) = (0, 0, 0);
        let mut spent = Duration::ZERO;
        for _ in 0..60 * looks {
            for ((puppet, actor, out), shown) in row.iter_mut().zip(&mut shown) {
                let pose = actor.step(1. / looks as f32, None);
                let from = Instant::now();
                match shown {
                    Some(drawn) if fine > 0. && puppet.apart(drawn, &pose) < fine => {
                        if drawn.eyes() != pose.eyes() {
                            let now = trek_puppet::Pose {
                                gx: pose.gx,
                                gy: pose.gy,
                                lid: pose.lid,
                                lid_lo: pose.lid_lo,
                                ..*drawn
                            };
                            let mut copy = out.clone();
                            puppet.draw_eyes(&now, &mut copy);
                            *out = copy;
                            *shown = Some(now);
                            eyes += 1;
                            bytes += out.len();
                        }
                    }
                    _ => {
                        puppet.draw(&pose, out);
                        *shown = Some(pose);
                        pictures += 1;
                        bytes += out.len();
                    }
                }
                spent += from.elapsed();
            }
        }
        println!(
            "{:<34}{:>10.1}{:>10.1}{:>12.2}{:>14.2}",
            format!("{looks} looks a second, fine {fine}"),
            pictures as f64 / 60.,
            eyes as f64 / 60.,
            mb(bytes) / 60.,
            spent.as_secs_f64() / 60. * 100.
        );
    }
    if only.is_some() {
        return;
    }
    // One of the big ones by itself.
    let (puppet, actor, out) = &mut row[3];
    actor.look(Attention::Pointer, 1.);
    let from = Instant::now();
    for frame in 0..600 {
        let pose = actor.step(
            1. / 60.,
            Some((wide * (0.5 + 0.4 * (frame as f32 * 0.02).sin()), 100.)),
        );
        puppet.draw(&pose, out);
    }
    println!(
        "\none at {} pixels, after the pointer: {:.3} ms a frame",
        ROW[3] * scale,
        ms(from.elapsed() / 600)
    );
    let mut still = vec![0; out.len()];
    let from = Instant::now();
    for _ in 0..200 {
        puppet.still(&mut still);
    }
    println!(
        "the same one standing still, copied out: {:.3} ms",
        ms(from.elapsed() / 200)
    );
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / (1 << 20) as f64
}
