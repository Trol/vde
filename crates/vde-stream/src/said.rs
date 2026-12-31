use vde_core::Size;

use crate::{
    damage::{BYTES_OF_AN_AREA, MOST_AREAS},
    look::{Colours, Corners, Curve, Look, Matrix, Offer, Pixel, Range},
    pod::{Field, How, Pod},
};

pub const CORE: u32 = 0;
pub const CLIENT: u32 = 1;
pub const NODE: u32 = 2;
pub const OUTPUT: i32 = 1;
pub const OUR_PORT: i32 = 0;
pub const NOWHERE: u32 = u32::MAX;

pub const ENUM_FORMAT: u32 = 3;
pub const FORMAT: u32 = 4;
pub const BUFFERS: u32 = 5;
pub const META: u32 = 6;
pub const EXCHANGE: u32 = 7;

pub const MEMORY_FILE: u32 = 2;
pub const DMA_BUF: u32 = 3;

pub const HEADER: u32 = 1;
pub const DAMAGE: u32 = 3;
pub const BUSY: u32 = 7;

const FORMAT_OBJECT: u32 = 0x40003;
const BUFFERS_OBJECT: u32 = 0x40004;
const META_OBJECT: u32 = 0x40005;
const EXCHANGE_OBJECT: u32 = 0x40006;

const PIXEL: u32 = 0x20001;
const MODIFIER: u32 = 0x20002;
const SIZE: u32 = 0x20003;
const LONGEST_PACE: u32 = 0x20005;
const CHROMA_SITE: u32 = 0x2000b;
const RANGE: u32 = 0x2000c;
const MATRIX: u32 = 0x2000d;
const CURVE: u32 = 0x2000e;
const CORNERS: u32 = 0x2000f;

const MANDATORY: u32 = 8;
const LEFT_OPEN: u32 = 16;

pub mod calls {
    pub const HELLO: u8 = 1;
    pub const SYNC: u8 = 2;
    pub const PONG: u8 = 3;
    pub const GET_REGISTRY: u8 = 5;
    pub const BIND: u8 = 1;
    pub const SUBSCRIBE_PARAMS: u8 = 1;
    pub const SET_PARAM: u8 = 3;
    pub const SET_PROPERTY: u8 = 1;
    pub const CREATE: u8 = 6;
    pub const UPDATE_OURSELVES: u8 = 2;
    pub const UPDATE: u8 = 2;
    pub const UPDATE_A_PORT: u8 = 3;
    pub const ACTIVATE: u8 = 4;
    pub const BUFFERS: u8 = 6;
}

pub mod events {
    pub const DONE: u8 = 1;
    pub const PING: u8 = 2;
    pub const ERROR: u8 = 3;
    pub const REMOVED: u8 = 4;
    pub const MEMORY: u8 = 6;
    pub const MEMORY_GONE: u8 = 7;
    pub const NAMED: u8 = 8;
    pub const TRANSPORT: u8 = 0;
    pub const EXCHANGE: u8 = 2;
    pub const COMMAND: u8 = 4;
    pub const PORT_PARAM: u8 = 7;
    pub const PORT_BUFFERS: u8 = 8;
    pub const PORT_EXCHANGE: u8 = 9;
    pub const TARGET: u8 = 10;
    pub const PEER: u8 = 11;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreed {
    pub pixel: Pixel,
    pub colours: Colours,
    pub modifiers: Vec<u64>,
    pub is_open: bool,
    pub size: Size,
    pub at_most_a_second: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settled {
    pub pixel: Pixel,
    pub colours: Colours,
    pub modifier: u64,
}

impl Agreed {
    pub fn of(format: &Pod) -> Option<Self> {
        let modifier = format.field(MODIFIER);
        let Pod::Rectangle(width, height) = format.field(SIZE)?.pod.values().first()? else {
            return None;
        };
        let pace = format
            .field(LONGEST_PACE)
            .and_then(|field| field.pod.values().first());

        Some(Self {
            pixel: Pixel::of(id_of(format, PIXEL).flatten()?)?,
            colours: colours_of(format)?,
            is_open: modifier.is_some_and(|field| field.flags & LEFT_OPEN != 0),
            modifiers: modifier
                .into_iter()
                .flat_map(|field| field.pod.values())
                .filter_map(|modifier| match modifier {
                    Pod::Long(modifier) => Some(modifier.cast_unsigned()),
                    _ => None,
                })
                .collect(),
            size: Size {
                width: i32::try_from(*width).ok()?,
                height: i32::try_from(*height).ok()?,
            },
            at_most_a_second: match pace {
                Some(Pod::Fraction(count, seconds)) if *count > 0 && *seconds > 0 => {
                    Some(count.div_ceil(*seconds))
                }

                _ => None,
            },
        })
    }
}

fn id_of(format: &Pod, key: u32) -> Option<Option<u32>> {
    match format.field(key) {
        None => Some(None),

        Some(field) => match field.pod.values().first() {
            Some(Pod::Id(id)) => Some(Some(*id)),
            _ => None,
        },
    }
}

fn colours_of(format: &Pod) -> Option<Colours> {
    let told = [CORNERS, CURVE, MATRIX, RANGE].map(|key| id_of(format, key));

    match told {
        [Some(None), Some(None), Some(None), Some(None)] => Some(Colours::SRGB),

        [
            Some(Some(corners)),
            Some(Some(curve)),
            Some(Some(matrix)),
            Some(Some(range)),
        ] => Some(Colours {
            corners: Corners::of(corners)?,
            curve: Curve::of(curve)?,
            matrix: Matrix::of(matrix)?,
            range: Range::of(range)?,
        }),

        _ => None,
    }
}

pub fn formats(offer: &Offer, settled: Option<Settled>) -> Vec<Pod> {
    let modifiers = |modifiers: &[u64], flags| {
        let first = modifiers.first().into_iter();
        let modifiers = first
            .chain(modifiers)
            .map(|modifier| Pod::Long(modifier.cast_signed()));

        Field {
            key: MODIFIER,
            flags,
            pod: Pod::Choice(How::Any, modifiers.collect()),
        }
    };
    let of_a_look = |look: &Look| {
        let fixed = settled
            .filter(|settled| (settled.pixel, settled.colours) == (look.pixel, look.colours))
            .map(|settled| Field {
                key: MODIFIER,
                flags: MANDATORY,
                pod: Pod::Long(settled.modifier.cast_signed()),
            });
        let open =
            (!look.modifiers.is_empty()).then(|| modifiers(&look.modifiers, MANDATORY | LEFT_OPEN));
        let in_memory = look.is_in_memory.then_some(None);

        fixed
            .map(Some)
            .into_iter()
            .chain(open.map(Some))
            .chain(in_memory)
            .map(|modifier| format(offer, look, modifier))
            .collect::<Vec<_>>()
    };

    offer.looks.iter().flat_map(of_a_look).collect()
}

struct Named {
    curve_and_corners: bool,
    matrix_and_range: bool,
}

impl Named {
    fn for_a(look: &Look) -> Self {
        Self {
            curve_and_corners: !matches!(look.colours, Colours::SRGB | Colours::FILM),
            matrix_and_range: look.pixel.is_in_yuv(),
        }
    }
}

fn format(offer: &Offer, look: &Look, modifier: Option<Field>) -> Pod {
    const MEDIUM: u32 = 1;
    const KIND: u32 = 2;
    const PACE: u32 = 0x20004;

    const VIDEO: u32 = 2;
    const RAW: u32 = 1;
    const AT_THE_LEFT: u32 = 2;

    let size = look.pixel.fits(offer.size);
    let (width, height) = (size.width.unsigned_abs(), size.height.unsigned_abs());
    let paces = [offer.at_most_a_second, 1, offer.at_most_a_second]
        .map(|count| Pod::Fraction(count.max(1), 1));
    let before = [
        Field::new(MEDIUM, Pod::Id(VIDEO)),
        Field::new(KIND, Pod::Id(RAW)),
        Field::new(PIXEL, Pod::Id(look.pixel.number())),
    ];
    let named = Named::for_a(look);
    let flags = |is_needed| if is_needed { MANDATORY } else { 0 };
    let Colours {
        corners,
        curve,
        matrix,
        range,
    } = look.colours;

    let after = [
        Field::new(SIZE, Pod::Rectangle(width, height)),
        Field::new(PACE, Pod::Fraction(0, 1)),
        Field::new(LONGEST_PACE, Pod::Choice(How::Range, paces.to_vec())),
    ];
    let site = look
        .pixel
        .is_in_yuv()
        .then(|| Field::new(CHROMA_SITE, Pod::Id(AT_THE_LEFT)));
    let colours = [
        (RANGE, named.matrix_and_range, range.number()),
        (MATRIX, named.matrix_and_range, matrix.number()),
        (CURVE, named.curve_and_corners, curve.number()),
        (CORNERS, named.curve_and_corners, corners.number()),
    ]
    .map(|(key, is_needed, id)| Field {
        key,
        flags: flags(is_needed),
        pod: Pod::Id(id),
    });

    Pod::Object {
        kind: FORMAT_OBJECT,
        id: ENUM_FORMAT,
        fields: before
            .into_iter()
            .chain(modifier)
            .chain(after)
            .chain(site)
            .chain(colours)
            .collect(),
    }
}

pub fn buffers(is_shared_by_the_gpu: bool, size: Size, pixel: Pixel) -> Pod {
    const COUNT: u32 = 1;
    const BLOCKS: u32 = 2;
    const LENGTH: u32 = 3;
    const STRIDE: u32 = 4;
    const MEMORY: u32 = 6;

    let mut fields = vec![
        Field::new(
            COUNT,
            Pod::Choice(How::Range, [4, 2, 8].map(Pod::Int).to_vec()),
        ),
        Field::new(BLOCKS, Pod::Int(pixel.planes().into())),
    ];

    if !is_shared_by_the_gpu && let Some(bytes) = pixel.bytes() {
        let stride = size.width.saturating_mul(bytes.into());

        fields.push(Field::new(
            LENGTH,
            Pod::Int(stride.saturating_mul(size.height)),
        ));
        fields.push(Field::new(STRIDE, Pod::Int(stride)));
    }

    let kind = if is_shared_by_the_gpu {
        DMA_BUF
    } else {
        MEMORY_FILE
    };

    fields.push(Field::new(
        MEMORY,
        Pod::Choice(How::Flags, vec![Pod::Int(1 << kind)]),
    ));

    Pod::Object {
        kind: BUFFERS_OBJECT,
        id: BUFFERS,
        fields,
    }
}

pub fn told_beside() -> [Pod; 3] {
    let room_for = |areas: usize| Pod::Int((areas * BYTES_OF_AN_AREA) as i32);
    let damaged = Pod::Choice(
        How::Range,
        [MOST_AREAS, 1, MOST_AREAS].map(room_for).to_vec(),
    );

    [
        (HEADER, Pod::Int(32)),
        (BUSY, Pod::Int(8)),
        (DAMAGE, damaged),
    ]
    .map(|(kind, length)| Pod::Object {
        kind: META_OBJECT,
        id: META,
        fields: vec![Field::new(1, Pod::Id(kind)), Field::new(2, length)],
    })
}

pub fn exchanges() -> Pod {
    const OF_BUFFERS: u32 = 1;

    Pod::Object {
        kind: EXCHANGE_OBJECT,
        id: EXCHANGE,
        fields: vec![
            Field::new(1, Pod::Id(OF_BUFFERS)),
            Field::new(2, Pod::Int(8)),
        ],
    }
}

#[cfg(test)]
mod tests;
