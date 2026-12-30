use std::{collections::HashMap, env, fs};

use vde_color::Described;
use vde_core::{Point, Rect, Scale, Seen, Size};
use vde_protocol::names_of_a_pointer;
use vde_render::{Picture, Renderer};
use xcursor::{
    CursorTheme,
    parser::{Image, parse_xcursor},
};

use crate::{arrow, error::Result, shell::Shape};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pointers {
    pub name: String,
    pub size: u32,
}

#[derive(Clone)]
pub struct Shaped {
    pub number: u64,
    pub picture: Picture,
    pub tip: Point,
    pub size: Size,
    pub seen: Seen,
    pub colours: Described,
}

pub struct Shapes {
    theme: Pointers,
    found: CursorTheme,
    scale: Scale,
    kept: HashMap<Shape, Shaped>,
    last_number: u64,
}

impl Pointers {
    pub fn wished_for(name: Option<&str>, size: Option<u32>) -> Self {
        const USUAL: &str = "default";
        const USUAL_SIZE: u32 = 24;
        const LARGEST: u32 = 256;

        let said = |name: &str| env::var(name).ok().filter(|said| !said.is_empty());

        Self {
            name: name
                .map(str::to_owned)
                .or_else(|| said("XCURSOR_THEME"))
                .unwrap_or_else(|| USUAL.to_owned()),
            size: size
                .or_else(|| said("XCURSOR_SIZE")?.parse().ok())
                .unwrap_or(USUAL_SIZE)
                .clamp(8, LARGEST),
        }
    }
}

impl Shapes {
    pub fn of(theme: &Pointers, scale: Scale) -> Self {
        Self {
            found: CursorTheme::load(&theme.name),
            theme: theme.clone(),
            scale,
            kept: HashMap::new(),
            last_number: u64::MAX,
        }
    }

    pub fn heed(&mut self, theme: &Pointers, scale: Scale) {
        if self.theme != *theme || self.scale != scale {
            *self = Self {
                last_number: self.last_number,
                ..Self::of(theme, scale)
            };
        }
    }

    pub fn shaped(&mut self, shape: Shape, renderer: &Renderer) -> Result<Shaped> {
        if let Some(known) = self.kept.get(&shape) {
            return Ok(known.clone());
        }

        self.last_number -= 1;

        let wanted = self.scale.to_physical(self.theme.size as i32).max(1);
        let shaped = match self.image(shape, wanted) {
            Some(image) => themed(&image, wanted, self.last_number, renderer)?,
            None => ours(self.scale, self.last_number, renderer)?,
        };

        self.kept.insert(shape, shaped.clone());
        Ok(shaped)
    }

    fn image(&self, shape: Shape, wanted: i32) -> Option<Image> {
        names_of_a_pointer(shape as u32)
            .iter()
            .filter_map(|name| self.found.load_icon(name))
            .find_map(|path| nearest(parse_xcursor(&fs::read(path).ok()?)?, wanted))
    }
}

fn nearest(images: Vec<Image>, wanted: i32) -> Option<Image> {
    images
        .into_iter()
        .filter(|image| {
            let bytes = u64::from(image.width) * u64::from(image.height) * 4;

            image.size > 0 && bytes > 0 && image.pixels_rgba.len() as u64 == bytes
        })
        .min_by_key(|image| {
            let size = image.size as i32;

            (size.abs_diff(wanted), size < wanted)
        })
}

fn themed(image: &Image, wanted: i32, number: u64, renderer: &Renderer) -> Result<Shaped> {
    let picture = renderer.picture(
        Size {
            width: image.width as i32,
            height: image.height as i32,
        },
        true,
    )?;
    let is_as_wished = image.size as i32 == wanted;
    let grown = |length: u32| {
        if is_as_wished {
            length as i32
        } else {
            (i64::from(length) * i64::from(wanted) / i64::from(image.size)) as i32
        }
    };

    picture.fill(image.width * 4, |pixels| {
        for (pixel, of_the_theme) in pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(image.pixels_rgba.as_chunks::<4>().0)
        {
            let [red, green, blue, alpha] = *of_the_theme;

            *pixel = [blue, green, red, alpha];
        }

        Ok(())
    })?;

    Ok(Shaped {
        number,
        picture,
        tip: Point {
            x: grown(image.xhot),
            y: grown(image.yhot),
        },
        size: Size {
            width: grown(image.width).max(1),
            height: grown(image.height).max(1),
        },
        colours: Described::SRGB,
        seen: Seen::WHOLE,
    })
}

fn ours(scale: Scale, number: u64, renderer: &Renderer) -> Result<Shaped> {
    let size = scale
        .area(Rect {
            size: arrow::SIZE,
            ..Rect::default()
        })
        .size;
    let picture = renderer.picture(size, true)?;

    picture.fill(size.width as u32 * 4, |pixels| {
        arrow::drawn(pixels, scale);
        Ok(())
    })?;

    Ok(Shaped {
        number,
        picture,
        tip: Point {
            x: scale.to_physical(arrow::TIP.x),
            y: scale.to_physical(arrow::TIP.y),
        },
        size,
        seen: Seen::WHOLE,
        colours: Described::SRGB,
    })
}

#[cfg(test)]
mod tests {
    use xcursor::parser::Image;

    use super::nearest;

    fn image(size: u32) -> Image {
        Image {
            size,
            width: size,
            height: size,
            xhot: 0,
            yhot: 0,
            delay: 0,
            pixels_rgba: vec![0; (size * size * 4) as usize],
            pixels_argb: Vec::new(),
        }
    }

    #[test]
    fn the_picture_nearest_to_what_is_wished_for_is_taken_and_the_larger_of_two() {
        let of =
            |wanted| nearest(vec![image(24), image(32), image(48)], wanted).map(|image| image.size);

        assert_eq!(of(24), Some(24));
        assert_eq!(of(28), Some(32));
        assert_eq!(of(200), Some(48));
        assert_eq!(nearest(Vec::new(), 24), None);
    }
}
