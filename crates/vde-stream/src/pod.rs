const DEEPEST: u32 = 16;
const HEAD: usize = 8;

const NONE: u32 = 1;
const BOOL: u32 = 2;
const ID: u32 = 3;
const INT: u32 = 4;
const LONG: u32 = 5;
const STRING: u32 = 8;
const RECTANGLE: u32 = 10;
const FRACTION: u32 = 11;
const STRUCT: u32 = 14;
const OBJECT: u32 = 15;
const FD: u32 = 18;
const CHOICE: u32 = 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum How {
    One = 0,
    Range = 1,
    Step = 2,
    Any = 3,
    Flags = 4,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: u32,
    pub flags: u32,
    pub pod: Pod,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pod {
    None,
    Bool(bool),
    Id(u32),
    Int(i32),
    Long(i64),
    Text(String),
    Rectangle(u32, u32),
    Fraction(u32, u32),
    Fd(i64),
    Struct(Vec<Self>),
    Object {
        kind: u32,
        id: u32,
        fields: Vec<Field>,
    },
    Choice(How, Vec<Self>),
    Other(u32, Vec<u8>),
}

pub struct Reader(std::vec::IntoIter<Pod>);

impl How {
    const fn of(number: u32) -> Option<Self> {
        match number {
            0 => Some(Self::One),
            1 => Some(Self::Range),
            2 => Some(Self::Step),
            3 => Some(Self::Any),
            4 => Some(Self::Flags),
            _ => None,
        }
    }
}

impl Field {
    pub const fn new(key: u32, pod: Pod) -> Self {
        Self { key, flags: 0, pod }
    }
}

impl Pod {
    pub fn text(text: &str) -> Self {
        Self::Text(text.to_owned())
    }

    pub fn dictionary(items: &[(&str, &str)]) -> Vec<Self> {
        let count = [Self::Int(items.len() as i32)];
        let items = items
            .iter()
            .flat_map(|(key, value)| [Self::text(key), Self::text(value)]);

        count.into_iter().chain(items).collect()
    }

    pub fn write(&self, to: &mut Vec<u8>) {
        let at = to.len();

        to.extend(0_u32.to_ne_bytes());
        to.extend(self.kind().to_ne_bytes());
        self.write_the_body(to);

        let length = (to.len() - at - HEAD) as u32;

        to[at..at + 4].copy_from_slice(&length.to_ne_bytes());
        to.resize(to.len().next_multiple_of(HEAD), 0);
    }

    pub fn read(from: &[u8]) -> Option<Self> {
        Some(taken(from, 0)?.0)
    }

    pub fn into_reader(self) -> Option<Reader> {
        match self {
            Self::Struct(parts) => Some(Reader(parts.into_iter())),
            _ => None,
        }
    }

    pub fn field(&self, key: u32) -> Option<&Field> {
        match self {
            Self::Object { fields, .. } => fields.iter().find(|field| field.key == key),
            _ => None,
        }
    }

    pub fn values(&self) -> &[Self] {
        match self {
            Self::Choice(How::One, values) => values.get(..1).unwrap_or_default(),
            Self::Choice(How::Any, values) if values.len() > 1 => &values[1..],
            Self::Choice(_, values) => values,
            one => std::slice::from_ref(one),
        }
    }

    const fn kind(&self) -> u32 {
        match self {
            Self::None => NONE,
            Self::Bool(_) => BOOL,
            Self::Id(_) => ID,
            Self::Int(_) => INT,
            Self::Long(_) => LONG,
            Self::Text(_) => STRING,
            Self::Rectangle(..) => RECTANGLE,
            Self::Fraction(..) => FRACTION,
            Self::Fd(_) => FD,
            Self::Struct(_) => STRUCT,
            Self::Object { .. } => OBJECT,
            Self::Choice(..) => CHOICE,
            Self::Other(kind, _) => *kind,
        }
    }

    fn write_the_body(&self, to: &mut Vec<u8>) {
        match self {
            Self::None => {}
            Self::Bool(is_so) => to.extend(i32::from(*is_so).to_ne_bytes()),
            Self::Id(id) => to.extend(id.to_ne_bytes()),
            Self::Int(number) => to.extend(number.to_ne_bytes()),
            Self::Long(number) | Self::Fd(number) => to.extend(number.to_ne_bytes()),

            Self::Text(text) => {
                to.extend(text.bytes().filter(|byte| *byte != 0));
                to.push(0);
            }

            Self::Rectangle(first, second) | Self::Fraction(first, second) => {
                to.extend(first.to_ne_bytes());
                to.extend(second.to_ne_bytes());
            }

            Self::Struct(parts) => {
                for part in parts {
                    part.write(to);
                }
            }

            Self::Object { kind, id, fields } => {
                to.extend(kind.to_ne_bytes());
                to.extend(id.to_ne_bytes());

                for field in fields {
                    to.extend(field.key.to_ne_bytes());
                    to.extend(field.flags.to_ne_bytes());
                    field.pod.write(to);
                }
            }

            Self::Choice(how, values) => {
                let mut bodies = Vec::new();

                for value in values {
                    value.write_the_body(&mut bodies);
                }

                let first = values.first().unwrap_or(&Self::None);

                to.extend((*how as u32).to_ne_bytes());
                to.extend(0_u32.to_ne_bytes());
                to.extend(((bodies.len() / values.len().max(1)) as u32).to_ne_bytes());
                to.extend(first.kind().to_ne_bytes());
                to.extend(bodies);
            }

            Self::Other(_, body) => to.extend(body),
        }
    }
}

impl Reader {
    pub fn pod(&mut self) -> Option<Pod> {
        self.0.next()
    }

    pub fn number(&mut self) -> Option<u32> {
        match self.0.next()? {
            Pod::Int(number) => Some(number.cast_unsigned()),
            Pod::Id(id) => Some(id),
            _ => None,
        }
    }

    pub fn text(&mut self) -> Option<String> {
        match self.0.next()? {
            Pod::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn fd(&mut self) -> Option<usize> {
        match self.0.next()? {
            Pod::Fd(at) => usize::try_from(at).ok(),
            _ => None,
        }
    }

    pub fn dictionary(&mut self) -> Option<Vec<(String, String)>> {
        let mut parts = self.0.next()?.into_reader()?;

        let count = parts.number()?;

        (0..count).map(|_| parts.text().zip(parts.text())).collect()
    }
}

fn word(from: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(*from.get(at..)?.first_chunk()?))
}

fn long(from: &[u8]) -> Option<i64> {
    Some(i64::from_ne_bytes(*from.first_chunk()?))
}

fn taken(from: &[u8], depth: u32) -> Option<(Pod, &[u8])> {
    let length = word(from, 0)? as usize;
    let kind = word(from, 4)?;
    let body = from.get(HEAD..)?.get(..length)?;
    let rest = from
        .get(HEAD + length.next_multiple_of(HEAD)..)
        .unwrap_or_default();

    Some((understood(kind, body, depth)?, rest))
}

fn understood(kind: u32, body: &[u8], depth: u32) -> Option<Pod> {
    if depth > DEEPEST {
        return None;
    }

    Some(match kind {
        NONE => Pod::None,
        BOOL => Pod::Bool(word(body, 0)? != 0),
        ID => Pod::Id(word(body, 0)?),
        INT => Pod::Int(word(body, 0)?.cast_signed()),
        LONG => Pod::Long(long(body)?),
        FD => Pod::Fd(long(body)?),
        RECTANGLE => Pod::Rectangle(word(body, 0)?, word(body, 4)?),
        FRACTION => Pod::Fraction(word(body, 0)?, word(body, 4)?),

        STRING => {
            let text = body.split(|byte| *byte == 0).next().unwrap_or_default();

            Pod::Text(String::from_utf8_lossy(text).into_owned())
        }

        STRUCT => {
            let (mut parts, mut left) = (Vec::new(), body);

            while !left.is_empty() {
                let (part, rest) = taken(left, depth + 1)?;

                parts.push(part);
                left = rest;
            }

            Pod::Struct(parts)
        }

        OBJECT => {
            let (kind, id) = (word(body, 0)?, word(body, 4)?);
            let (mut fields, mut left) = (Vec::new(), &body[HEAD..]);

            while !left.is_empty() {
                let (key, flags) = (word(left, 0)?, word(left, 4)?);
                let (pod, rest) = taken(&left[HEAD..], depth + 1)?;

                fields.push(Field { key, flags, pod });
                left = rest;
            }

            Pod::Object { kind, id, fields }
        }

        CHOICE => {
            let how = How::of(word(body, 0)?)?;
            let (length, kind) = (word(body, 8)? as usize, word(body, 12)?);

            let values = match length {
                0 => Vec::new(),
                _ => body[16..]
                    .chunks_exact(length)
                    .map(|value| understood(kind, value, depth + 1))
                    .collect::<Option<_>>()?,
            };

            Pod::Choice(how, values)
        }

        _ => Pod::Other(kind, body.to_vec()),
    })
}

#[cfg(test)]
mod tests {
    use super::{Field, How, Pod};

    #[test]
    fn what_is_written_is_read_again() {
        let modifiers = [7, 7, -1].map(Pod::Long).to_vec();
        let object = Pod::Object {
            kind: 0x40003,
            id: 3,
            fields: vec![
                Field::new(1, Pod::Id(2)),
                Field {
                    key: 0x20002,
                    flags: 24,
                    pod: Pod::Choice(How::Any, modifiers),
                },
                Field::new(0x20003, Pod::Rectangle(1920, 1080)),
                Field::new(0x20004, Pod::Fraction(0, 1)),
            ],
        };
        let whole = Pod::Struct(vec![
            Pod::Int(-5),
            Pod::text("node"),
            Pod::Bool(true),
            object,
            Pod::Fd(1),
            Pod::None,
            Pod::Struct(Pod::dictionary(&[("media.class", "Video/Source")])),
            Pod::Other(13, vec![4, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0]),
        ]);
        let mut written = Vec::new();

        whole.write(&mut written);

        assert_eq!(written.len() % 8, 0);
        assert_eq!(Pod::read(&written), Some(whole));
    }

    #[test]
    fn a_number_lies_where_the_others_look_for_it() {
        let mut written = Vec::new();

        Pod::Struct(vec![Pod::Int(4)]).write(&mut written);

        let words: Vec<u32> = written
            .as_chunks()
            .0
            .iter()
            .map(|word| u32::from_ne_bytes(*word))
            .collect();

        assert_eq!(words, [16, 14, 4, 4, 4, 0]);
    }

    #[test]
    fn the_first_of_several_is_the_one_that_is_preferred_and_not_one_more() {
        let several = Pod::Choice(How::Any, [3, 3, 5].map(Pod::Long).to_vec());
        let fixed = Pod::Choice(How::One, [3, 3, 5].map(Pod::Long).to_vec());

        assert_eq!(several.values(), [Pod::Long(3), Pod::Long(5)]);
        assert_eq!(fixed.values(), [Pod::Long(3)]);
        assert_eq!(Pod::Long(3).values(), [Pod::Long(3)]);
    }

    #[test]
    fn what_is_cut_short_or_too_deep_is_not_read() {
        let mut deep = Pod::Int(1);
        let mut written = Vec::new();

        for _ in 0..40 {
            deep = Pod::Struct(vec![deep]);
        }

        deep.write(&mut written);

        assert_eq!(Pod::read(&written), None);

        written.clear();
        Pod::Struct(vec![Pod::text("a longer text")]).write(&mut written);

        for length in 0..written.len() - 8 {
            assert_eq!(Pod::read(&written[..length]), None);
        }
    }
}
