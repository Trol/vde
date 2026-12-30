use vde_core::{Edge, Key, KeyEvent, Keypad};
use vde_wayland::{Along, Margins, Pointed, PointerShape, Sides, States};
use vde_widgets::{Coming, Icon, Measure, Moving, Rect, Shape};

#[derive(Clone, Debug, Default)]
pub struct Mirror {
    pub is_leftward: bool,
    pub origin: f32,
    pub width: f32,
    pub islands: Vec<Rect>,
    pub held: Option<Rect>,
}

impl Mirror {
    pub fn for_window(is_leftward: bool, width: f32) -> Self {
        Self {
            is_leftward,
            origin: 0.0,
            width,
            islands: Vec::new(),
            held: None,
        }
    }

    pub fn set(&mut self, is_leftward: bool, origin: f32, width: f32) {
        if self.is_leftward != is_leftward || self.origin != origin || self.width != width {
            self.is_leftward = is_leftward;
            self.origin = origin;
            self.width = width;
            self.held = None;
            self.islands.clear();
        }
    }

    pub fn axis(&self) -> f32 {
        2.0 * self.origin + self.width
    }

    pub fn rect(&self, rect: Rect) -> Rect {
        Rect {
            x: self.axis() - rect.x - rect.width,
            ..rect
        }
    }

    pub fn shift_of(&self, island: Rect) -> f32 {
        self.axis() - 2.0 * island.x - island.width
    }

    pub fn island_at_mirrored(&self, x: f32, y: f32) -> Option<Rect> {
        self.islands
            .iter()
            .rev()
            .copied()
            .find(|island| self.rect(*island).holds(x, y))
    }

    pub fn island_containing(&self, rect: Rect) -> Option<Rect> {
        let mid_x = rect.x + rect.width / 2.0;
        let mid_y = rect.y + rect.height / 2.0;

        self.islands
            .iter()
            .rev()
            .copied()
            .find(|island| island.holds(mid_x, mid_y))
    }

    pub fn shapes(&mut self, shapes: &[Shape], measure: &Measure) -> Vec<Shape> {
        self.islands.clear();

        let axis = self.axis();
        let whole = Rect::new(self.origin, 0.0, self.width, f32::MAX);
        let mut current: Option<Rect> = None;
        let mut out = Vec::with_capacity(shapes.len());

        for shape in shapes {
            match shape {
                Shape::Island(next) => {
                    current = *next;

                    if let Some(rect) = *next
                        && !(rect.x <= whole.x && rect.width >= self.width)
                        && !self.islands.contains(&rect)
                    {
                        self.islands.push(rect);
                    }

                    out.push(Shape::Island(next.map(|rect| mirror_rect(rect, axis))));
                }

                _ => {
                    let shift = current.map(|island| axis - 2.0 * island.x - island.width);

                    out.push(turn_shape(shape, axis, shift, measure));
                }
            }
        }

        out
    }

    pub fn compose_rect(&self, rect: Rect) -> Rect {
        match self.island_containing(rect) {
            Some(island) => rect.moved(self.shift_of(island), 0.0),
            None => self.rect(rect),
        }
    }

    pub fn press_at(&mut self, px: f32, py: f32) {
        if self.is_leftward {
            self.held = self.island_at_mirrored(px, py);
        } else {
            self.held = None;
        }
    }

    pub fn release(&mut self) {
        self.held = None;
    }

    pub fn x_in(&self, wx: f64, wy: f64, window_width: f64, factor: f32) -> f64 {
        if !self.is_leftward {
            return wx;
        }

        let factor = f64::from(factor.max(f32::EPSILON));
        let px = (wx * factor) as f32 + self.origin;
        let py = (wy * factor) as f32;

        match self.held.or_else(|| self.island_at_mirrored(px, py)) {
            Some(island) => f64::from(px - self.shift_of(island) - self.origin) / factor,
            None => window_width - wx,
        }
    }

    #[cfg(test)]
    pub fn logical_rect(&self, rect: vde_core::Rect, width: u32) -> vde_core::Rect {
        if !self.is_leftward {
            return rect;
        }

        vde_core::Rect::new(
            width as i32 - rect.origin.x - rect.size.width,
            rect.origin.y,
            rect.size.width,
            rect.size.height,
        )
    }

    pub fn surface_rect(
        &self,
        rect: vde_core::Rect,
        face_left: u32,
        real_left: u32,
        width: u32,
    ) -> vde_core::Rect {
        if !self.is_leftward {
            return rect;
        }

        let wx = rect.origin.x - face_left as i32;
        let mirrored = width as i32 - wx - rect.size.width;

        vde_core::Rect::new(
            real_left as i32 + mirrored,
            rect.origin.y,
            rect.size.width,
            rect.size.height,
        )
    }
}

pub fn is_leftward_now() -> bool {
    vde_words::spoken().is_leftward()
}

pub fn mirror_rect(rect: Rect, axis: f32) -> Rect {
    Rect {
        x: axis - rect.x - rect.width,
        ..rect
    }
}

pub fn sides(sides: Sides) -> Sides {
    Sides {
        left: sides.right,
        right: sides.left,
        ..sides
    }
}

pub fn states(states: States) -> States {
    States {
        tiled: sides(states.tiled),
        ..states
    }
}

pub fn margins(margins: Margins) -> Margins {
    Margins {
        left: margins.right,
        right: margins.left,
        ..margins
    }
}

pub fn edge(edge: Edge) -> Edge {
    match edge {
        Edge::Left => Edge::Right,
        Edge::Right => Edge::Left,
        other => other,
    }
}

pub fn along(along: Along) -> Along {
    match along {
        Along::Start => Along::End,
        Along::End => Along::Start,
        Along::Middle => Along::Middle,
    }
}

pub fn pointer_shape(shape: PointerShape) -> PointerShape {
    match shape {
        PointerShape::Resize(resized) => PointerShape::Resize(sides(resized)),
        other => other,
    }
}

pub fn icon(icon: Icon) -> Icon {
    match icon {
        Icon::Left => Icon::Right,
        Icon::Right => Icon::Left,
        Icon::Forward => Icon::Backward,
        Icon::Backward => Icon::Forward,
        Icon::Undo => Icon::Redo,
        Icon::Redo => Icon::Undo,
        other => other,
    }
}

pub fn key_event(mut event: KeyEvent, is_typing: bool) -> KeyEvent {
    if is_typing || !event.modifiers.without_locks().is_empty() {
        return event;
    }

    event.key = match event.key {
        Key::Left => Key::Right,
        Key::Right => Key::Left,
        Key::Keypad(Keypad::Left) => Key::Keypad(Keypad::Right),
        Key::Keypad(Keypad::Right) => Key::Keypad(Keypad::Left),
        other => other,
    };
    event
}

pub fn scrolled(pointed: Pointed) -> Pointed {
    match pointed {
        Pointed::Scrolled {
            across,
            down,
            is_smooth,
        } => Pointed::Scrolled {
            across: -across,
            down,
            is_smooth,
        },
        other => other,
    }
}

fn turn_rect(rect: Rect, axis: f32, shift: Option<f32>) -> Rect {
    match shift {
        Some(shift) => rect.moved(shift, 0.0),
        None => mirror_rect(rect, axis),
    }
}

fn turn_shape(shape: &Shape, axis: f32, shift: Option<f32>, measure: &Measure) -> Shape {
    let rect = |r: Rect| turn_rect(r, axis, shift);

    match shape {
        Shape::Picture {
            rect: r,
            picture,
            opacity,
        } => Shape::Picture {
            rect: rect(*r),
            picture: picture.clone(),
            opacity: *opacity,
        },

        Shape::Fill {
            rect: r,
            tint,
            radius,
        } => Shape::Fill {
            rect: rect(*r),
            tint: *tint,
            radius: *radius,
        },

        Shape::Light {
            rect: r,
            tint,
            radius,
            middle,
            reach,
            gaps,
        } => Shape::Light {
            rect: rect(*r),
            tint: *tint,
            radius: *radius,
            middle: *middle,
            reach: *reach,
            gaps: *gaps,
        },

        Shape::Border {
            rect: r,
            tint,
            radius,
            width,
        } => Shape::Border {
            rect: rect(*r),
            tint: *tint,
            radius: *radius,
            width: *width,
        },

        Shape::Shadow {
            rect: r,
            reach,
            tint,
        } => Shape::Shadow {
            rect: rect(*r),
            reach: *reach,
            tint: *tint,
        },

        Shape::Text {
            x,
            y,
            text,
            size,
            tint,
            behind,
            is_bold,
        } => {
            let new_x = match shift {
                Some(shift) => *x + shift,
                None => axis - *x - measure.width_as(*size, *is_bold, text),
            };

            Shape::Text {
                x: new_x,
                y: *y,
                text: text.clone(),
                size: *size,
                tint: *tint,
                behind: *behind,
                is_bold: *is_bold,
            }
        }

        Shape::Icon {
            rect: r,
            icon: glyph,
            tint,
            behind,
        } => Shape::Icon {
            rect: rect(*r),
            icon: if shift.is_some() {
                *glyph
            } else {
                icon(*glyph)
            },
            tint: *tint,
            behind: *behind,
        },

        Shape::Named {
            rect: r,
            family,
            tint,
            behind,
        } => Shape::Named {
            rect: rect(*r),
            family: family.clone(),
            tint: *tint,
            behind: *behind,
        },

        Shape::Specimen {
            rect: r,
            words,
            lettered,
            behind,
            opacity,
        } => Shape::Specimen {
            rect: rect(*r),
            words: words.clone(),
            lettered: lettered.clone(),
            behind: *behind,
            opacity: *opacity,
        },

        Shape::ClipTo(within) => Shape::ClipTo(within.map(rect)),
        Shape::Island(within) => Shape::Island(within.map(rect)),
        Shape::Moving(moving) => Shape::Moving(turn_moving(moving, axis, shift)),
    }
}

fn turn_moving(moving: &Moving, axis: f32, shift: Option<f32>) -> Moving {
    let rect = |r: Rect| turn_rect(r, axis, shift);

    match moving {
        Moving::Gliding {
            who,
            along,
            rect: r,
            tint,
            radius,
            is_held,
        } => Moving::Gliding {
            who: *who,
            along: *along,
            rect: rect(*r),
            tint: *tint,
            radius: *radius,
            is_held: *is_held,
        },

        Moving::Joined {
            who,
            rect: r,
            tint,
            behind,
            radius,
            is_held,
        } => Moving::Joined {
            who: *who,
            rect: rect(*r),
            tint: *tint,
            behind: *behind,
            radius: *radius,
            is_held: *is_held,
        },

        Moving::Ring {
            who,
            rect: r,
            tint,
            radius,
            width,
        } => Moving::Ring {
            who: *who,
            rect: rect(*r),
            tint: *tint,
            radius: *radius,
            width: *width,
        },

        Moving::Glow {
            who,
            rect: r,
            tint,
            radius,
            is_on,
        } => Moving::Glow {
            who: *who,
            rect: rect(*r),
            tint: *tint,
            radius: *radius,
            is_on: *is_on,
        },

        Moving::Orbit { rect: r, tint } => Moving::Orbit {
            rect: rect(*r),
            tint: *tint,
        },

        Moving::Card {
            who,
            rect: r,
            tint,
            edge,
            radius,
            width,
            reach,
        } => Moving::Card {
            who: *who,
            rect: rect(*r),
            tint: *tint,
            edge: *edge,
            radius: *radius,
            width: *width,
            reach: *reach,
        },

        Moving::ClipTo(who) => Moving::ClipTo(*who),

        Moving::Drain {
            rect: r,
            tint,
            from,
            until,
        } => Moving::Drain {
            rect: rect(*r),
            tint: *tint,
            from: *from,
            until: *until,
        },

        Moving::Hop {
            stops,
            tint,
            motion,
            speed,
        } => Moving::Hop {
            stops: stops.iter().copied().map(rect).collect(),
            tint: *tint,
            motion: *motion,
            speed: *speed,
        },

        Moving::Enter(coming) => Moving::Enter(Coming {
            from: if shift.is_some() {
                coming.from
            } else {
                (-coming.from.0, coming.from.1)
            },
            at: if shift.is_some() {
                coming.at
            } else {
                (-coming.at.0, coming.at.1)
            },
            ..*coming
        }),

        Moving::Entered => Moving::Entered,
    }
}

#[cfg(test)]
mod tests;
