use std::{
    borrow::Cow,
    collections::BTreeMap,
    mem,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use vde_color::{Described, Display, Filter, Primaries};
use vde_config::{Allowed, ColourRange, Screen as Wished, Stands, Varies};
use vde_core::{Rect, Rgba, Scale, Size, Turn};
use vde_edid::HdrLight;
use vde_pace::{Refresh, Underway};
use vde_render::{Canvas, Depth, Glass, Half, Onto, Quad, Renderer, Scene};

use crate::{
    above::{Above, Next, Pointed},
    error::{Error, Result},
    outside::kms::{self, Crtc, Glow, Laid, Output, Picture, Pointing},
    rhythm::Rhythm,
    screen::Screen,
    shapes::{Pointers, Shapes},
    shell::{Attached, Due, Filling, Haste, HeadShown, Shown, Table},
    stage::Stage,
    titles::Letterhead,
};

pub struct Wishes {
    pub head: Letterhead,
    pub ground: Rgba,
    pub accent: Rgba,
    pub pointer: Pointers,
    pub screens: BTreeMap<String, Wished>,
    pub lights_all: bool,
}

impl Wishes {
    fn display_on(&self, screen: &str, told: Display, hdr: Option<HdrLight>) -> Display {
        const USUAL_MOST_NITS: f64 = 400.0;

        let wished = self.on(screen);

        if let Some(hdr) = hdr.filter(|_| wished.is_hdr) {
            Display::hdr(
                told.primaries,
                f64::from(wished.white_nits.max(1)),
                hdr.least_nits.unwrap_or_default(),
                hdr.most_nits.unwrap_or(USUAL_MOST_NITS),
            )
        } else if !wished.is_corrected {
            Display::SRGB
        } else {
            told
        }
    }

    fn scale_on(&self, screen: &str, fitting: Scale) -> Scale {
        self.on(screen)
            .scale
            .and_then(Scale::nearest)
            .unwrap_or(fitting)
    }

    pub fn on(&self, screen: &str) -> Wished {
        self.screens.get(screen).cloned().unwrap_or_default()
    }
}

struct Easel {
    canvas: Canvas,
    first: Picture,
    second: Picture,
}

impl Easel {
    fn on(output: &Output, renderer: &Renderer, display: &Display, turn: Turn) -> Result<Self> {
        let (depth, modifiers) = if display.is_hdr() {
            (Depth::Ten, &output.deep_modifiers)
        } else {
            (Depth::Eight, &output.modifiers)
        };
        let onto = Onto {
            size: output.size(),
            depth,
            turn,
        };

        let canvas = renderer.canvas_onto(onto, modifiers, display)?;
        let picture = |half| Ok::<_, Error>(output.picture(&canvas.exported(half)?)?);

        Ok(Self {
            first: picture(Half::First)?,
            second: picture(Half::Second)?,
            canvas,
        })
    }
}

enum Comes {
    Drawn,
    AsItIs(AsItIs),
}

#[derive(Clone)]
pub struct AsItIs {
    pub picture: Rc<Picture>,
    pub lender: Rc<Attached>,
}

pub enum Whole<'a> {
    Drawn(&'a Scene),
    AsItIs(AsItIs),
}

pub enum Course {
    Taken,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blamed {
    Table,
    Hdr,
    Range,
    Pointer,
    Varying,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tried {
    table: bool,
    hdr: bool,
    range: bool,
    pointer: bool,
    varying: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    TryAgain,
    GoWithout(Blamed),
    GiveUp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Patience {
    refused_in_a_row: u8,
}

pub struct Monitor {
    pub rhythm: Rhythm,
    pub stage: Stage,
    pub scale: Scale,
    pub shapes: Shapes,
    easel: Easel,
    turn: Turn,
    was_ever_lit: bool,
    stands: Option<Stands>,
    is_main: bool,
    front: Half,
    ground: Rgba,
    accent: Rgba,
    fitting: Scale,
    model: Option<String>,
    period: Duration,
    fixed: Refresh,
    variable: Option<Refresh>,
    varies: Varies,
    filled: Option<Filling>,
    tears: bool,
    refused_at_once: u8,
    varies_now: Option<bool>,
    waiting: Due,
    drawing: Option<OwnedFd>,
    above: Option<Above>,
    is_stale: bool,
    comes: Option<Comes>,
    follows_what_was_drawn: bool,
    shown: Option<AsItIs>,
    colours: Display,
    display: Display,
    hdr: Option<HdrLight>,
    was_hdr_refused: bool,
    range: ColourRange,
    was_range_refused: bool,
    filter: Filter,
    glass: Option<Glass>,
    lent: Option<Table>,
    was_table_refused: bool,
    takes_otherwise: bool,
    was_varying_refused: bool,
    above_at_rest: Option<Above>,
    patience: Patience,
    output: Output,
}

impl Blamed {
    const ALL: [Self; 5] = [
        Self::Table,
        Self::Hdr,
        Self::Range,
        Self::Pointer,
        Self::Varying,
    ];

    const fn is_told(self) -> &'static str {
        match self {
            Self::Table => "the night light is drawn with the pictures from now on",
            Self::Hdr => "the screen goes without HDR from now on",
            Self::Range => "the screen goes without a chosen colour range from now on",
            Self::Pointer => "the pointer is drawn with the rest from now on",
            Self::Varying => "the refresh stays fixed from now on",
        }
    }
}

impl Tried {
    fn blamed(self) -> Option<Blamed> {
        let is_to_blame = |blamed: &Blamed| match blamed {
            Blamed::Table => self.table,
            Blamed::Hdr => self.hdr,
            Blamed::Range => self.range,
            Blamed::Pointer => self.pointer,
            Blamed::Varying => self.varying,
        };

        Blamed::ALL.into_iter().find(is_to_blame)
    }
}

impl Patience {
    const fn after(&mut self, was_ever_lit: bool, blamed: Option<Blamed>) -> Then {
        const IN_A_ROW: u8 = 3;

        self.refused_in_a_row += 1;

        if was_ever_lit && self.refused_in_a_row < IN_A_ROW {
            return Then::TryAgain;
        }

        self.refused_in_a_row = 0;

        match blamed {
            Some(blamed) => Then::GoWithout(blamed),
            None => Then::GiveUp,
        }
    }
}

impl Monitor {
    pub fn on(mut output: Output, renderer: &Renderer, wishes: &Wishes) -> Result<Self> {
        let mode = output.mode();
        let screen = Screen::on(&output.connector, mode).ok_or(Error::NoRefresh)?;
        let wished = wishes.on(&output.connector.name);
        let refresh = Refresh::fixed(screen.mode.period).ok_or(Error::NoRefresh)?;
        let colours = screen.colours.display();
        let hdr = screen
            .hdr
            .filter(|light| light.takes_pq && output.can_glow());

        let display = wishes.display_on(&output.connector.name, colours, hdr);

        output.glows(glow_of(&display).as_ref())?;
        output.ranges(Some(range_of(wished.range)));

        let turn = wished.turned;
        let scale = wishes.scale_on(&output.connector.name, screen.scale);
        let above = Above::on(&output, renderer, &display, turn).unwrap_or_else(|error| {
            tracing::warn!(
                screen = output.connector.name,
                error = &error as &dyn std::error::Error,
                "the pointer is drawn with the rest"
            );
            None
        });

        let easel = Easel::on(&output, renderer, &display, turn)?;
        let stage = Stage::own(&output.connector.name, turn.size(output.size()), scale);

        Ok(Self {
            rhythm: Rhythm::new(refresh),
            scale,
            stage,
            shapes: Shapes::of(&wishes.pointer, scale),
            easel,
            turn,
            was_ever_lit: false,
            stands: wished.stands,
            is_main: wished.is_main,
            front: Half::default(),
            ground: wishes.ground,
            accent: wishes.accent,
            fitting: screen.scale,
            model: screen.model,
            period: screen.mode.period,
            fixed: refresh,
            variable: Some(screen.refresh).filter(|refresh| refresh.varies()),
            varies: wished.varies,
            filled: None,
            tears: wished.tears,
            refused_at_once: 0,
            varies_now: None,
            waiting: Due::default(),
            drawing: None,
            above,
            is_stale: true,
            comes: None,
            follows_what_was_drawn: false,
            shown: None,
            colours,
            display,
            hdr,
            was_hdr_refused: false,
            range: wished.range,
            was_range_refused: false,
            filter: Filter::default(),
            glass: None,
            lent: None,
            was_table_refused: false,
            takes_otherwise: false,
            was_varying_refused: false,
            above_at_rest: None,
            patience: Patience::default(),
            output,
        })
    }

    pub fn heed(&mut self, wishes: &Wishes, renderer: &Renderer) {
        let wished = wishes.on(self.name());
        let scale = wishes.scale_on(self.name(), self.fitting);

        if !self.is_repeating() {
            self.stage.scale = scale;
        }

        self.shapes.heed(&wishes.pointer, self.stage.scale);
        self.scale = scale;
        self.ground = wishes.ground;
        self.accent = wishes.accent;
        self.varies = wished.varies;
        self.tears = wished.tears;
        self.stands = wished.stands;
        self.is_main = wished.is_main;
        self.choose_a_refresh();
        self.was_hdr_refused = false;
        self.correct_for(
            wishes.display_on(self.name(), self.colours, self.hdr),
            renderer,
        );

        if self.range != wished.range {
            self.range = wished.range;
            self.was_range_refused = false;
            self.output.ranges(Some(range_of(self.range)));
        }

        self.has_changed();
    }

    pub fn is_drawn_by(&mut self, renderer: &Renderer) -> Result<()> {
        let filter = self.filter_to_draw();
        let mut easel = Easel::on(&self.output, renderer, &self.display, self.turn)?;

        easel.canvas.corrects_for(&self.display, filter)?;

        let above = match &self.above {
            Some(_) => Above::on(&self.output, renderer, &self.display, self.turn)?,
            None => None,
        };

        self.darken()?;
        self.easel = easel;
        self.front = Half::default();
        self.above = above;
        self.above_at_rest = None;
        self.shapes.forget_what_is_drawn();

        if let Some(above) = &mut self.above {
            above.corrects_for(&self.display, filter)?;
        }

        self.has_changed();
        Ok(())
    }

    pub fn goes_without_hdr(&mut self, renderer: &Renderer) -> bool {
        let gives_in = self.was_hdr_refused && self.display.is_hdr();

        if gives_in {
            self.correct_for(self.colours, renderer);
            self.has_changed();
        }

        gives_in
    }

    fn correct_for(&mut self, display: Display, renderer: &Renderer) {
        if self.display == display {
            return;
        }

        match self.corrected_for(&display, renderer) {
            Ok(()) => {
                self.display = display;
                self.lay_the_table();
            }

            Err(error) => tracing::warn!(
                screen = self.name(),
                error = &error as &dyn std::error::Error,
                "the colours stay as they were"
            ),
        }
    }

    fn corrected_for(&mut self, display: &Display, renderer: &Renderer) -> Result<()> {
        let filter = self.filter_to_draw();

        if display.is_hdr() == self.display.is_hdr() {
            self.easel.canvas.corrects_for(display, filter)?;
        } else {
            let mut easel = Easel::on(&self.output, renderer, display, self.turn)?;

            easel.canvas.corrects_for(display, filter)?;
            self.darken()?;
            self.easel = easel;
        }

        if display.is_hdr() || self.display.is_hdr() {
            let glow = glow_of(display);

            self.output.glows(glow.as_ref())?;
        }

        match &mut self.above {
            Some(above) => above.corrects_for(display, filter),
            None => Ok(()),
        }
    }

    pub fn described(&self) -> Described {
        self.display.described()
    }

    pub fn takes_pictures_as_they_are(&self) -> bool {
        self.turn == Turn::Upright
            && (self.display == Display::SRGB || self.display.is_hdr())
            && self.filter_to_draw().is_none()
            && self.glass.is_none()
    }

    pub fn is_seen_through(&mut self, glass: Option<Glass>) -> bool {
        if self.glass == glass {
            return false;
        }

        let took_them_as_they_are = self.takes_pictures_as_they_are();

        self.glass = glass;
        self.has_changed();
        took_them_as_they_are != self.takes_pictures_as_they_are()
    }

    pub fn filter(&mut self, filter: Filter) -> bool {
        if self.filter == filter {
            return false;
        }

        let took_them_as_they_are = self.takes_pictures_as_they_are();
        let drawn = self.filter_to_draw();

        self.filter = filter;
        self.lay_the_table();

        if self.filter_to_draw() != drawn {
            self.draw_it_filtered();
        } else if self.output.has_new_table() {
            self.has_changed_over_the_pictures();
        }

        took_them_as_they_are != self.takes_pictures_as_they_are()
    }

    pub fn takes_otherwise(&mut self) -> bool {
        std::mem::take(&mut self.takes_otherwise)
    }

    pub fn is_lent(&mut self, table: Option<&Table>) {
        let is_the_same = match (&self.lent, table) {
            (Some(before), Some(now)) => Arc::ptr_eq(before, now),
            (None, None) => true,
            _ => false,
        };

        if is_the_same {
            return;
        }

        self.lent = table.cloned();
        self.lay_the_table();

        if self.output.has_new_table() {
            self.has_changed_over_the_pictures();
        }
    }

    pub fn table_length(&self) -> Option<usize> {
        self.output
            .table_length()
            .filter(|_| !self.was_table_refused)
    }

    fn filter_to_draw(&self) -> Filter {
        Filter {
            warmth: self.filter.warmth.filter(|_| self.table_length().is_none()),
            sight: self.filter.sight,
        }
    }

    fn lay_the_table(&mut self) {
        let table = self.table_length().and_then(|length| {
            let lent = self.lent.as_ref().filter(|lent| lent.len() == length);

            match lent {
                Some(lent) => Some(Cow::from(&**lent)),

                None => self
                    .display
                    .warm_table(self.filter.warmth?, length)
                    .map(Cow::from),
            }
        });

        if let Err(error) = self.output.tints(table.as_deref()) {
            tracing::warn!(
                screen = self.name(),
                error = &error as &dyn std::error::Error,
                "the night light is drawn with the pictures from now on"
            );
            self.was_table_refused = true;
        }
    }

    fn draw_it_filtered(&mut self) {
        let filter = self.filter_to_draw();

        let drawn = self
            .easel
            .canvas
            .corrects_for(&self.display, filter)
            .map_err(Error::from)
            .and_then(|()| match &mut self.above {
                Some(above) => above.corrects_for(&self.display, filter),
                None => Ok(()),
            });

        if let Err(error) = drawn {
            tracing::warn!(
                screen = self.name(),
                error = &error as &dyn std::error::Error,
                "the colours stay as they were"
            );
        }

        self.has_changed();
    }

    pub fn is_filled(&mut self, filled: Option<Filling>) {
        if self.filled != filled {
            self.refused_at_once = 0;
        }

        self.filled = filled;
        self.choose_a_refresh();
    }

    pub fn has_changed_over_the_pictures(&mut self) {
        if self.filled.is_some() {
            self.rhythm.has_changed_a_little();
        } else {
            self.rhythm.has_changed();
        }
    }

    fn choose_a_refresh(&mut self) {
        let by_a_rule = self.filled.and_then(|filled| filled.refresh);
        let variable = self.variable.filter(|_| match (by_a_rule, self.varies) {
            _ if self.was_varying_refused => false,
            (Some(refresh), _) => refresh == Allowed::Always,
            (None, Varies::Always) => true,
            (None, Varies::WhenFilled) => self.filled.is_some(),
            (None, Varies::ForGames) => self.filled.is_some_and(|filled| filled.is_a_game),
            (None, Varies::Never) => false,
        });

        self.rhythm.turns_to(variable.unwrap_or(self.fixed));
        self.choose_a_haste();

        if self.varies_now.replace(variable.is_some()) != Some(variable.is_some()) {
            self.output.varies(variable.is_some());
        }
    }

    fn choose_a_haste(&mut self) {
        const MOST_REFUSED: u8 = 8;

        let hurries = self.tears
            && self.refused_at_once < MOST_REFUSED
            && self.output.can_show_at_once()
            && self
                .filled
                .is_some_and(|filled| filled.haste == Haste::AtOnce);

        self.rhythm.hurries(if hurries {
            Haste::AtOnce
        } else {
            Haste::AtTheBeat
        });
    }

    pub fn has_changed(&mut self) {
        self.is_stale = true;
        self.rhythm.has_changed();
    }

    pub const fn is_whole_without_the_pointer(&self, pointed: Option<&Pointed>) -> bool {
        match (&self.above, pointed) {
            _ if self.glass.is_some() => false,
            (Some(_), None) => true,
            (Some(above), Some(pointed)) => above.has_room_for(pointed),
            (None, _) => false,
        }
    }

    pub const fn needs_the_whole(&self, pointed: Option<&Pointed>) -> bool {
        self.is_stale || !self.output.is_lit() || !self.is_whole_without_the_pointer(pointed)
    }

    pub const fn output(&self) -> &Output {
        &self.output
    }

    pub const fn crtc(&self) -> Crtc {
        self.output.crtc()
    }

    pub fn drawing(&self) -> Option<BorrowedFd<'_>> {
        self.drawing.as_ref().map(AsFd::as_fd)
    }

    pub fn name(&self) -> &str {
        &self.output.connector.name
    }

    pub const fn period(&self) -> Duration {
        self.period
    }

    pub fn size(&self) -> Size {
        self.turn.size(self.output.size())
    }

    pub const fn was_ever_lit(&self) -> bool {
        self.was_ever_lit
    }

    pub fn is_as_wished(&self, wishes: &Wishes) -> bool {
        self.turn == wishes.on(self.name()).turned
    }

    pub fn own_stage(&self) -> Stage {
        Stage::own(self.name(), self.size(), self.scale)
    }

    pub fn shows(&mut self, stage: Stage) {
        if self.stage != stage {
            self.shapes.are_scaled(stage.scale);
            self.stage = stage;
            self.has_changed();
        }
    }

    pub fn is_repeating(&self) -> bool {
        self.stage.of != self.name()
    }

    pub fn head(&self) -> HeadShown {
        HeadShown {
            mode: self.output.place(),
            turned: self.turn,
            scale: self.scale,
            varies: self.variable.is_some() && self.varies != Varies::Never,
        }
    }

    pub fn shown(&self) -> Shown {
        Shown {
            name: self.name().to_owned(),
            model: self.model.clone(),
            size: self.size(),
            millimetres: self.output.connector.millimetres,
            scale: self.scale,
            period: self.period,
            turned: self.turn,
            stands: self.stands.clone(),
            is_main: self.is_main,
        }
    }

    pub fn ground(&self) -> Scene {
        let Size { width, height } = self.size();
        let mut scene = Scene::default();

        scene.quad(Quad {
            area: Rect::new(0, 0, width, height),
            colour: self.ground,
            corner: 0,
        });
        scene
    }

    pub fn wait_with(&mut self, due: Due) {
        self.waiting.join(due);
    }

    pub fn draw(
        &mut self,
        whole: Option<Whole<'_>>,
        pointed: Option<&Pointed>,
        now: Duration,
    ) -> Result<Course> {
        let is_above = self.is_whole_without_the_pointer(pointed);
        let is_told_anew = !self.output.is_lit();

        if is_told_anew {
            self.varies_now = None;
            self.choose_a_refresh();
        }

        let next = match &mut self.above {
            Some(above) => Some(above.next(pointed.filter(|_| is_above), is_told_anew)?),
            None => None,
        };
        let has_moved = next.as_ref().is_some_and(Next::has_changed);

        if whole.is_none() && !has_moved && !self.output.has_new_table() {
            self.rhythm.had_nothing_to_show();
            return Ok(Course::Taken);
        }

        let back = self.front.other();
        let ready = match &whole {
            Some(Whole::Drawn(scene)) => {
                self.easel.canvas.is_seen_through(self.glass);
                self.easel.canvas.draw(scene, back)?
            }

            Some(Whole::AsItIs(_)) | None => None,
        };

        let follows = mem::take(&mut self.follows_what_was_drawn);
        let changed = match &whole {
            Some(Whole::Drawn(_)) if follows => self.easel.canvas.changed(),
            _ => &[],
        };

        let laid = whole.as_ref().map(|whole| Laid {
            picture: match (whole, back) {
                (Whole::AsItIs(theirs), _) => &theirs.picture,
                (Whole::Drawn(_), Half::First) => &self.easel.first,
                (Whole::Drawn(_), Half::Second) => &self.easel.second,
            },
            ready: ready.as_ref().map(AsFd::as_fd),
            changed,
        });
        let pointing = self
            .above
            .as_ref()
            .zip(next.as_ref())
            .map_or_else(Pointing::default, |(above, next)| above.pointing(next));

        let tried_at_once = laid
            .filter(|_| {
                self.rhythm.is_in_haste()
                    && self.output.has_only_the_picture_to_change()
                    && matches!(pointing, Pointing::AsBefore)
            })
            .map(|laid| self.output.show_at_once(laid));
        let haste = match tried_at_once {
            Some(Ok(())) => Haste::AtOnce,
            Some(Err(_)) | None => Haste::AtTheBeat,
        };
        let taken = match haste {
            Haste::AtOnce => Ok(()),
            Haste::AtTheBeat => self.output.show(laid, pointing),
        };

        self.refused_at_once = match tried_at_once {
            Some(Ok(())) => 0,
            Some(Err(_)) => self.refused_at_once.saturating_add(1),
            None => self.refused_at_once,
        };
        self.choose_a_haste();

        match taken {
            Ok(()) => {}

            Err(error) if error.is_for_want_of_the_screen() => return Err(error.into()),
            Err(_) if matches!(whole, Some(Whole::AsItIs(_))) => return Ok(Course::Refused),

            Err(error) => {
                let blamed = self.blamed(has_moved);

                return match self.patience.after(self.was_ever_lit, blamed) {
                    Then::TryAgain => {
                        self.has_changed();
                        Ok(Course::Taken)
                    }

                    Then::GoWithout(blamed) => {
                        self.goes_without(blamed, &error);
                        Ok(Course::Taken)
                    }

                    Then::GiveUp => Err(error.into()),
                };
            }
        }

        self.patience = Patience::default();

        if let (Some(above), Some(next)) = (&mut self.above, &next) {
            above.went_to(next);
        }

        self.follows_what_was_drawn = match &whole {
            Some(whole) => matches!(whole, Whole::Drawn(_)),
            None => follows,
        };
        self.comes = whole.map(|whole| match whole {
            Whole::Drawn(_) => Comes::Drawn,
            Whole::AsItIs(theirs) => Comes::AsItIs(theirs),
        });
        self.was_ever_lit = true;
        self.is_stale &= self.comes.is_none();
        self.rhythm.begins(now, haste);
        self.drawing = ready;
        Ok(Course::Taken)
    }

    fn blamed(&self, has_moved: bool) -> Option<Blamed> {
        Tried {
            table: self.output.has_new_table(),
            hdr: self.display.is_hdr(),
            range: !self.output.is_lit() && self.output.has_range(),
            pointer: has_moved,
            varying: self.varies_now == Some(true),
        }
        .blamed()
    }

    fn goes_without(&mut self, blamed: Blamed, error: &kms::Error) {
        tracing::warn!(
            screen = self.name(),
            error = error as &dyn std::error::Error,
            "{}",
            blamed.is_told()
        );

        match blamed {
            Blamed::Table => {
                self.was_table_refused = true;
                self.takes_otherwise = true;
                self.output.forgets_the_table();
                self.draw_it_filtered();
            }

            Blamed::Hdr => {
                self.was_hdr_refused = true;
                self.has_changed();
            }

            Blamed::Range => {
                self.was_range_refused = true;
                self.output.ranges(None);
                self.has_changed();
            }

            Blamed::Pointer => {
                self.above_at_rest = self.above.take();
                self.has_changed();
            }

            Blamed::Varying => {
                self.was_varying_refused = true;
                self.choose_a_refresh();
                self.has_changed();
            }
        }
    }

    fn gets_another_chance(&mut self) {
        self.patience = Patience::default();
        self.above = self.above.take().or_else(|| self.above_at_rest.take());

        if std::mem::take(&mut self.was_varying_refused) {
            self.choose_a_refresh();
        }

        if std::mem::take(&mut self.was_range_refused) {
            self.output.ranges(Some(range_of(self.range)));
        }

        if std::mem::take(&mut self.was_table_refused) {
            self.takes_otherwise = true;
            self.lay_the_table();
            self.draw_it_filtered();
        }
    }

    pub fn was_drawn(&mut self, now: Duration) -> Option<Duration> {
        self.drawing = None;
        self.rhythm.was_drawn(now)
    }

    pub fn was_shown(&mut self, at: Duration) -> Option<Underway> {
        let frame = self.rhythm.under_way();
        let haste = self.rhythm.was_shown(at)?;

        self.shown = match self.comes.take() {
            None => return frame,

            Some(Comes::Drawn) => {
                if self.shown.is_some() {
                    tracing::debug!(screen = self.name(), "pictures are drawn again");
                }

                self.front = self.front.other();
                None
            }

            Some(Comes::AsItIs(theirs)) => {
                if self.shown.is_none() {
                    tracing::debug!(
                        screen = self.name(),
                        "a program's picture is shown as it is"
                    );
                }

                self.easel.canvas.gives_back_what_was_lent();
                Some(theirs)
            }
        };
        self.waiting.was_shown(at, self.period, haste);
        frame
    }

    pub fn darken(&mut self) -> Result<()> {
        self.output.darken()?;
        self.was_taken_away();
        Ok(())
    }

    pub fn was_taken_away(&mut self) {
        self.gets_another_chance();
        self.drawing = None;
        self.is_stale = true;
        self.comes = None;
        self.follows_what_was_drawn = false;
        self.shown = None;
        self.rhythm.was_taken_away();

        if let Some(above) = &mut self.above {
            above.was_taken_away();
        }

        self.output.was_taken_away();
    }
}

const fn range_of(range: ColourRange) -> kms::ColourRange {
    match range {
        ColourRange::Automatic => kms::ColourRange::Automatic,
        ColourRange::Full => kms::ColourRange::Full,
        ColourRange::Limited => kms::ColourRange::Limited,
    }
}

fn glow_of(display: &Display) -> Option<Glow> {
    let Primaries {
        red,
        green,
        blue,
        white,
    } = display.panel;

    display.is_hdr().then(|| Glow {
        red_green_blue_white: [red, green, blue, white].map(|corner| (corner.x, corner.y)),
        most_nits: display.most_nits,
        least_nits: display.least_nits,
    })
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.waiting.was_never_shown();

        if let Err(error) = self.output.takes_the_table_off() {
            tracing::debug!(
                screen = self.name(),
                error = &error as &dyn std::error::Error,
                "the warm colours stay on a screen that is let go of"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use vde_config::Settings;
    use vde_core::Rgba;
    use vde_kms::{Card, Connector, cards};
    use vde_render::{Renderer, Writing};
    use vde_theme::Wear;

    use super::{Blamed, Letterhead, Monitor, Patience, Pointers, Then, Tried, Wishes};
    use crate::{screen::best_mode, shell::Order};

    #[test]
    fn a_refused_colour_range_goes_on_without_it() {
        let mut patience = Patience::default();
        let with_range = Tried {
            range: true,
            ..Tried::default()
        };
        let without_range = Tried::default();

        assert_eq!(with_range.blamed(), Some(Blamed::Range));
        assert_eq!(
            patience.after(false, with_range.blamed()),
            Then::GoWithout(Blamed::Range)
        );
        assert_eq!(patience.after(true, with_range.blamed()), Then::TryAgain);
        assert_eq!(patience.after(true, with_range.blamed()), Then::TryAgain);
        assert_eq!(
            patience.after(true, with_range.blamed()),
            Then::GoWithout(Blamed::Range)
        );
        assert_eq!(without_range.blamed(), None);
        assert_eq!(patience.after(false, without_range.blamed()), Then::GiveUp);
    }

    #[test]
    fn a_screen_that_was_lit_costs_nothing_until_it_was_refused_three_times_in_a_row() {
        let mut patience = Patience::default();

        let mut after = |was_ever_lit, blamed| patience.after(was_ever_lit, blamed);
        let hdr = Some(Blamed::Hdr);

        assert_eq!(after(true, hdr), Then::TryAgain);
        assert_eq!(after(true, hdr), Then::TryAgain);
        assert_eq!(after(true, hdr), Then::GoWithout(Blamed::Hdr));
        assert_eq!(after(true, None), Then::TryAgain);
        assert_eq!(after(true, None), Then::TryAgain);
        assert_eq!(after(true, None), Then::GiveUp);
        assert_eq!(after(false, hdr), Then::GoWithout(Blamed::Hdr));
        assert_eq!(after(false, None), Then::GiveUp);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn the_screens_here_take_the_pictures_drawn_for_them() {
        for path in cards().unwrap() {
            let card = Card::open(&path).unwrap();
            let renderer = Renderer::open(Some(card.number().unwrap())).unwrap();

            let fastest = |connector: &Connector| best_mode(&connector.modes, None, &[]);

            for output in card.outputs(&fastest).unwrap().outputs {
                let name = output.connector.name.clone();
                let wishes = Wishes {
                    head: Letterhead {
                        wear: Wear::of(Settings::default().theme()),
                        writing: Writing {
                            font: None,
                            fixed_font: None,
                            share: 1.0,
                        },
                        order: Order::default(),
                    },
                    ground: Rgba::opaque(0, 0, 0),
                    accent: Rgba::opaque(0, 0, 0),
                    pointer: Pointers::wished_for("default".to_owned(), None),
                    screens: BTreeMap::new(),
                    lights_all: false,
                };
                let monitor = Monitor::on(output, &renderer, &wishes);

                assert!(monitor.is_ok(), "{name}: {:?}", monitor.err());
            }
        }
    }
}
