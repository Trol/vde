use vde_core::Size;

use crate::{
    pod::{Field, How, Pod},
    source::Offer,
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
pub const BUSY: u32 = 7;

const FORMAT_OBJECT: u32 = 0x40003;
const BUFFERS_OBJECT: u32 = 0x40004;
const META_OBJECT: u32 = 0x40005;
const EXCHANGE_OBJECT: u32 = 0x40006;

const MODIFIER: u32 = 0x20002;
const SIZE: u32 = 0x20003;
const LONGEST_PACE: u32 = 0x20005;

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
    pub modifiers: Vec<u64>,
    pub is_open: bool,
    pub size: Size,
    pub at_most_a_second: Option<u32>,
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

pub fn formats(offer: &Offer, settled: Option<u64>) -> Vec<Pod> {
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
    let fixed = settled.map(|modifier| Field {
        key: MODIFIER,
        flags: MANDATORY,
        pod: Pod::Long(modifier.cast_signed()),
    });
    let open =
        (!offer.modifiers.is_empty()).then(|| modifiers(&offer.modifiers, MANDATORY | LEFT_OPEN));

    fixed
        .map(Some)
        .into_iter()
        .chain(open.map(Some))
        .chain([None])
        .map(|modifier| format(offer, modifier))
        .collect()
}

fn format(offer: &Offer, modifier: Option<Field>) -> Pod {
    const MEDIUM: u32 = 1;
    const KIND: u32 = 2;
    const COLOURS: u32 = 0x20001;
    const PACE: u32 = 0x20004;

    const VIDEO: u32 = 2;
    const RAW: u32 = 1;
    const BGRX: u32 = 8;

    let (width, height) = (
        offer.size.width.unsigned_abs(),
        offer.size.height.unsigned_abs(),
    );
    let paces = [offer.at_most_a_second, 1, offer.at_most_a_second]
        .map(|count| Pod::Fraction(count.max(1), 1));
    let before = [
        Field::new(MEDIUM, Pod::Id(VIDEO)),
        Field::new(KIND, Pod::Id(RAW)),
        Field::new(COLOURS, Pod::Id(BGRX)),
    ];

    let after = [
        Field::new(SIZE, Pod::Rectangle(width, height)),
        Field::new(PACE, Pod::Fraction(0, 1)),
        Field::new(LONGEST_PACE, Pod::Choice(How::Range, paces.to_vec())),
    ];

    Pod::Object {
        kind: FORMAT_OBJECT,
        id: ENUM_FORMAT,
        fields: before.into_iter().chain(modifier).chain(after).collect(),
    }
}

pub fn buffers(is_shared_by_the_gpu: bool, size: Size) -> Pod {
    const COUNT: u32 = 1;
    const BLOCKS: u32 = 2;
    const LENGTH: u32 = 3;
    const STRIDE: u32 = 4;
    const MEMORY: u32 = 6;

    let stride = size.width * 4;
    let mut fields = vec![
        Field::new(
            COUNT,
            Pod::Choice(How::Range, [4, 2, 8].map(Pod::Int).to_vec()),
        ),
        Field::new(BLOCKS, Pod::Int(1)),
    ];

    if !is_shared_by_the_gpu {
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

pub fn told_beside() -> [Pod; 2] {
    [(HEADER, 32), (BUSY, 8)].map(|(kind, length)| Pod::Object {
        kind: META_OBJECT,
        id: META,
        fields: vec![
            Field::new(1, Pod::Id(kind)),
            Field::new(2, Pod::Int(length)),
        ],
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
mod tests {
    use vde_core::Size;

    use super::{Agreed, buffers, formats};
    use crate::source::Offer;

    const SIZE: Size = Size {
        width: 1920,
        height: 1080,
    };

    #[test]
    fn formats_are_offered_from_the_quickest_to_the_one_all_can_read() {
        let offer = Offer {
            size: SIZE,
            modifiers: vec![9, 0],
            at_most_a_second: 144,
        };
        let told: Vec<_> = formats(&offer, None)
            .iter()
            .chain(&formats(&offer, Some(9)))
            .map(|format| Agreed::of(format).unwrap())
            .map(|agreed| (agreed.modifiers, agreed.is_open))
            .collect();

        assert_eq!(
            told,
            [
                (vec![9, 0], true),
                (vec![], false),
                (vec![9], false),
                (vec![9, 0], true),
                (vec![], false),
            ]
        );
    }

    #[test]
    fn what_was_agreed_on_is_read_from_a_format() {
        let offer = Offer {
            size: SIZE,
            modifiers: Vec::new(),
            at_most_a_second: 60,
        };
        let agreed = Agreed::of(&formats(&offer, None)[0]).unwrap();

        assert_eq!(agreed.size, SIZE);
        assert_eq!(agreed.at_most_a_second, Some(60));
        assert_eq!(Agreed::of(&buffers(true, SIZE)), None);
    }
}
