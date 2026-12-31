use vde_core::Rgb;
use vde_words::common;

use super::{
    Chrome, ChromeLook, Part, Placed, Seen, SettingsPlaced, TabSign, beside, draw_closing,
    draw_state,
};
use crate::{
    Coming, Entrance, Icon, Ink, Measure, Moving, Name, Rect, Sketch, State, Tab, TabId, Tabs,
    Tint, mixed, named,
};

const GAP: f32 = 2.0;
const NARROWEST: f32 = 28.0;
const WIDEST: f32 = 112.0;
const CORNER: f32 = 7.0;
const SIGN: f32 = 16.0;
const BEFORE_A_SIGN: f32 = 8.0;
const AFTER_A_SIGN: f32 = 7.0;
const CLOSING: f32 = 18.0;
const AROUND_THE_CLOSING: f32 = 4.0;
const ROOM_TO_CLOSE: f32 = 60.0;
const ROOM_FOR_A_NAME: f32 = 46.0;
const UNSAVED: f32 = 8.0;
const FADES_OVER: f32 = 16.0;
const HOVER: f32 = 0.07;
const LANDING: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Kept {
    open: f32,
    each: f32,
    end: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folds {
    scrolled: f32,
    most: f32,
    seen: Option<(Option<TabId>, usize)>,
    kept: Option<Kept>,
    awaited: Option<TabId>,
}

#[derive(Clone, Copy, Debug)]
struct Widths {
    open: f32,
    each: f32,
}

#[derive(Clone, Copy, Debug)]
struct Face<'a> {
    part: Part,
    closes: Part,
    name: Option<&'a Name>,
    rect: Rect,
    closing: Option<Rect>,
    is_open: bool,
    is_pointed: bool,
    is_unsaved: bool,
}

impl Folds {
    pub fn awaits(&mut self, tab: Option<TabId>) {
        self.awaited = tab;
    }

    pub fn keeps(&mut self, chrome: &Chrome, closed: TabId) {
        let widths = || {
            let settings = chrome.settings.iter().map(|settings| settings.rect.width);

            chrome.tabs.iter().map(|tab| tab.rect.width).chain(settings)
        };
        let (Some(open), Some(each)) = (
            widths().max_by(f32::total_cmp),
            widths().min_by(f32::total_cmp),
        ) else {
            return;
        };
        let last = chrome.tabs.last().filter(|_| chrome.settings.is_none());

        self.kept = Some(Kept {
            open,
            each: if widths().count() == 1 {
                f32::MAX
            } else {
                each
            },
            end: last
                .filter(|last| last.id == closed)
                .map(|last| last.rect.right()),
        });
    }

    pub fn lets_go(&mut self) -> bool {
        self.kept.take().is_some()
    }

    pub fn scroll(&mut self, by: f32) -> bool {
        let scrolled = (self.scrolled + by).clamp(0.0, self.most);
        let has_moved = scrolled != self.scrolled;

        self.scrolled = scrolled;
        has_moved
    }

    fn are_too_many(&self, count: usize, room: f32, measure: &Measure) -> bool {
        let Widths { open, each } = self.widths(count, room, measure);

        open + (each + measure.of(GAP)) * count.saturating_sub(1) as f32 > room
    }

    fn widths(&self, count: usize, room: f32, measure: &Measure) -> Widths {
        const OF_THE_ROOM: f32 = 0.42;
        const LEAST_OPEN: f32 = 150.0;
        const MOST_OPEN: f32 = 220.0;

        let folded = count.saturating_sub(1) as f32;
        let gaps = measure.of(GAP) * folded;
        let narrowest = measure.of(NARROWEST);
        let least = measure.of(LEAST_OPEN);

        let asked = (room * OF_THE_ROOM)
            .clamp(least, measure.of(MOST_OPEN))
            .min(room);
        let open = (room - gaps - folded * narrowest)
            .min(asked)
            .max(least.min(asked))
            .round();
        let each = ((room - gaps - open) / folded.max(1.0))
            .floor()
            .clamp(narrowest, measure.of(WIDEST));

        self.kept.map_or(Widths { open, each }, |kept| Widths {
            open: kept.open.min(open),
            each: kept.each.min(each),
        })
    }

    fn scrolled_to(
        &mut self,
        open: (Option<TabId>, usize),
        ends: (f32, f32),
        (shown, whole): (f32, f32),
    ) -> f32 {
        self.most = (whole - shown).max(0.0);

        if self.seen.replace(open) != Some(open) {
            let (start, end) = ends;

            self.scrolled = self.scrolled.min(start).max(end - shown);
        }

        self.scrolled = self.scrolled.clamp(0.0, self.most).round();
        self.scrolled
    }
}

pub fn laid_out(
    tabs: &Tabs,
    window: Rect,
    measure: &Measure,
    look: ChromeLook,
    folds: &mut Folds,
) -> Chrome {
    const LEAST_TO_MOVE_BY: f32 = 30.0;
    const LOW: f32 = 32.0;

    let mut chrome = beside::before_its_tabs(window, measure, look);

    if look.hides_the_tabs {
        return chrome;
    }

    let height = chrome.whole.height;
    let around = if height <= measure.of(LOW) { 6.0 } else { 8.0 };

    let tall = (height - measure.of(around)).round();
    let top = ((height - tall) / 2.0).round();
    let gap = measure.of(GAP);
    let Rect {
        x: left,
        width: free,
        ..
    } = chrome.strip;

    let button = chrome.part_rect(Part::OpenTab).unwrap_or_default();
    let count = tabs.open().len() + usize::from(look.has_the_settings);
    let beside = button.width + gap;

    let room =
        |buttons: f32| (free - buttons * beside - measure.of(LEAST_TO_MOVE_BY)).max(button.width);
    let are_too_many = folds.are_too_many(count, room(1.0), measure);

    let room = room(if are_too_many { 2.0 } else { 1.0 });

    let awaited = folds.awaited.and_then(|awaited| tabs.place_of(awaited));
    let place = awaited.unwrap_or_else(|| beside::place_of_what_is_open(tabs, look));
    let mut widths = folds.widths(count, room, measure);

    let start = (widths.each + gap) * place as f32;

    if let Some(end) = folds.kept.and_then(|kept| kept.end)
        && place + 1 == count
    {
        widths.open =
            (end + folds.scrolled - left - start).clamp(widths.open, room.max(widths.open));
    }

    let whole = widths.open + (widths.each + gap) * (count - 1) as f32;
    let shown = whole.min(room);
    let open = (tabs.open().get(place).map(|tab| tab.id), count);

    let scrolled = folds.scrolled_to(open, (start, start + widths.open), (shown, whole));

    let mut at = left - scrolled;

    let mut places = (0..count).map(|number| {
        let width = if number == place {
            widths.open
        } else {
            widths.each
        };
        let rect = Rect::new(at, top, width, tall);
        let can_close = width >= measure.of(ROOM_TO_CLOSE);

        at += width + gap;
        (rect, can_close.then(|| closing_in(rect, measure)))
    });

    chrome.tabs = tabs
        .open()
        .iter()
        .zip(places.by_ref())
        .map(|(tab, (rect, closing))| Placed {
            id: tab.id,
            rect,
            closing,
        })
        .collect();
    chrome.settings = places
        .next()
        .map(|(rect, closing)| SettingsPlaced { rect, closing });
    chrome.strip = Rect {
        width: shown,
        ..chrome.strip
    };
    chrome.is_cut = (scrolled > 0.0, scrolled < folds.most);

    let plus = Rect {
        x: left + shown + gap,
        ..button
    };

    chrome.puts_the_plus(plus);

    if are_too_many {
        chrome.parts.push((Part::AllTabs, plus.moved(beside, 0.0)));
    }

    chrome
}

fn closing_in(tab: Rect, measure: &Measure) -> Rect {
    let side = measure.of(CLOSING);

    Rect::new(
        tab.right() - side - measure.of(AROUND_THE_CLOSING),
        tab.y + ((tab.height - side) / 2.0).round(),
        side,
        side,
    )
}

fn room_for_the_name(rect: Rect, has_an_end: bool, measure: &Measure) -> Rect {
    const AT_THE_END: f32 = 6.0;

    let left = rect.x + before_a_sign(rect.width, measure) + measure.of(SIGN + AFTER_A_SIGN);
    let end = if has_an_end {
        measure.of(CLOSING + 2.0 * AROUND_THE_CLOSING)
    } else {
        measure.of(AT_THE_END)
    };

    Rect {
        x: left,
        width: (rect.right() - end - left).max(0.0),
        ..rect
    }
}

fn before_a_sign(width: f32, measure: &Measure) -> f32 {
    ((width - measure.of(SIGN)) / 2.0)
        .clamp(0.0, measure.of(BEFORE_A_SIGN))
        .round()
}

pub fn is_cut(tab: &Tab, rect: Rect, measure: &Measure) -> bool {
    rect.width <= measure.of(ROOM_FOR_A_NAME)
        || measure.width_of(&tab.name().what) > room_for_the_name(rect, false, measure).width
}

pub fn draw(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let bar = on.wear.bar;

    on.fill(chrome.whole, bar, 0.0);
    on.clip_to(Some(if chrome.is_cut == (false, false) {
        chrome.whole
    } else {
        chrome.strip
    }));

    for is_held in [false, true] {
        for (tab, placed) in chrome.placed(seen.tabs) {
            if chrome.is_held(placed) == is_held {
                draw_a_tab(chrome, tab, placed, seen, on);
            }
        }
    }

    if let Some(settings) = chrome.settings {
        draw_the_settings(settings, seen, on);
    }

    fade_the_ends(chrome, on);
    on.clip_to(None);
    chrome.draw_buttons(on.of(CORNER), bar, seen, on);
}

fn draw_a_tab(chrome: &Chrome, tab: &Tab, placed: &Placed, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let rect = placed.rect;
    let is_open = seen.is_focused(tab);

    chrome.carry(Entrance::Tab(tab.id), placed, on);

    if chrome.awaited == Some(tab.id) {
        fill_as_it_unfolds(rect, mixed(wear.bar, wear.accent, LANDING), on);
        on.entered();
        return;
    }

    if chrome.is_held(placed) {
        const REACH: f32 = 14.0;
        const DEEP: f32 = 0.45;

        on.clip_to(None);
        on.shade(rect, on.of(REACH), DEEP);
        on.fill(rect, wear.bar, on.of(CORNER));
    }

    let face = Face {
        part: Part::Tab(tab.id),
        closes: Part::CloseTab(tab.id),
        name: Some(tab.name()),
        rect,
        closing: placed.closing,
        is_open,
        is_pointed: seen.is_pointed(tab),
        is_unsaved: tab.is_unsaved,
    };

    draw_a_face(&face, seen, on, |sign, colour, behind, on| {
        let state = tab.state();

        if matches!(state, State::Idle | State::Working) {
            match chrome.sign_of(tab.id) {
                Some(TabSign::Picture(picture)) => on.picture_amid(sign, on.of(SIGN), picture),
                Some(TabSign::Icon(icon)) => on.icon_within(sign, SIGN, *icon, colour, behind),
                None => on.icon_within(sign, SIGN, Icon::File, colour, behind),
            }
        }

        match state {
            State::Idle => {}
            State::Working => draw_that_it_takes_long(tab.id, sign, behind, on),
            state => draw_state(state, sign, behind, on),
        }
    });
    on.entered();
}

fn draw_that_it_takes_long(tab: TabId, sign: Rect, behind: Rgb, on: &mut Sketch<'_>) {
    const SECONDS_BEFORE_IT_IS_LONG: f32 = 0.15;

    on.come(Coming {
        waits: SECONDS_BEFORE_IT_IS_LONG,
        ..Coming::from(Entrance::Of(named(("takes long", tab))), (0.0, 0.0)).at((sign.x, sign.y))
    });
    on.fill(sign.centered(on.of(SIGN), on.of(SIGN)), behind, 0.0);
    draw_state(State::Working, sign, behind, on);
    on.entered();
}

fn draw_the_settings(placed: SettingsPlaced, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let name = Name {
        what: common::settings().to_owned(),
        ..Name::default()
    };
    let rect = placed.rect;

    on.come(
        Coming::from(Entrance::SettingsTab, (0.0, 0.0))
            .at((rect.x, rect.y))
            .unfolding(rect.width),
    );
    draw_a_face(
        &Face {
            part: Part::SettingsTab,
            closes: Part::LeaveSettings,
            name: Some(&name),
            rect,
            closing: placed.closing,
            is_open: seen.look.is_in_the_settings,
            is_pointed: seen.is_at_the_settings(),
            is_unsaved: false,
        },
        seen,
        on,
        |sign, colour, behind, on| on.icon_within(sign, SIGN, Icon::Settings, colour, behind),
    );
    on.entered();
}

fn draw_a_face(
    face: &Face<'_>,
    seen: &Seen<'_>,
    on: &mut Sketch<'_>,
    draw_the_sign: impl FnOnce(Rect, Rgb, Rgb, &mut Sketch<'_>),
) {
    let wear = *on.wear;
    let Face {
        rect,
        is_open,
        is_pointed,
        ..
    } = *face;

    let over = mixed(wear.bar, wear.text, HOVER);
    let card = if seen.look.is_active {
        wear.raised
    } else {
        over
    };

    let (behind, colour) = match (is_open, is_pointed) {
        (true, _) => (card, wear.text),
        (false, true) => (over, wear.text),
        (false, false) => (wear.bar, wear.faint),
    };

    glow_as_it_unfolds((face.part, "over"), rect, over, is_pointed && !is_open, on);
    glow_as_it_unfolds((face.part, "card"), rect, card, is_open, on);

    if is_open {
        fill_as_it_unfolds(rect, card, on);
    }

    let sign = Rect {
        x: rect.x + before_a_sign(rect.width, on.measure),
        width: on.of(SIGN),
        ..rect
    };

    draw_the_sign(sign, colour, behind, on);

    let has_room = face.closing.is_some();
    let closing = face.closing.filter(|_| is_open || is_pointed);
    let is_dotted = face.is_unsaved && has_room && !is_pointed;

    if rect.width > on.of(ROOM_FOR_A_NAME)
        && let Some(name) = face.name
    {
        let within = room_for_the_name(rect, is_dotted || closing.is_some(), on.measure);

        draw_the_name(name, within, is_open, Ink::of(colour, behind), on);
    }

    if is_dotted {
        on.dot(closing_in(rect, on.measure), UNSAVED, wear.accent);
    } else if let Some(closing) = closing {
        draw_closing(face.closes, closing, behind, seen, on);
    }

    if face.is_unsaved && !has_room {
        draw_the_dot_on_the_sign(sign, behind, on);
    }
}

fn draw_the_dot_on_the_sign(sign: Rect, behind: Rgb, on: &mut Sketch<'_>) {
    const DOT: f32 = 6.0;
    const RING: f32 = 9.0;
    const IN_FROM_THE_END: f32 = 5.0;
    const DOWN: f32 = 5.0;

    let accent = on.wear.accent;
    let corner = Rect {
        x: sign.right() - on.of(IN_FROM_THE_END),
        y: sign.y + sign.height / 2.0,
        width: on.of(DOT),
        height: on.of(DOT),
    }
    .moved(0.0, on.of(DOWN) - on.of(DOT) / 2.0);

    on.dot(corner, RING, behind);
    on.dot(corner, DOT, accent);
}

fn draw_the_name(name: &Name, within: Rect, is_open: bool, ink: Ink, on: &mut Sketch<'_>) {
    const BEFORE_A_FOLDER: f32 = 8.0;

    let wide = on.measure.width_of(&name.what);

    if wide > within.width {
        let outer = on.clip_within(within);

        on.left(
            Rect {
                width: wide,
                ..within
            },
            &name.what,
            ink,
        );
        on.clip_to(outer);
        fade_the_end(within, ink.behind, on);
        return;
    }

    on.left(within, &name.what, ink);

    let after = wide + on.of(BEFORE_A_FOLDER);
    let folder = name.folder.as_deref().filter(|folder| {
        is_open && within.width - after >= on.measure.width_as(crate::Size::Small, false, folder)
    });

    if let Some(folder) = folder {
        on.left(
            Rect {
                x: within.x + after,
                width: within.width - after,
                ..within
            },
            folder,
            Ink::of(on.wear.faint, ink.behind).small(),
        );
    }
}

fn fade_the_end(within: Rect, behind: Rgb, on: &mut Sketch<'_>) {
    let over = on.of(FADES_OVER).min(within.width);

    fade(
        Rect {
            x: within.right() - over,
            width: over,
            ..within
        },
        behind,
        false,
        on,
    );
}

fn fade_the_ends(chrome: &Chrome, on: &mut Sketch<'_>) {
    const OVER: f32 = 26.0;

    let bar = on.wear.bar;
    let wide = on.of(OVER);
    let (starts_before, ends_after) = chrome.is_cut;

    if starts_before {
        fade(
            Rect {
                width: wide,
                ..chrome.strip
            },
            bar,
            true,
            on,
        );
    }

    if ends_after {
        fade(
            Rect {
                x: chrome.strip.right() - wide,
                width: wide,
                ..chrome.strip
            },
            bar,
            false,
            on,
        );
    }
}

fn fade(over: Rect, behind: Rgb, is_thick_first: bool, on: &mut Sketch<'_>) {
    const STEPS: usize = 12;

    let left = |step: usize| (over.x + over.width * step as f32 / STEPS as f32).round();

    for step in 0..STEPS {
        let share = (step as f32 + 1.0) / STEPS as f32;
        let opacity = if is_thick_first {
            1.0 - share + 1.0 / STEPS as f32
        } else {
            share
        };

        on.faded(
            Rect {
                x: left(step),
                width: left(step + 1) - left(step),
                ..over
            },
            behind,
            opacity,
            0.0,
        );
    }
}

fn fill_as_it_unfolds(rect: Rect, colour: Rgb, on: &mut Sketch<'_>) {
    on.moving(Moving::Unfolding {
        who: None,
        rect,
        tint: Tint::solid(colour),
        radius: on.of(CORNER),
        is_on: true,
    });
}

fn glow_as_it_unfolds(
    who: impl std::hash::Hash,
    rect: Rect,
    colour: Rgb,
    is_on: bool,
    on: &mut Sketch<'_>,
) {
    on.moving(Moving::Unfolding {
        who: Some(named(who)),
        rect,
        tint: Tint::solid(colour),
        radius: on.of(CORNER),
        is_on,
    });
}
