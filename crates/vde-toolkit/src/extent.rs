use vde_core::Size;
use vde_wayland::{Can, Margins, SCALE_ONE, Sides, States};
use vde_widgets::{ChromeLook, Rect};

const SHADOW: u32 = 24;
const GRIP: u32 = 8;
const CORNER: f64 = 18.0;
const LINE: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub states: States,
    pub can: Can,
    pub is_see_through: bool,
}

impl Extent {
    pub fn is_floating(&self) -> bool {
        self.has_an_edge() && self.states.tiled == Sides::default()
    }

    pub const fn has_an_edge(&self) -> bool {
        !self.states.is_maximized && !self.states.is_full_screen
    }

    pub fn margins(&self) -> Margins {
        if !self.has_an_edge() || !self.is_see_through {
            return Margins::default();
        }

        let reach = |is_tiled: bool| if is_tiled { 0 } else { SHADOW };
        let tiled = self.states.tiled;

        Margins {
            left: reach(tiled.left),
            right: reach(tiled.right),
            top: reach(tiled.top),
            bottom: reach(tiled.bottom),
        }
    }

    pub const fn grip(&self) -> u32 {
        GRIP
    }

    pub fn factor(&self) -> f32 {
        self.scale as f32 / SCALE_ONE as f32
    }

    pub fn pixels(&self, length: u32) -> u32 {
        (length * self.scale + SCALE_ONE / 2) / SCALE_ONE
    }

    pub fn whole(&self) -> Size {
        let margins = self.margins();
        let pixels = |length| i32::try_from(self.pixels(length)).unwrap_or(i32::MAX);

        Size {
            width: pixels(self.width + margins.left + margins.right),
            height: pixels(self.height + margins.top + margins.bottom),
        }
    }

    pub fn window(&self) -> Rect {
        let margins = self.margins();
        let Size { width, height } = self.whole();
        let [left, right, top, bottom] = [margins.left, margins.right, margins.top, margins.bottom]
            .map(|margin| self.pixels(margin) as f32);

        Rect::new(
            left,
            top,
            width as f32 - left - right,
            height as f32 - top - bottom,
        )
    }

    pub const fn logical_radius(&self) -> u32 {
        const RADIUS: u32 = 12;

        if self.has_an_edge() && self.is_see_through {
            RADIUS
        } else {
            0
        }
    }

    pub fn radius(&self) -> f32 {
        (self.logical_radius() as f32 * self.factor()).round()
    }

    pub fn shadow(&self) -> f32 {
        if self.has_an_edge() && self.is_see_through {
            self.pixels(SHADOW) as f32
        } else {
            0.0
        }
    }

    pub fn within(&self, x: f64, y: f64) -> (f32, f32) {
        let margins = self.margins();
        let factor = f64::from(self.scale) / f64::from(SCALE_ONE);

        (
            ((x - f64::from(margins.left)) * factor) as f32,
            ((y - f64::from(margins.top)) * factor) as f32,
        )
    }

    pub fn on_the_surface(&self, rect: Rect) -> vde_core::Rect {
        let margins = self.margins();
        let logical = |length: f32| (length / self.factor()).round() as i32;
        let (left, top) = (logical(rect.x), logical(rect.y));

        vde_core::Rect::new(
            left + margins.left as i32,
            top + margins.top as i32,
            logical(rect.right()) - left,
            logical(rect.bottom()) - top,
        )
    }

    pub fn once_floating(self, (width, height): (u32, u32)) -> Self {
        Self {
            width,
            height,
            states: States::default(),
            ..self
        }
    }

    pub fn hangs_at(&self, (x, y): (i32, i32), is_leftward: bool) -> (i32, i32) {
        let margins = self.margins();
        let x = if is_leftward {
            self.width as i32 - x
        } else {
            x
        };

        (x + margins.left as i32, y + margins.top as i32)
    }

    pub fn edges_at(&self, x: f64, y: f64) -> Option<Sides> {
        let margins = self.margins();

        if margins.is_empty() {
            return None;
        }

        let x = x - f64::from(margins.left);
        let y = y - f64::from(margins.top);
        let width = f64::from(self.width);
        let height = f64::from(self.height);

        let within = |reach: f64| Sides {
            left: margins.left > 0 && x < reach,
            right: margins.right > 0 && x >= width - reach,
            top: margins.top > 0 && y < reach,
            bottom: margins.bottom > 0 && y >= height - reach,
        };

        let is_at_the_line = within(LINE) != Sides::default();

        (is_at_the_line || self.is_cut_off_by_a_corner(x, y))
            .then(|| within(CORNER))
            .filter(|sides| *sides != Sides::default())
    }

    fn is_cut_off_by_a_corner(&self, x: f64, y: f64) -> bool {
        let radius = f64::from(self.logical_radius()) - LINE;
        let beyond = |at: f64, length: u32| {
            (radius + LINE - at)
                .max(at - f64::from(length) + radius + LINE)
                .max(0.0)
        };

        beyond(x, self.width).hypot(beyond(y, self.height)) > radius
    }

    pub fn chrome_look(&self) -> ChromeLook {
        ChromeLook {
            can_minimize: self.can.minimize,
            can_maximize: self.can.maximize,
            is_maximized: self.states.is_maximized,
            is_active: self.states.is_active,
            ..ChromeLook::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use vde_core::Size;
    use vde_wayland::{Can, Sides, States};

    use super::{Extent, SHADOW};

    fn floating(scale: u32) -> Extent {
        Extent {
            width: 800,
            height: 500,
            scale,
            states: States::default(),
            can: Can::default(),
            is_see_through: true,
        }
    }

    #[test]
    fn a_window_that_fills_its_place_has_no_shadow_and_no_edges() {
        let maximized = Extent {
            states: States {
                is_maximized: true,
                ..States::default()
            },
            ..floating(120)
        };

        assert_eq!(
            maximized.whole(),
            Size {
                width: 800,
                height: 500
            }
        );
        assert_eq!(maximized.radius(), 0.0);
        assert_eq!(maximized.edges_at(0.0, 0.0), None);
    }

    #[test]
    fn a_tab_hangs_below_the_pointer_with_the_shadow_of_its_new_window_counted_in() {
        let maximized = Extent {
            width: 1920,
            height: 1080,
            states: States {
                is_maximized: true,
                ..States::default()
            },
            ..floating(120)
        };
        let new = maximized.once_floating((800, 500));
        let shadow = SHADOW as i32;

        assert_eq!(new, floating(120));
        assert_eq!(new.hangs_at((98, 20), false), (98 + shadow, 20 + shadow));
        assert_eq!(new.hangs_at((98, 20), true), (702 + shadow, 20 + shadow));
    }

    #[test]
    fn a_tiled_window_keeps_its_corners_and_a_shadow_where_it_touches_nothing() {
        let tiled = Extent {
            states: States {
                tiled: Sides {
                    left: true,
                    ..Sides::default()
                },
                ..States::default()
            },
            ..floating(120)
        };
        let margins = tiled.margins();

        assert_eq!((margins.left, margins.right), (0, SHADOW));
        assert_eq!(tiled.radius(), floating(120).radius());
        assert_eq!(tiled.shadow(), floating(120).shadow());
    }

    #[test]
    fn a_window_is_resized_by_its_line_and_outside_and_near_a_corner_by_both_sides() {
        let extent = floating(120);
        let edge = f64::from(SHADOW);
        let bottom_right = Some(Sides {
            right: true,
            bottom: true,
            ..Sides::default()
        });

        assert_eq!(extent.edges_at(edge + 5.0, edge + 200.0), None);
        assert_eq!(extent.edges_at(edge + 8.0, edge + 8.0), None);
        assert_eq!(extent.edges_at(edge + 797.0, edge + 497.0), bottom_right);
        assert_eq!(
            extent.edges_at(edge + 1.0, edge + 200.0),
            Some(Sides {
                left: true,
                ..Sides::default()
            })
        );
        assert_eq!(
            extent.edges_at(edge - 3.0, edge + 200.0),
            Some(Sides {
                left: true,
                ..Sides::default()
            })
        );
        assert_eq!(
            extent.edges_at(edge - 3.0, edge + 4.0),
            Some(Sides {
                left: true,
                top: true,
                ..Sides::default()
            })
        );
    }
}
