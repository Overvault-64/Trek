//! What moves by itself (`Window::paint_live`): a spinner, a shimmer, the hiker. It's painted again
//! over the frame on show without a view rendering for it, where it was and between what it was
//! between, and a frame that a view does change for has it as it is by then.

mod common;

use common::{open, run};
use gpui_kit::component::Icon;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::{
    AnyView, AnyWindowHandle, AppContext as _, Background, Bounds, Context, Entity, IntoElement,
    ParentElement as _, Pixels, Quad, Render, StyleRefinement, Styled as _, TestAppContext, Window,
    WindowBounds, WindowOptions, WindowVisibility, canvas, div, fill, point, px, rgb, size,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const EVERY: Duration = Duration::from_millis(50);
const UNDER: u32 = 0x111111;
const MOVING: u32 = 0x22aa22;
const OVER: u32 = 0x3333ff;
const OTHER: u32 = 0xff0000;

/// Three squares on top of one another, the middle one at the x its `at` says whenever it's
/// painted.
struct Mover {
    at: Rc<Cell<f32>>,
    top: f32,
    renders: Rc<Cell<usize>>,
}

fn square(x: f32, y: f32, color: u32) -> gpui_kit::PaintQuad {
    let at = Bounds::new(point(px(x), px(y)), size(px(20.), px(20.)));
    fill(at, rgb(color))
}

impl Render for Mover {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let at = self.at.clone();
        let moving = canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, cx| {
                let y = b.top().as_f32();
                window.paint_quad(square(0., y, UNDER));
                window.paint_live(b, EVERY, cx, move |b, window, _| {
                    window.paint_quad(square(at.get(), b.top().as_f32(), MOVING))
                });
                window.paint_quad(square(10., y, OVER));
            },
        )
        .absolute()
        .top(px(self.top))
        .w(px(200.))
        .h(px(20.));
        div().size_full().child(moving)
    }
}

/// A neighbour that changes: the frame it's drawn in has the mover from its cache.
struct Other(f32);

impl Render for Other {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let x = self.0;
        canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, _| {
                window.paint_quad(square(x, b.top().as_f32(), OTHER))
            },
        )
        .w(px(200.))
        .h(px(40.))
    }
}

struct Host {
    other: Entity<Other>,
    mover: Entity<Mover>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.other.clone())
            .child(
                AnyView::from(self.mover.clone())
                    .cached(StyleRefinement::default().w(px(200.)).h(px(20.))),
            )
    }
}

struct Scene {
    window: AnyWindowHandle,
    other: Entity<Other>,
    mover: Entity<Mover>,
    at: Rc<Cell<f32>>,
    renders: Rc<Cell<usize>>,
}

fn show(cx: &mut TestAppContext) -> Scene {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(400.), px(300.)),
        })),
        ..Default::default()
    };
    let (at, renders) = (Rc::new(Cell::new(4.)), Rc::new(Cell::new(0)));
    let (a, r) = (at.clone(), renders.clone());
    let (window, other, mover) = cx.update(|cx| {
        let other = cx.new(|_| Other(0.));
        let mover = cx.new(|_| Mover {
            at: a,
            top: 0.,
            renders: r,
        });
        let host = Host {
            other: other.clone(),
            mover: mover.clone(),
        };
        let window = cx
            .open_window(options, |_, cx| cx.new(|_| host))
            .expect("window");
        (window.into(), other, mover)
    });
    cx.run_until_parked();
    Scene {
        window,
        other,
        mover,
        at,
        renders,
    }
}

impl Scene {
    /// Each square on show, in the order it's drawn, as (x, its colour).
    fn squares(&self, cx: &mut TestAppContext) -> Vec<(f32, u32)> {
        let quads = cx
            .update_window(self.window, |_, window, _| window.painted_quads())
            .expect("window");
        let named = |q: &Quad| {
            [UNDER, MOVING, OVER, OTHER]
                .into_iter()
                .find(|c| q.background == Background::from(rgb(*c)))
        };
        quads
            .iter()
            .filter_map(|q| Some((q.bounds.origin.x.0 / 2., named(q)?)))
            .collect()
    }

    /// The order the moving square is drawn at among the rest.
    fn orders(&self, cx: &mut TestAppContext) -> Vec<u32> {
        cx.update_window(self.window, |_, window, _| window.painted_quads())
            .expect("window")
            .iter()
            .map(|q| q.order)
            .collect()
    }

    /// The platform's next frame `after` a while, if only what moves by itself is due.
    fn live_frame(&self, cx: &mut TestAppContext, after: Duration) -> bool {
        cx.executor().advance_clock(after);
        cx.run_until_parked();
        cx.update_window(self.window, |_, window, cx| window.draw_live_if_due(cx))
            .expect("window")
    }
}

#[test]
fn it_moves_without_its_view_rendering() {
    run(async |cx| {
        let _trek = open(cx);
        let s = show(cx);
        let drawn = [(0., OTHER), (0., UNDER), (4., MOVING), (10., OVER)];
        let sorted = |mut v: Vec<(f32, u32)>| {
            v.sort_by_key(|(_, c)| *c);
            v
        };
        assert_eq!(sorted(s.squares(cx)), sorted(drawn.to_vec()));
        let orders = s.orders(cx);
        let renders = s.renders.get();
        // Not before its time.
        s.at.set(7.);
        assert!(!s.live_frame(cx, EVERY / 2));
        assert!(s.squares(cx).contains(&(4., MOVING)));
        // Then it's where it is now, between the same two, and nothing else has changed.
        assert!(s.live_frame(cx, EVERY));
        let moved = [(0., OTHER), (0., UNDER), (7., MOVING), (10., OVER)];
        assert_eq!(sorted(s.squares(cx)), sorted(moved.to_vec()));
        assert_eq!(s.orders(cx), orders);
        // Again and again, from the same standing frame.
        for x in 8..30 {
            s.at.set(x as f32);
            assert!(s.live_frame(cx, EVERY));
            assert_eq!(s.squares(cx).len(), 4);
            assert!(s.squares(cx).contains(&(x as f32, MOVING)));
        }
        assert_eq!(s.orders(cx), orders);
        assert_eq!(s.renders.get(), renders, "its view rendered for it");
    });
}

#[test]
fn a_frame_that_reuses_its_view_has_it_as_it_is_by_then() {
    run(async |cx| {
        let _trek = open(cx);
        let s = show(cx);
        s.at.set(40.);
        assert!(s.live_frame(cx, EVERY));
        let renders = s.renders.get();
        // Its neighbour changes: the window is drawn, the mover's view from its cache. The square
        // doesn't jump back to where it was when that cache was filled.
        s.at.set(50.);
        s.other.update(cx, |o, cx| {
            o.0 = 100.;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(s.renders.get(), renders, "its view was reused");
        let squares = s.squares(cx);
        assert!(squares.contains(&(50., MOVING)), "{squares:?}");
        assert!(squares.contains(&(100., OTHER)), "{squares:?}");
        assert_eq!(squares.len(), 4, "{squares:?}");
        // And it goes on from that frame.
        s.at.set(60.);
        assert!(s.live_frame(cx, EVERY));
        let squares = s.squares(cx);
        assert!(squares.contains(&(60., MOVING)) && squares.contains(&(100., OTHER)));
        assert_eq!(squares.len(), 4, "{squares:?}");
    });
}

#[test]
fn out_of_sight_it_asks_for_no_frames() {
    run(async |cx| {
        let _trek = open(cx);
        let s = show(cx);
        let pace = |cx: &mut TestAppContext| {
            cx.update_window(s.window, |_, window, _| window.live_pace())
                .expect("window")
        };
        assert_eq!(pace(cx), Some(EVERY));
        s.mover.update(cx, |m, cx| {
            m.top = 1000.;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(pace(cx), None);
        assert!(!s.live_frame(cx, EVERY * 3));
        // Back in sight, it moves again.
        s.mover.update(cx, |m, cx| {
            m.top = 0.;
            cx.notify();
        });
        cx.run_until_parked();
        s.at.set(33.);
        assert!(s.live_frame(cx, EVERY));
        assert!(s.squares(cx).contains(&(33., MOVING)));
    });
}

#[test]
fn it_stands_still_while_the_window_is_hidden() {
    run(async |cx| {
        let _trek = open(cx);
        let s = show(cx);
        cx.simulate_window_visibility_change(s.window, WindowVisibility::Hidden);
        assert!(!s.live_frame(cx, EVERY * 3));
        cx.simulate_window_visibility_change(s.window, WindowVisibility::Visible);
        s.at.set(33.);
        assert!(s.live_frame(cx, EVERY));
        assert!(s.squares(cx).contains(&(33., MOVING)));
    });
}

/// The tests' windows have no icons of their own.
const SPOKE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 2v6" stroke="black" stroke-width="2"/></svg>"#;

/// A view with the kit's spinner in it, as a loading tool or a running row has.
struct Busy(Rc<Cell<usize>>);

impl Render for Busy {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        div()
            .size_full()
            .child(Spinner::new().icon(Icon::default().data(SPOKE)))
    }
}

#[test]
fn a_spinner_turns_without_its_view_rendering() {
    run(async |cx| {
        let _trek = open(cx);
        cx.update(|cx| cx.set_reduce_motion(false));
        let renders = Rc::new(Cell::new(0));
        let r = renders.clone();
        let window: AnyWindowHandle = cx.update(|cx| {
            cx.open_window(WindowOptions::default(), |_, cx| cx.new(|_| Busy(r)))
                .expect("window")
                .into()
        });
        cx.run_until_parked();
        let turned = |cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, _| {
                let sprites = window.painted_monochrome_sprites();
                assert_eq!(sprites.len(), 1, "the spinner and nothing else");
                format!("{:?}", sprites[0].transformation)
            })
            .expect("window")
        };
        let (first, drawn) = (turned(cx), renders.get());
        // By the machine's own clock: it's somewhere else a moment later.
        std::thread::sleep(Duration::from_millis(90));
        cx.executor().advance_clock(Duration::from_millis(40));
        cx.run_until_parked();
        assert!(
            cx.update_window(window, |_, window, cx| window.draw_live_if_due(cx))
                .expect("window")
        );
        assert_ne!(turned(cx), first);
        assert_eq!(renders.get(), drawn, "its view rendered for it");
        // With motion reduced it stands, and asks for nothing.
        cx.update(|cx| cx.set_reduce_motion(true));
        cx.update_window(window, |_, window, _| window.refresh())
            .expect("window");
        cx.run_until_parked();
        assert_eq!(
            cx.update_window(window, |_, window, _| window.live_pace())
                .expect("window"),
            None
        );
    });
}
