use std::{array, fmt, slice};

use crate::{
    calibration::{self, Calibration},
    described::{Described, Parametric, Signal, TABLE_POINTS, table_decoded},
    matrix::Matrix,
    primaries::{Chromaticity, Primaries, bradford_adaptation},
    transfer::Transfer,
};

const HEADER: usize = 128;
const HEADER_AND_COUNT: usize = HEADER + 4;
const TAG_ENTRY: usize = 12;
const MOST_TAGS: u32 = 1024;
const XYZ_TAG_BYTES: usize = 20;
const CHAD_TAG_BYTES: usize = 44;
const MOST_CURVE_TAG_BYTES: usize = 12 + 65_536 * 2;
const MOST_DESCRIPTION_TAG_BYTES: usize = 1 << 16;
const D50: [f64; 3] = [63_190.0 / 65_536.0, 1.0, 54_061.0 / 65_536.0];
const HALF_A_STEP: f64 = 0.5 / 255.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Display,
    ColourSpace,
    Other([u8; 4]),
}

impl Class {
    const fn of(bytes: [u8; 4]) -> Self {
        match &bytes {
            b"mntr" => Self::Display,
            b"spac" => Self::ColourSpace,
            _ => Self::Other(bytes),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Gamma(f64),
    Table(Vec<u16>),
    Parametric {
        gamma: f64,
        scale: f64,
        offset: f64,
        slope: f64,
        from: f64,
        above: f64,
        below: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rgb {
    pub colorants: [[f64; 3]; 3],
    pub curves: [Curve; 3],
    pub white: Option<[f64; 3]>,
    pub adaptation: Option<Matrix>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Space {
    Grey(Curve),
    Rgb(Box<Rgb>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub version: (u8, u8),
    pub class: Class,
    pub space: Space,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooShort,
    Signature,
    ConnectionSpace,
    UnsupportedSpace,
    TooManyTags,
    MissingTag([u8; 4]),
    TagOutOfBounds([u8; 4]),
    TagTooLong([u8; 4]),
    BadTag([u8; 4]),
    UnsupportedVersion(u8),
    UnsupportedClass([u8; 4]),
    MissingWhitePoint,
    InvalidAdaptation,
    ImplausiblePrimaries,
    InvalidCurve,
    CurveNotRepresentable,
    NotMonotone,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => f.write_str("the profile ends before its header or tag table"),
            Self::Signature => f.write_str("the profile does not carry the ICC signature"),
            Self::ConnectionSpace => f.write_str("the profile connection space is not XYZ"),

            Self::UnsupportedSpace => {
                f.write_str("the colour space of the profile is not supported")
            }

            Self::TooManyTags => f.write_str("the profile has more tags than allowed"),
            Self::MissingTag(name) => write!(f, "the profile lacks the {} tag", tag_name(*name)),

            Self::TagOutOfBounds(name) => {
                write!(
                    f,
                    "the {} tag runs past the end of the profile",
                    tag_name(*name)
                )
            }

            Self::TagTooLong(name) => write!(f, "the {} tag is too large", tag_name(*name)),
            Self::BadTag(name) => write!(f, "the {} tag cannot be read", tag_name(*name)),

            Self::UnsupportedVersion(major) => {
                write!(f, "ICC version {major} is not supported")
            }

            Self::UnsupportedClass(class) => {
                write!(f, "profile class {} is not supported", tag_name(*class))
            }

            Self::MissingWhitePoint => f.write_str("the profile gives no media white point"),
            Self::InvalidAdaptation => f.write_str("the chromatic adaptation cannot be undone"),
            Self::ImplausiblePrimaries => f.write_str("no screen has corners like these"),
            Self::InvalidCurve => f.write_str("a tone curve of the profile is not valid"),

            Self::CurveNotRepresentable => {
                f.write_str("a sampled tone curve cannot be held closely enough")
            }

            Self::NotMonotone => f.write_str("a tone curve of the profile falls back on itself"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, PartialEq, Eq)]
pub enum ReadError<E> {
    Io(E),
    Profile(Error),
}

impl<E: fmt::Display> fmt::Display for ReadError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Profile(error) => error.fmt(f),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for ReadError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Profile(error) => Some(error),
        }
    }
}

impl Space {
    pub fn is_in_the_two_pieces_of_srgb(&self) -> bool {
        match self {
            Self::Grey(curve) => are_the_two_pieces_of_srgb(slice::from_ref(curve)),
            Self::Rgb(rgb) => are_the_two_pieces_of_srgb(&rgb.curves),
        }
    }
}

impl Curve {
    fn parsed(tag: &[u8]) -> Option<Self> {
        match tag.get(..4)? {
            b"curv" => {
                let count = long(tag, 8)? as usize;
                let end = 12_usize.checked_add(count.checked_mul(2)?)?;
                let values = tag.get(12..end)?;
                let values: Vec<u16> = values
                    .as_chunks()
                    .0
                    .iter()
                    .map(|value| u16::from_be_bytes(*value))
                    .collect();

                Some(match values[..] {
                    [] => Self::Gamma(1.0),
                    [gamma] => Self::Gamma(f64::from(gamma) / 256.0),
                    _ => Self::Table(values),
                })
            }

            b"para" => {
                let kind = u16::from_be_bytes(tag.get(8..10)?.try_into().ok()?);
                let number = |place: usize| fixed(tag, 12 + place * 4);
                let gamma = number(0)?;

                let (mut scale, mut offset, mut slope) = (1.0, 0.0, 0.0);
                let (mut from, mut above, mut below) = (0.0, 0.0, 0.0);

                if kind >= 1 {
                    (scale, offset) = (number(1)?, number(2)?);
                    from = if scale == 0.0 { 0.0 } else { -offset / scale };
                }

                match kind {
                    0 | 1 => {}

                    2 => {
                        above = number(3)?;
                        below = above;
                    }

                    3 => (slope, from) = (number(3)?, number(4)?),

                    4 => {
                        (slope, from) = (number(3)?, number(4)?);
                        (above, below) = (number(5)?, number(6)?);
                    }

                    _ => return None,
                }

                Some(Self::Parametric {
                    gamma,
                    scale,
                    offset,
                    slope,
                    from,
                    above,
                    below,
                })
            }

            _ => None,
        }
    }

    pub fn light(&self, signal: f64) -> f64 {
        let signal = signal.clamp(0.0, 1.0);
        let light = match self {
            Self::Gamma(gamma) => signal.powf(*gamma),

            Self::Table(values) => {
                let at = signal * (values.len() - 1) as f64;
                let below = at.floor() as usize;
                let above = (below + 1).min(values.len() - 1);

                let [low, high] = [below, above].map(|place| f64::from(values[place]) / 65_535.0);

                low + (high - low) * (at - below as f64)
            }

            Self::Parametric {
                gamma,
                scale,
                offset,
                slope,
                from,
                above,
                below,
            } => {
                if signal >= *from {
                    (scale * signal + offset).max(0.0).powf(*gamma) + above
                } else {
                    slope * signal + below
                }
            }
        };

        light.clamp(0.0, 1.0)
    }

    pub(crate) fn rises(&self) -> bool {
        const LOOKED_AT: usize = 4096;
        const NOT_SEEN: f64 = 1e-4;

        let mut highest = 0.0_f64;

        let mut rises_at = |light: f64| {
            let holds = light >= highest - NOT_SEEN;

            highest = highest.max(light);
            holds
        };

        match self {
            Self::Table(values) => values
                .iter()
                .all(|value| rises_at(f64::from(*value) / f64::from(u16::MAX))),

            Self::Gamma(_) | Self::Parametric { .. } => {
                (0..=LOOKED_AT).all(|step| rises_at(self.light(step as f64 / LOOKED_AT as f64)))
            }
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        match self {
            Self::Gamma(gamma) => gamma.is_finite() && *gamma > 0.0,
            Self::Table(values) => values.len() >= 2,

            Self::Parametric {
                gamma,
                scale,
                offset,
                slope,
                from,
                above,
                below,
            } => {
                [gamma, scale, offset, slope, from, above, below]
                    .into_iter()
                    .all(|number| number.is_finite())
                    && *gamma > 0.0
            }
        }
    }

    fn exact_gamma(&self) -> Option<f64> {
        match self {
            Self::Gamma(gamma) => Some(*gamma),

            Self::Parametric {
                gamma,
                scale,
                offset,
                slope,
                from,
                above,
                below,
            } if *scale == 1.0
                && *offset == 0.0
                && *slope == 0.0
                && *from <= 0.0
                && *above == 0.0
                && *below == 0.0 =>
            {
                Some(*gamma)
            }

            _ => None,
        }
    }

    fn as_parametric(&self) -> Option<Parametric> {
        match self {
            Self::Gamma(gamma) => Some(Parametric {
                gamma: *gamma as f32,
                scale: 1.0,
                offset: 0.0,
                slope: 0.0,
                from: 0.0,
                above: 0.0,
                below: 0.0,
            }),

            Self::Parametric {
                gamma,
                scale,
                offset,
                slope,
                from,
                above,
                below,
            } => Some(Parametric {
                gamma: *gamma as f32,
                scale: *scale as f32,
                offset: *offset as f32,
                slope: *slope as f32,
                from: *from as f32,
                above: *above as f32,
                below: *below as f32,
            }),

            Self::Table(_) => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Entry {
    name: [u8; 4],
    offset: u32,
    size: u32,
}

struct Contents {
    version: (u8, u8),
    class: Class,
    space_tag: [u8; 4],
    entries: Vec<Entry>,
}

impl Contents {
    fn read<E>(
        length: u64,
        read_at: &mut impl FnMut(u64, &mut [u8]) -> Result<(), E>,
    ) -> Result<Self, ReadError<E>> {
        if length < HEADER_AND_COUNT as u64 {
            return Err(ReadError::Profile(Error::TooShort));
        }

        let mut head = [0; HEADER_AND_COUNT];

        read_at(0, &mut head).map_err(ReadError::Io)?;

        if &head[36..40] != b"acsp" {
            return Err(ReadError::Profile(Error::Signature));
        }

        if &head[20..24] != b"XYZ " {
            return Err(ReadError::Profile(Error::ConnectionSpace));
        }

        let space_tag: [u8; 4] = head[16..20].try_into().unwrap();

        if !matches!(&space_tag, b"RGB " | b"GRAY") {
            return Err(ReadError::Profile(Error::UnsupportedSpace));
        }

        let version = (head[8], head[9]);
        let class = Class::of(head[12..16].try_into().unwrap());
        let count = u32::from_be_bytes(head[HEADER..HEADER_AND_COUNT].try_into().unwrap());

        if count > MOST_TAGS {
            return Err(ReadError::Profile(Error::TooManyTags));
        }

        let table_bytes = count as usize * TAG_ENTRY;
        let table_end = HEADER_AND_COUNT as u64 + table_bytes as u64;

        if table_end > length {
            return Err(ReadError::Profile(Error::TooShort));
        }

        let mut raw_table = vec![0; table_bytes];

        read_at(HEADER_AND_COUNT as u64, &mut raw_table).map_err(ReadError::Io)?;

        let entries = raw_table
            .as_chunks::<TAG_ENTRY>()
            .0
            .iter()
            .map(|entry| Entry {
                name: entry[0..4].try_into().unwrap(),
                offset: u32::from_be_bytes(entry[4..8].try_into().unwrap()),
                size: u32::from_be_bytes(entry[8..12].try_into().unwrap()),
            })
            .collect();

        Ok(Self {
            version,
            class,
            space_tag,
            entries,
        })
    }
}

impl Profile {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut read = |at: u64, into: &mut [u8]| -> Result<(), Error> {
            let start = usize::try_from(at).map_err(|_| Error::TooShort)?;
            let end = start.checked_add(into.len()).ok_or(Error::TooShort)?;

            let slice = bytes.get(start..end).ok_or(Error::TooShort)?;

            into.copy_from_slice(slice);
            Ok(())
        };

        match Self::read_from(bytes.len() as u64, &mut read) {
            Ok(profile) => Ok(profile),
            Err(ReadError::Profile(error) | ReadError::Io(error)) => Err(error),
        }
    }

    pub fn read_from<E>(
        length: u64,
        mut read_at: impl FnMut(u64, &mut [u8]) -> Result<(), E>,
    ) -> Result<Self, ReadError<E>> {
        let contents = Contents::read(length, &mut read_at)?;

        Self::of(&contents, length, &mut read_at)
    }

    pub(crate) fn read_with_calibration<E>(
        length: u64,
        mut read_at: impl FnMut(u64, &mut [u8]) -> Result<(), E>,
    ) -> Result<(Self, Option<Calibration>), ReadError<E>> {
        let contents = Contents::read(length, &mut read_at)?;
        let profile = Self::of(&contents, length, &mut read_at)?;

        let calibration = find_entry(&contents.entries, *b"vcgt")
            .map(|entry| read_calibration(entry, length, &mut read_at))
            .transpose()?;

        Ok((profile, calibration))
    }

    fn of<E>(
        contents: &Contents,
        length: u64,
        mut read_at: &mut impl FnMut(u64, &mut [u8]) -> Result<(), E>,
    ) -> Result<Self, ReadError<E>> {
        let Contents {
            version,
            class,
            space_tag,
            entries,
        } = contents;

        let space = match space_tag {
            b"GRAY" => {
                let curve = read_curve(entries, length, *b"kTRC", &mut Vec::new(), &mut read_at)?;

                Space::Grey(curve)
            }

            b"RGB " => {
                let red = read_xyz(entries, length, *b"rXYZ", &mut read_at)?;
                let green = read_xyz(entries, length, *b"gXYZ", &mut read_at)?;
                let blue = read_xyz(entries, length, *b"bXYZ", &mut read_at)?;

                let mut seen = Vec::new();

                let curves = [
                    read_curve(entries, length, *b"rTRC", &mut seen, &mut read_at)?,
                    read_curve(entries, length, *b"gTRC", &mut seen, &mut read_at)?,
                    read_curve(entries, length, *b"bTRC", &mut seen, &mut read_at)?,
                ];

                let white = find_entry(entries, *b"wtpt")
                    .map(|entry| read_xyz_entry(entry, length, &mut read_at))
                    .transpose()?;
                let adaptation = find_entry(entries, *b"chad")
                    .map(|entry| read_chad_entry(entry, length, &mut read_at))
                    .transpose()?;

                Space::Rgb(Box::new(Rgb {
                    colorants: [red, green, blue],
                    curves,
                    white,
                    adaptation,
                }))
            }

            _ => return Err(ReadError::Profile(Error::UnsupportedSpace)),
        };

        Ok(Self {
            version: *version,
            class: *class,
            space,
        })
    }

    pub fn primaries(&self) -> Result<Primaries, Error> {
        let Space::Rgb(rgb) = &self.space else {
            return Err(Error::UnsupportedSpace);
        };
        let Rgb {
            colorants: [red, green, blue],
            white,
            adaptation,
            ..
        } = rgb.as_ref();

        let to_d50 = Matrix([0, 1, 2].map(|row| [red[row], green[row], blue[row]]));
        let (unadapt, native_white) = match (adaptation, white) {
            (Some(chad), _) => {
                let inverse = chad.inverse().ok_or(Error::InvalidAdaptation)?;

                (inverse, inverse.applied_to(D50))
            }

            (None, Some(white)) => {
                if !white.iter().all(|value| value.is_finite())
                    || white[1] <= 0.0
                    || white[0] < 0.0
                    || white[2] < 0.0
                {
                    return Err(Error::InvalidAdaptation);
                }

                let scaled = white.map(|value| value / white[1]);
                let inverse = bradford_adaptation(D50, scaled).ok_or(Error::InvalidAdaptation)?;

                (inverse, scaled)
            }

            (None, None) => return Err(Error::MissingWhitePoint),
        };

        let native = unadapt * to_d50;
        let column = |at: usize| [native.0[0][at], native.0[1][at], native.0[2][at]];
        let primaries = Primaries {
            red: chromaticity_of(column(0)).ok_or(Error::ImplausiblePrimaries)?,
            green: chromaticity_of(column(1)).ok_or(Error::ImplausiblePrimaries)?,
            blue: chromaticity_of(column(2)).ok_or(Error::ImplausiblePrimaries)?,
            white: chromaticity_of(native_white).ok_or(Error::ImplausiblePrimaries)?,
        };

        if !primaries.are_plausible() || primaries.conversion_to(&Primaries::WORKING).is_none() {
            return Err(Error::ImplausiblePrimaries);
        }

        Ok(primaries)
    }

    pub fn described(&self) -> Result<Described, Error> {
        if !matches!(self.version.0, 2 | 4) {
            return Err(Error::UnsupportedVersion(self.version.0));
        }

        if let Class::Other(class) = self.class {
            return Err(Error::UnsupportedClass(class));
        }

        let Space::Rgb(rgb) = &self.space else {
            return Err(Error::UnsupportedSpace);
        };

        let primaries = self.primaries()?;
        let signal = signal_of(&rgb.curves)?;

        Ok(Described {
            primaries,
            signal,
            nits: Signal::Srgb.usual_nits(),
            brightest: None,
            target: None,
        })
    }
}

pub fn description(bytes: &[u8]) -> Option<String> {
    let contents = Contents::read(bytes.len() as u64, &mut |at, into: &mut [u8]| {
        let start = usize::try_from(at).map_err(|_| Error::TooShort)?;
        let end = start.checked_add(into.len()).ok_or(Error::TooShort)?;

        into.copy_from_slice(bytes.get(start..end).ok_or(Error::TooShort)?);
        Ok::<_, Error>(())
    })
    .ok()?;
    let entry = find_entry(&contents.entries, *b"desc")?;
    let start = entry.offset as usize;
    let size = entry.size as usize;

    if size > MOST_DESCRIPTION_TAG_BYTES {
        return None;
    }

    let tag = bytes.get(start..start.checked_add(size)?)?;

    match tag.get(..4)? {
        b"desc" => {
            let length = long(tag, 8)? as usize;
            let text = tag.get(12..12_usize.checked_add(length)?)?;
            let text = text.split(|byte| *byte == 0).next()?;

            Some(String::from_utf8_lossy(text).into_owned())
        }

        b"mluc" => localised(tag),

        _ => None,
    }
}

fn localised(tag: &[u8]) -> Option<String> {
    const RECORDS_AT: usize = 16;

    let count = long(tag, 8)? as usize;
    let size = long(tag, 12)? as usize;

    if size < 12 {
        return None;
    }

    let record = |at: usize| {
        tag.get(RECORDS_AT.checked_add(at.checked_mul(size)?)?..)?
            .get(..12)
    };
    let records = (0..count).map_while(record);
    let chosen = records
        .clone()
        .find(|record| record.starts_with(b"en"))
        .or_else(|| records.clone().next())?;

    let length = long(chosen, 4)? as usize;
    let offset = long(chosen, 8)? as usize;

    let text = tag.get(offset..offset.checked_add(length)?)?;
    let units = text
        .as_chunks()
        .0
        .iter()
        .map(|unit| u16::from_be_bytes(*unit))
        .take_while(|unit| *unit != 0);

    Some(
        char::decode_utf16(units)
            .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
    )
}

fn find_entry(entries: &[Entry], name: [u8; 4]) -> Option<Entry> {
    entries.iter().copied().find(|entry| entry.name == name)
}

fn checked_bounds(entry: Entry, length: u64) -> Result<(), Error> {
    let end = u64::from(entry.offset) + u64::from(entry.size);

    if end > length {
        return Err(Error::TagOutOfBounds(entry.name));
    }

    Ok(())
}

fn read_xyz<E>(
    entries: &[Entry],
    length: u64,
    name: [u8; 4],
    read_at: &mut impl FnMut(u64, &mut [u8]) -> Result<(), E>,
) -> Result<[f64; 3], ReadError<E>> {
    let entry = find_entry(entries, name).ok_or(ReadError::Profile(Error::MissingTag(name)))?;

    read_xyz_entry(entry, length, read_at)
}

fn read_xyz_entry<E>(
    entry: Entry,
    length: u64,
    read_at: &mut impl FnMut(u64, &mut [u8]) -> Result<(), E>,
) -> Result<[f64; 3], ReadError<E>> {
    checked_bounds(entry, length).map_err(ReadError::Profile)?;

    if (entry.size as usize) < XYZ_TAG_BYTES {
        return Err(ReadError::Profile(Error::BadTag(entry.name)));
    }

    let mut bytes = [0; XYZ_TAG_BYTES];

    read_at(u64::from(entry.offset), &mut bytes).map_err(ReadError::Io)?;

    colorant(&bytes).ok_or(ReadError::Profile(Error::BadTag(entry.name)))
}

fn read_chad_entry<E>(
    entry: Entry,
    length: u64,
    read_at: &mut impl FnMut(u64, &mut [u8]) -> Result<(), E>,
) -> Result<Matrix, ReadError<E>> {
    checked_bounds(entry, length).map_err(ReadError::Profile)?;

    if (entry.size as usize) < CHAD_TAG_BYTES {
        return Err(ReadError::Profile(Error::BadTag(entry.name)));
    }

    let mut bytes = [0; CHAD_TAG_BYTES];

    read_at(u64::from(entry.offset), &mut bytes).map_err(ReadError::Io)?;

    if &bytes[..4] != b"sf32" {
        return Err(ReadError::Profile(Error::BadTag(entry.name)));
    }

    let rows = [0, 1, 2]
        .map(|row| [0, 1, 2].map(|column| fixed(&bytes, 8 + (row * 3 + column) * 4).unwrap()));

    Ok(Matrix(rows))
}

fn read_curve<E>(
    entries: &[Entry],
    length: u64,
    name: [u8; 4],
    seen: &mut Vec<((u32, u32), Curve)>,
    read_at: &mut impl FnMut(u64, &mut [u8]) -> Result<(), E>,
) -> Result<Curve, ReadError<E>> {
    let entry = find_entry(entries, name).ok_or(ReadError::Profile(Error::MissingTag(name)))?;

    checked_bounds(entry, length).map_err(ReadError::Profile)?;

    if let Some((_, curve)) = seen
        .iter()
        .find(|(span, _)| *span == (entry.offset, entry.size))
    {
        return Ok(curve.clone());
    }

    let size = entry.size as usize;

    if size < 12 {
        return Err(ReadError::Profile(Error::BadTag(name)));
    }

    if size > MOST_CURVE_TAG_BYTES {
        return Err(ReadError::Profile(Error::TagTooLong(name)));
    }

    let mut bytes = vec![0; size];

    read_at(u64::from(entry.offset), &mut bytes).map_err(ReadError::Io)?;

    let curve = Curve::parsed(&bytes).ok_or(ReadError::Profile(Error::BadTag(name)))?;

    seen.push(((entry.offset, entry.size), curve.clone()));
    Ok(curve)
}

fn read_calibration<E>(
    entry: Entry,
    length: u64,
    read_at: &mut impl FnMut(u64, &mut [u8]) -> Result<(), E>,
) -> Result<Calibration, ReadError<E>> {
    checked_bounds(entry, length).map_err(ReadError::Profile)?;

    let size = entry.size as usize;

    if size > calibration::MOST_TAG_BYTES {
        return Err(ReadError::Profile(Error::TagTooLong(entry.name)));
    }

    let mut bytes = vec![0; size];

    read_at(u64::from(entry.offset), &mut bytes).map_err(ReadError::Io)?;

    Calibration::parsed(&bytes).ok_or(ReadError::Profile(Error::BadTag(entry.name)))
}

pub(crate) fn quick_transfer(curves: &[Curve; 3]) -> Option<Transfer> {
    if are_the_two_pieces_of_srgb(curves) {
        return Some(Transfer::Srgb);
    }

    if are_those_of_a_reference_display(curves) {
        return Some(Transfer::REFERENCE);
    }

    let exact = curves
        .iter()
        .map(Curve::exact_gamma)
        .collect::<Option<Vec<f64>>>();
    let gamma = match exact.as_deref() {
        Some(&[red, green, blue]) if red == green && green == blue => red,

        _ => nearest_gamma(curves)?,
    };

    curves
        .iter()
        .all(|curve| is_close_to(curve, |signal| signal.powf(gamma)))
        .then_some(Transfer::Gamma(gamma))
}

pub(crate) fn nearest_gamma(curves: &[Curve; 3]) -> Option<f64> {
    let fitted = curves.iter().map(fitted_gamma).sum::<Option<f64>>()?;

    Some(fitted / 3.0)
}

fn are_the_two_pieces_of_srgb(curves: &[Curve]) -> bool {
    curves
        .iter()
        .all(|curve| is_close_to(curve, |signal| Transfer::Srgb.decoded(signal)))
}

fn are_those_of_a_reference_display(curves: &[Curve; 3]) -> bool {
    curves
        .iter()
        .all(|curve| is_close_to(curve, |signal| Transfer::REFERENCE.decoded(signal)))
}

fn signal_of(curves: &[Curve; 3]) -> Result<Signal, Error> {
    if !curves.iter().all(Curve::is_valid) {
        return Err(Error::InvalidCurve);
    }

    if are_the_two_pieces_of_srgb(curves) {
        return Ok(Signal::Srgb);
    }

    if are_those_of_a_reference_display(curves) {
        return Ok(Signal::REFERENCE);
    }

    if curves
        .iter()
        .all(|curve| is_close_to(curve, |signal| signal))
    {
        return Ok(Signal::Linear);
    }

    if let [Some(r), Some(g), Some(b)] = curves.each_ref().map(Curve::exact_gamma)
        && r == g
        && g == b
    {
        return Ok(Signal::Gamma(r));
    }

    if let Some(gamma) = fitted_gamma(&curves[0])
        && curves
            .iter()
            .all(|curve| is_close_to(curve, |signal| signal.powf(gamma)))
    {
        return Ok(Signal::Gamma(gamma));
    }

    if let [Some(r), Some(g), Some(b)] = curves.each_ref().map(Curve::as_parametric) {
        let parametric = [r, g, b];

        if curves
            .iter()
            .zip(parametric)
            .all(|(curve, candidate)| is_close_to(curve, |signal| candidate.decoded(signal)))
        {
            return Ok(Signal::Parametric(parametric));
        }
    }

    let tables: [[u16; TABLE_POINTS]; 3] = array::from_fn(|channel| {
        array::from_fn(|step| {
            let signal = step as f64 / (TABLE_POINTS - 1) as f64;

            (curves[channel].light(signal) * f64::from(u16::MAX)).round() as u16
        })
    });

    if curves
        .iter()
        .zip(&tables)
        .all(|(curve, table)| is_close_to(curve, |signal| table_decoded(table, signal)))
    {
        return Ok(Signal::Table(tables));
    }

    Err(Error::CurveNotRepresentable)
}

fn is_close_to(curve: &Curve, candidate: impl Fn(f64) -> f64) -> bool {
    const CHECKED: usize = 256;

    let close_at = |signal: f64| {
        let real = curve.light(signal);
        let guess = candidate(signal);

        (real - guess).abs() <= HALF_A_STEP
            && (Transfer::Srgb.encoded(real) - Transfer::Srgb.encoded(guess)).abs() <= HALF_A_STEP
    };

    if !(0..=CHECKED).all(|step| close_at(step as f64 / CHECKED as f64)) {
        return false;
    }

    if let Curve::Table(values) = curve
        && values.len() <= 4096
    {
        let last = (values.len() - 1) as f64;

        return (0..values.len()).all(|step| close_at(step as f64 / last));
    }

    true
}

fn fitted_gamma(curve: &Curve) -> Option<f64> {
    const SAMPLES: usize = 32;

    let mut numer = 0.0;
    let mut denom = 0.0;

    for step in 1..SAMPLES {
        let signal = step as f64 / SAMPLES as f64;
        let light = curve.light(signal);

        if light > 0.0 && light < 1.0 {
            let logged_signal = signal.ln();

            numer += logged_signal * light.ln();
            denom += logged_signal * logged_signal;
        }
    }

    if !denom.is_normal() {
        return None;
    }

    let gamma = numer / denom;

    (gamma.is_finite() && gamma > 0.0).then_some(gamma)
}

fn chromaticity_of([x, y, z]: [f64; 3]) -> Option<Chromaticity> {
    const ROUNDING: f64 = 1e-3;

    let sum = x + y + z;

    if !sum.is_finite() || sum <= 0.0 || y <= 0.0 {
        return None;
    }

    let clamped = |value: f64| {
        if value < 0.0 && value >= -ROUNDING * sum {
            0.0
        } else {
            value
        }
    };
    let (x, z) = (clamped(x), clamped(z));

    let sum = x + y + z;

    Some(Chromaticity {
        x: x / sum,
        y: y / sum,
    })
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn fixed(bytes: &[u8], at: usize) -> Option<f64> {
    Some(f64::from(long(bytes, at)?.cast_signed()) / 65_536.0)
}

fn colorant(tag: &[u8]) -> Option<[f64; 3]> {
    (tag.get(..4)? == b"XYZ ").then_some(())?;

    Some([fixed(tag, 8)?, fixed(tag, 12)?, fixed(tag, 16)?])
}

fn tag_name(bytes: [u8; 4]) -> String {
    bytes
        .into_iter()
        .map(|byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                char::from(byte)
            } else {
                '?'
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{Class, D50, Error, Profile, ReadError, Space};
    use crate::{Described, Matrix, Primaries, Signal, Transfer, primaries::bradford_adaptation};

    const D65_XYZ: [f64; 3] = [0.950_455_9, 1.0, 1.089_057_8];
    pub(crate) const SRGB_D50: [[f64; 3]; 3] = [
        [0.436_07, 0.222_49, 0.013_92],
        [0.385_15, 0.716_87, 0.097_10],
        [0.143_07, 0.060_61, 0.714_10],
    ];
    pub(crate) const DISPLAY_P3_D50: [[f64; 3]; 3] = [
        [0.515_12, 0.241_20, -0.001_05],
        [0.291_98, 0.692_25, 0.041_89],
        [0.157_10, 0.066_57, 0.784_07],
    ];
    const ADOBE_RGB_D50: [[f64; 3]; 3] = [
        [0.609_74, 0.311_11, 0.019_47],
        [0.205_28, 0.625_67, 0.060_87],
        [0.149_19, 0.063_22, 0.744_57],
    ];

    fn fixed_bytes(value: f64) -> [u8; 4] {
        ((value * 65_536.0).round() as i32).to_be_bytes()
    }

    pub(crate) fn xyz_tag(values: [f64; 3]) -> Vec<u8> {
        [&b"XYZ \0\0\0\0"[..], &values.map(fixed_bytes).concat()].concat()
    }

    fn chad_tag(matrix: Matrix) -> Vec<u8> {
        let numbers: Vec<u8> = matrix
            .0
            .into_iter()
            .flatten()
            .flat_map(fixed_bytes)
            .collect();

        [&b"sf32\0\0\0\0"[..], &numbers].concat()
    }

    pub(crate) fn para_tag(kind: u16, values: &[f64]) -> Vec<u8> {
        let numbers: Vec<u8> = values.iter().copied().flat_map(fixed_bytes).collect();

        [&b"para\0\0\0\0"[..], &kind.to_be_bytes(), &[0, 0], &numbers].concat()
    }

    pub(crate) fn gamma_curv(gamma: f64) -> Vec<u8> {
        let encoded = ((gamma * 256.0).round() as u16).to_be_bytes();

        [&b"curv\0\0\0\0\0\0\0\x01"[..], &encoded].concat()
    }

    pub(crate) fn table_curv(count: usize, light: impl Fn(f64) -> f64) -> Vec<u8> {
        let values: Vec<u8> = (0..count)
            .flat_map(|step| {
                let signal = step as f64 / (count - 1) as f64;
                let value = (light(signal).clamp(0.0, 1.0) * 65_535.0).round() as u16;

                value.to_be_bytes()
            })
            .collect();

        [&b"curv\0\0\0\0"[..], &(count as u32).to_be_bytes(), &values].concat()
    }

    pub(crate) fn srgb_para() -> Vec<u8> {
        para_tag(3, &[2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.040_45])
    }

    pub(crate) fn build_profile(
        major: u8,
        class: &[u8; 4],
        space: &[u8; 4],
        pcs: &[u8; 4],
        tags: &[(&[u8; 4], Vec<u8>)],
    ) -> Vec<u8> {
        let mut header = vec![0; 128];

        header[8] = major;
        header[12..16].copy_from_slice(class);
        header[16..20].copy_from_slice(space);
        header[20..24].copy_from_slice(pcs);
        header[36..40].copy_from_slice(b"acsp");

        let mut table = (tags.len() as u32).to_be_bytes().to_vec();
        let mut data = Vec::new();
        let data_at = 128 + 4 + tags.len() * 12;

        for (name, value) in tags {
            table.extend(*name);
            table.extend(((data_at + data.len()) as u32).to_be_bytes());
            table.extend((value.len() as u32).to_be_bytes());
            data.extend(value);
        }

        let mut whole = [header, table, data].concat();

        let length = whole.len() as u32;

        whole[0..4].copy_from_slice(&length.to_be_bytes());
        whole
    }

    pub(crate) fn rgb_profile(
        major: u8,
        class: &[u8; 4],
        colorants: [[f64; 3]; 3],
        curves: [Vec<u8>; 3],
        with_chad: bool,
    ) -> Vec<u8> {
        let [red, green, blue] = colorants;
        let [r_trc, g_trc, b_trc] = curves;

        let mut tags = vec![
            (b"rXYZ", xyz_tag(red)),
            (b"gXYZ", xyz_tag(green)),
            (b"bXYZ", xyz_tag(blue)),
            (b"rTRC", r_trc),
            (b"gTRC", g_trc),
            (b"bTRC", b_trc),
        ];

        if with_chad {
            tags.push((b"wtpt", xyz_tag(D50)));
            tags.push((
                b"chad",
                chad_tag(bradford_adaptation(D65_XYZ, D50).unwrap()),
            ));
        } else {
            tags.push((b"wtpt", xyz_tag(D65_XYZ)));
        }

        build_profile(major, class, b"RGB ", b"XYZ ", &tags)
    }

    fn assert_primaries_near(found: Primaries, wanted: Primaries) {
        for (found, wanted) in [
            (found.red, wanted.red),
            (found.green, wanted.green),
            (found.blue, wanted.blue),
            (found.white, wanted.white),
        ] {
            assert!(
                (found.x - wanted.x).abs() < 5e-4 && (found.y - wanted.y).abs() < 5e-4,
                "{found:?} is not {wanted:?}"
            );
        }
    }

    #[test]
    fn srgb_display_p3_and_adobe_rgb_come_out_with_their_corners_and_d65() {
        let srgb_table = table_curv(1024, |signal| Transfer::Srgb.decoded(signal));

        for (major, with_chad, curve) in [
            (2, false, srgb_table.clone()),
            (4, true, srgb_para()),
            (2, true, srgb_table),
            (4, false, srgb_para()),
        ] {
            let bytes = rgb_profile(
                major,
                b"mntr",
                SRGB_D50,
                [curve.clone(), curve.clone(), curve],
                with_chad,
            );
            let described = Profile::from_bytes(&bytes).unwrap().described().unwrap();

            assert_primaries_near(described.primaries, Primaries::BT709);

            assert_eq!(described.signal, Signal::Srgb);
            assert_eq!(described.nits, Signal::Srgb.usual_nits());
            assert!(!described.is_written_like(&Described::SRGB));
        }

        for (major, class, with_chad) in [(2, b"mntr", false), (4, b"spac", true)] {
            let bytes = rgb_profile(
                major,
                class,
                DISPLAY_P3_D50,
                [srgb_para(), srgb_para(), srgb_para()],
                with_chad,
            );
            let described = Profile::from_bytes(&bytes).unwrap().described().unwrap();

            assert_primaries_near(described.primaries, Primaries::DISPLAY_P3);

            assert_eq!(described.signal, Signal::Srgb);
            assert_eq!(described.nits, Signal::Srgb.usual_nits());
        }

        let adobe_curve = gamma_curv(563.0 / 256.0);

        for (major, with_chad) in [(2, false), (4, true)] {
            let bytes = rgb_profile(
                major,
                b"spac",
                ADOBE_RGB_D50,
                [
                    adobe_curve.clone(),
                    adobe_curve.clone(),
                    adobe_curve.clone(),
                ],
                with_chad,
            );
            let described = Profile::from_bytes(&bytes).unwrap().described().unwrap();

            assert_primaries_near(described.primaries, Primaries::ADOBE_RGB);

            assert_eq!(described.signal, Signal::REFERENCE);
            assert_eq!(described.nits, Signal::Srgb.usual_nits());
        }

        let gamma_table = table_curv(256, |signal| signal.powf(2.2));
        let sampled_gamma = rgb_profile(
            2,
            b"mntr",
            SRGB_D50,
            [gamma_table.clone(), gamma_table.clone(), gamma_table],
            false,
        );
        let described = Profile::from_bytes(&sampled_gamma)
            .unwrap()
            .described()
            .unwrap();

        assert_eq!(described.signal, Signal::REFERENCE);
        assert!(described.is_written_like(&Described::SRGB));
    }

    #[test]
    fn every_kind_of_parametric_curve_is_decoded_truly() {
        type Expected = fn(f64) -> f64;

        let bt709 = para_tag(
            3,
            &[1.0 / 0.45, 1.0 / 1.099, 0.099 / 1.099, 1.0 / 4.5, 0.081],
        );
        let cases: [(u16, Vec<u8>, Expected); 5] = [
            (0, para_tag(0, &[2.6]), |x| x.powf(2.6)),
            (1, para_tag(1, &[2.2, 1.05, -0.05]), |x| {
                if x >= 0.05 / 1.05 {
                    (1.05 * x - 0.05).powf(2.2).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }),
            (2, para_tag(2, &[2.2, 0.95, 0.03, 0.02]), |x| {
                ((0.95 * x + 0.03).powf(2.2) + 0.02).clamp(0.0, 1.0)
            }),
            (3, bt709, |x| {
                if x >= 0.081 {
                    ((x + 0.099) / 1.099).powf(1.0 / 0.45).clamp(0.0, 1.0)
                } else {
                    x / 4.5
                }
            }),
            (
                4,
                para_tag(4, &[2.4, 0.94, 0.05, 0.1, 0.08, 0.02, 0.01]),
                |x| {
                    let light = if x >= 0.08 {
                        (0.94 * x + 0.05).powf(2.4) + 0.02
                    } else {
                        0.1 * x + 0.01
                    };
                    light.clamp(0.0, 1.0)
                },
            ),
        ];

        for (kind, curve, expected) in cases {
            for (major, with_chad) in [(2, false), (4, true)] {
                let bytes = rgb_profile(
                    major,
                    b"mntr",
                    SRGB_D50,
                    [curve.clone(), curve.clone(), curve.clone()],
                    with_chad,
                );
                let described = Profile::from_bytes(&bytes).unwrap().described().unwrap();

                if kind == 0 {
                    assert!(
                        matches!(described.signal, Signal::Gamma(gamma) if (gamma - 2.6).abs() < 1e-4),
                        "kind 0: {:?}",
                        described.signal
                    );
                } else {
                    assert!(
                        matches!(described.signal, Signal::Parametric(_)),
                        "kind {kind}: {:?}",
                        described.signal
                    );
                }

                for step in 0..=255 {
                    let signal = f64::from(step) / 255.0;
                    let found = described.signal.decoded([signal; 3])[0];
                    let wanted = expected(signal);

                    assert!(
                        (found - wanted).abs() < 1e-3,
                        "kind {kind} v{major} at {signal}: {found} is not {wanted}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_sampled_curve_that_is_no_gamma_and_differing_channels_are_kept_truly() {
        let scurve = |x: f64| 3.0 * x * x - 2.0 * x * x * x;
        let shoulder = |x: f64| x.powf(2.2) * (1.0 - 0.2 * x) + 0.2 * x;

        let curves = [
            table_curv(256, scurve),
            table_curv(256, shoulder),
            gamma_curv(2.4),
        ];
        let bytes = rgb_profile(4, b"mntr", DISPLAY_P3_D50, curves, true);
        let described = Profile::from_bytes(&bytes).unwrap().described().unwrap();

        assert!(matches!(described.signal, Signal::Table(_)));

        for step in 0..=255 {
            let signal = f64::from(step) / 255.0;
            let [r, g, b] = described.signal.decoded([signal; 3]);

            for (found, wanted) in [
                (r, scurve(signal)),
                (g, shoulder(signal)),
                (b, signal.powf(2.4)),
            ] {
                assert!(
                    (found - wanted).abs() <= 0.5 / 255.0,
                    "{signal}: {found} is not {wanted}"
                );
            }
        }

        let step = table_curv(64, |x| if x < 0.5 { 0.0 } else { 1.0 });
        let unrepresentable = rgb_profile(
            4,
            b"mntr",
            SRGB_D50,
            [step.clone(), step.clone(), step],
            true,
        );

        assert_eq!(
            Profile::from_bytes(&unrepresentable).unwrap().described(),
            Err(Error::CurveNotRepresentable)
        );
    }

    #[test]
    fn table_only_profiles_are_refused_and_profiles_with_both_skip_the_table() {
        let table_only = build_profile(
            4,
            b"mntr",
            b"RGB ",
            b"XYZ ",
            &[(b"wtpt", xyz_tag(D50)), (b"A2B0", vec![0; 64])],
        );

        assert_eq!(
            Profile::from_bytes(&table_only),
            Err(Error::MissingTag(*b"rXYZ"))
        );

        let a2b_payload = vec![0xaa; 65_536];
        let both = build_profile(
            4,
            b"mntr",
            b"RGB ",
            b"XYZ ",
            &[
                (b"rXYZ", xyz_tag(SRGB_D50[0])),
                (b"gXYZ", xyz_tag(SRGB_D50[1])),
                (b"bXYZ", xyz_tag(SRGB_D50[2])),
                (b"rTRC", srgb_para()),
                (b"gTRC", srgb_para()),
                (b"bTRC", srgb_para()),
                (b"wtpt", xyz_tag(D50)),
                (
                    b"chad",
                    chad_tag(bradford_adaptation(D65_XYZ, D50).unwrap()),
                ),
                (b"A2B0", a2b_payload),
            ],
        );

        let mut bytes_read = 0usize;

        let profile = Profile::read_from(both.len() as u64, |at, into| -> Result<(), ()> {
            bytes_read += into.len();

            let start = at as usize;

            into.copy_from_slice(&both[start..start + into.len()]);
            Ok(())
        })
        .unwrap();

        assert!(bytes_read < 1024, "read {bytes_read} bytes");
        assert_eq!(profile.described().unwrap().signal, Signal::Srgb);
    }

    #[test]
    fn unsupported_versions_classes_and_spaces_give_specific_errors() {
        let v3 = rgb_profile(
            3,
            b"mntr",
            SRGB_D50,
            [srgb_para(), srgb_para(), srgb_para()],
            true,
        );

        assert_eq!(
            Profile::from_bytes(&v3).unwrap().described(),
            Err(Error::UnsupportedVersion(3))
        );

        let printer = rgb_profile(
            4,
            b"prtr",
            SRGB_D50,
            [srgb_para(), srgb_para(), srgb_para()],
            true,
        );

        assert_eq!(
            Profile::from_bytes(&printer).unwrap().described(),
            Err(Error::UnsupportedClass(*b"prtr"))
        );

        let cmyk = build_profile(4, b"mntr", b"CMYK", b"XYZ ", &[]);

        assert_eq!(Profile::from_bytes(&cmyk), Err(Error::UnsupportedSpace));

        let grey = build_profile(4, b"mntr", b"GRAY", b"XYZ ", &[(b"kTRC", srgb_para())]);
        let parsed = Profile::from_bytes(&grey).unwrap();

        assert!(matches!(parsed.space, Space::Grey(_)));
        assert_eq!(parsed.class, Class::Display);
        assert_eq!(parsed.described(), Err(Error::UnsupportedSpace));

        let mut io_fail = |_: u64, _: &mut [u8]| Err("disk error");

        assert_eq!(
            Profile::read_from(256, &mut io_fail),
            Err(ReadError::Io("disk error"))
        );
    }

    fn described_by(value: Vec<u8>) -> Option<String> {
        let profile = build_profile(4, b"mntr", b"RGB ", b"XYZ ", &[(b"desc", value)]);

        super::description(&profile)
    }

    fn mluc(records: &[(&str, &str)]) -> Vec<u8> {
        let mut tag = b"mluc\0\0\0\0".to_vec();
        let mut texts = Vec::new();
        let texts_at = 16 + records.len() * 12;

        tag.extend((records.len() as u32).to_be_bytes());
        tag.extend(12_u32.to_be_bytes());

        for (language, text) in records {
            let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();

            tag.extend(language.as_bytes());
            tag.extend(b"XX");
            tag.extend((units.len() as u32).to_be_bytes());
            tag.extend(((texts_at + texts.len()) as u32).to_be_bytes());
            texts.extend(units);
        }

        [tag, texts].concat()
    }

    #[test]
    fn a_profile_says_what_it_is_called_in_either_version() {
        let old = [&b"desc\0\0\0\0\0\0\0\x07panel\0\0"[..], &[0; 78]].concat();

        assert_eq!(described_by(old).as_deref(), Some("panel"));
        assert_eq!(
            described_by(mluc(&[("de", "Tafel"), ("en", "Panel")])).as_deref(),
            Some("Panel")
        );
        assert_eq!(
            described_by(mluc(&[("de", "Tafel")])).as_deref(),
            Some("Tafel")
        );
    }

    #[test]
    fn a_name_that_is_no_name_is_none() {
        let cut = mluc(&[("en", "Panel")])[..20].to_vec();
        let outside = [&b"desc\0\0\0\0"[..], &u32::MAX.to_be_bytes()].concat();

        for tag in [cut, outside, mluc(&[]), b"text".to_vec()] {
            assert_eq!(described_by(tag), None);
        }

        assert_eq!(super::description(b"no profile"), None);
    }

    #[test]
    fn no_byte_of_a_profile_can_make_the_reading_of_it_panic() {
        let parametric = rgb_profile(
            4,
            b"mntr",
            DISPLAY_P3_D50,
            [
                para_tag(4, &[2.4, 0.94, 0.05, 0.1, 0.08, 0.02, 0.01]),
                srgb_para(),
                gamma_curv(2.2),
            ],
            true,
        );
        let sampled = rgb_profile(
            2,
            b"spac",
            SRGB_D50,
            [
                table_curv(8, |x| 3.0 * x * x - 2.0 * x * x * x),
                table_curv(8, |x| x.powf(2.2)),
                table_curv(8, |x| x),
            ],
            false,
        );

        for whole in [&parametric, &sampled] {
            for length in 0..whole.len() {
                let _ = Profile::from_bytes(&whole[..length]);
            }

            for at in 0..whole.len() {
                for value in 0..=u8::MAX {
                    let mut damaged = whole.clone();

                    damaged[at] = value;

                    if let Ok(profile) = Profile::from_bytes(&damaged)
                        && let Ok(described) = profile.described()
                    {
                        let _ = described.into_light();
                        let _ = described.signal.decoded([0.0, 0.5, 1.0]);
                    }
                }
            }
        }
    }
}
