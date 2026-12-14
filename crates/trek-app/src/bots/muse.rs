//! Muse in Bots: its own page at muse.ai, full size under the bot's header. The person signs in,
//! types, approves and attaches there themselves; Trek shows the page and keeps its sign-in in
//! the bot's own browser profile (`panels/browser/site.rs`, `trek_core::bots::muse`).
//!
//! The page is a native view, which draws over everything of Trek's in its place: so it's shown
//! only while nothing else needs that place (`sync_muse`), its settings sit beside it, and
//! Trek's toasts go up on the header above it (`toasts_top`).

use super::BotsView;
use crate::panels::browser::BrowserPanel;
use crate::panels::browser::site::Site;
use crate::ui;
use crate::workspace::Route;
use gpui_kit::component::{Selectable as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use trek_core::bots::{Bot, muse};

/// The settings sheet's width.
const SETTINGS_W: f32 = 440.;
/// The list of bots' width (`BotsView::list`).
const LIST_W: f32 = 300.;
/// The narrowest the page gets beside its settings or the list of bots. Narrower, the settings
/// take its place, and the list goes until it's asked for.
const PAGE_LEAST: f32 = 380.;

/// Muse's page, kept once opened: what's half typed there, and an answer coming in, are there
/// when it's looked at again.
pub(super) struct Page {
    bot: String,
    home: String,
    panel: Entity<BrowserPanel>,
    /// Where the page (with the settings beside it) was drawn last.
    area: Rc<Cell<Bounds<Pixels>>>,
    /// The width of both: the page and the list of bots.
    whole: Rc<Cell<Pixels>>,
    /// It was in the last frame, with room for it.
    drawn: bool,
    /// Bots shows this page (or its settings, in its place).
    here: bool,
    /// Where the page has no room beside the list, the list was asked for.
    list: bool,
}

/// Whether the page and the list of bots, in `whole`, leave the page too little.
fn crowded(whole: Pixels) -> bool {
    whole > px(0.) && whole < px(LIST_W + PAGE_LEAST)
}

/// Whether the page has room beside its settings, in `width` in all (none measured yet: it has).
fn room(width: Pixels, settings: bool) -> bool {
    !settings || width <= px(0.) || width >= px(SETTINGS_W + PAGE_LEAST)
}

/// Whether a page measured at `before` and now at `width` is to be drawn again: room for its
/// settings came or went, or they're in its place and as wide as it is.
fn resized(before: Pixels, width: Pixels, settings: bool) -> bool {
    let fits = room(width, settings);
    room(before, settings) != fits || (!fits && before != width)
}

impl BotsView {
    /// `bot`'s page under its header.
    pub(super) fn muse_page(
        &mut self,
        bot: &Bot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let home = muse::home(bot);
        if self
            .muse
            .as_ref()
            .is_none_or(|p| p.bot != bot.id || p.home != home)
        {
            let site = Site {
                name: "Muse",
                home: home.clone(),
                profile: bot.id.clone(),
            };
            let ws = self.workspace.clone();
            self.muse = Some(Page {
                bot: bot.id.clone(),
                home,
                panel: cx.new(|cx| BrowserPanel::for_site(site, ws, window, cx)),
                area: Rc::default(),
                whole: Rc::default(),
                drawn: false,
                here: false,
                list: false,
            });
        }
        let settings = self.settings;
        let Some(page) = self.muse.as_mut() else {
            return div().into_any_element();
        };
        let fits = room(page.area.get().size.width, settings);
        page.drawn = fits;
        page.here = true;
        let listed = !crowded(page.whole.get()) || page.list;
        let (panel, area, view) = (page.panel.clone(), page.area.clone(), cx.entity());
        let whole = page.whole.clone();
        v_flex()
            .id("muse-page")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                canvas(
                    move |bounds, window, _| {
                        let width = bounds.size.width;
                        let before = area.replace(bounds).size.width;
                        let all = width + if listed { px(LIST_W) } else { px(0.) };
                        let all_before = whole.replace(all);
                        // Or room for the list came or went.
                        if resized(before, width, settings) || crowded(all_before) != crowded(all) {
                            window.on_next_frame(move |_, cx| view.update(cx, |_, cx| cx.notify()));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .when(fits, |el| {
                el.child(
                    div()
                        .size_full()
                        .when(settings, |el| el.pr(px(SETTINGS_W)))
                        .child(panel),
                )
            })
            .into_any_element()
    }

    /// How wide the settings sheet is: beside Muse's page where there's room for both, else all
    /// of the page's place.
    pub(super) fn settings_width(&self, bot: &Bot) -> Pixels {
        (self.muse.as_ref().filter(|p| p.bot == bot.id))
            .map(|p| p.area.get().size.width)
            .filter(|w| !room(*w, true))
            .unwrap_or(px(SETTINGS_W))
    }

    /// Before a frame: Muse's page isn't in it until it's drawn.
    pub(super) fn muse_undrawn(&mut self) {
        if let Some(page) = self.muse.as_mut() {
            page.drawn = false;
            page.here = false;
        }
    }

    /// Whether the page has Bots to itself, the list of bots having no room beside it.
    pub(super) fn muse_alone(&self) -> bool {
        (self.muse.as_ref()).is_some_and(|p| p.here && !p.list && crowded(p.whole.get()))
    }

    /// Show Muse's native view only while its page is what's on screen: Bots is open on it, and
    /// no palette, dialog or menu is up. The page goes with its bot.
    pub(super) fn sync_muse(&mut self, cx: &mut Context<Self>) {
        let Some(page) = &self.muse else { return };
        let ws = self.workspace.read(cx);
        if ws.bot(&page.bot).is_none() {
            let panel = page.panel.clone();
            panel.update(cx, |p, cx| p.set_visible(false, cx));
            self.muse = None;
            return;
        }
        let show = page.drawn && matches!(ws.route, Route::Bots) && !ws.overlay_open;
        page.panel
            .clone()
            .update(cx, |p, cx| p.set_visible(show, cx));
    }

    /// Where the top of Muse's page is, while it's up: Trek's toasts sit above that, as the page
    /// would cover them.
    pub fn toasts_top(&self, cx: &App) -> Option<Pixels> {
        let page = self.muse.as_ref().filter(|p| p.drawn)?;
        (page.panel.read(cx).site_up()).then(|| page.area.get().origin.y)
    }

    /// Muse's own buttons in its header: the list of bots where it has no room, and Reload.
    pub(super) fn muse_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let page = self.muse.as_ref();
        let list = page.filter(|p| crowded(p.whole.get())).map(|page| {
            ui::icon_button("muse-list", crate::assets::Lucide::List, "Bots")
                .selected(page.list)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(page) = this.muse.as_mut() {
                        page.list = !page.list;
                    }
                    cx.notify();
                }))
                .into_any_element()
        });
        let reload = ui::icon_button("muse-reload", crate::assets::Lucide::RotateCw, "Reload")
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(page) = &this.muse {
                    page.panel
                        .clone()
                        .update(cx, |p, cx| p.site_reload(window, cx));
                }
            }))
            .into_any_element();
        list.into_iter().chain([reload]).collect()
    }

    /// Muse picked where a bot is added: it's added, with nothing to fill in, and its page opens
    /// for the person to sign in. There's one Muse; picked again, it's the one that's here.
    pub(super) fn add_muse(&mut self, cx: &mut Context<Self>) {
        match self.workspace.update(cx, |ws, cx| ws.bot_add_muse(cx)) {
            Ok(id) => self.pick(id, cx),
            Err(e) => {
                if let Some(a) = self.adding.as_mut() {
                    a.error = Some(e.to_string());
                }
                cx.notify();
            }
        }
    }

    /// Muse's page, for a check.
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub fn muse_panel(&self) -> Option<Entity<BrowserPanel>> {
        self.muse.as_ref().map(|p| p.panel.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{crowded, px, resized, room};

    #[test]
    fn muses_page_makes_way_for_its_settings_only_where_theres_no_room() {
        assert!(room(px(300.), false), "alone it has whatever there is");
        assert!(room(px(0.), true), "nothing measured yet");
        assert!(room(px(1200.), true));
        assert!(!room(px(700.), true));
    }

    #[test]
    fn settings_in_the_pages_place_stay_as_wide_as_it_is() {
        // The list of bots left, and the settings have its room too.
        assert!(resized(px(132.), px(432.), true));
        assert!(!resized(px(432.), px(432.), true));
        assert!(resized(px(1000.), px(700.), true), "no room beside it now");
        assert!(!resized(px(1000.), px(900.), true), "beside it as before");
        assert!(!resized(px(700.), px(600.), false), "no settings up");
    }

    #[test]
    fn the_list_of_bots_makes_way_for_muses_page_in_a_narrow_window() {
        assert!(!crowded(px(0.)), "nothing measured yet");
        assert!(!crowded(px(1000.)));
        assert!(crowded(px(520.)));
    }
}
