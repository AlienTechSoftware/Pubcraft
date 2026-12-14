//! The tagged values most of a Publisher file is made of: a number that says what it is, a type
//! that says how long it is, and the value, which may be more of the same.

pub fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    d.get(at..at.checked_add(2)?)?.try_into().ok().map(u16::from_le_bytes)
}

pub fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_le_bytes)
}

/// A file offset or count as an index.
pub fn index(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

/// What a length that counts itself covers.
pub fn sized(d: &[u8], at: usize) -> Option<&[u8]> {
    let end = at.checked_add(index(u32_at(d, at)?))?;
    d.get(at.checked_add(4)?..end)
}

/// UTF-16 up to its closing zero.
pub fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|u| *u != 0).collect();
    String::from_utf16_lossy(&units)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    On(bool),
    Nothing,
    Number(u32),
    /// A few bytes with no length of their own.
    Raw,
    Block(&'a [u8]),
    Text(&'a [u8]),
}

/// The values of one block, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields<'a>(Vec<(u8, Value<'a>)>);

impl<'a> Fields<'a> {
    /// Everything up to the end, or to the first thing that makes no sense.
    pub fn read(d: &'a [u8]) -> Self {
        let mut out = Vec::new();
        let mut at = 0;
        while let (Some(&id), Some(&kind)) = (d.get(at), d.get(at + 1)) {
            at += 2;
            let value = match kind >> 3 {
                0 => Value::On(false),
                1 => Value::On(true),
                0x0f => Value::Nothing,
                2 | 3 => {
                    let Some(v) = u16_at(d, at) else { break };
                    at += 2;
                    Value::Number(u32::from(v))
                }
                4 | 0x0b..=0x0e | 0x17 => {
                    let Some(v) = u32_at(d, at) else { break };
                    at += 4;
                    Value::Number(v)
                }
                k @ (5 | 7 | 9) => {
                    at += if k == 5 {
                        8
                    } else if k == 7 {
                        16
                    } else {
                        24
                    };
                    Value::Raw
                }
                k @ (0x10..=0x16 | 0x18 | 0x19 | 0x1f) => {
                    let Some(inner) = sized(d, at) else { break };
                    at += inner.len() + 4;
                    if k == 0x18 { Value::Text(inner) } else { Value::Block(inner) }
                }
                _ => break,
            };
            out.push((id, value));
        }
        Self(out)
    }

    pub fn get(&self, id: u8) -> Option<Value<'a>> {
        self.0.iter().find(|f| f.0 == id).map(|f| f.1)
    }

    pub fn num(&self, id: u8) -> Option<u32> {
        match self.get(id)? {
            Value::Number(v) => Some(v),
            _ => None,
        }
    }

    /// The number of `id` with its sign.
    pub fn int(&self, id: u8) -> Option<i32> {
        self.num(id).map(u32::cast_signed)
    }

    pub fn on(&self, id: u8) -> Option<bool> {
        match self.get(id)? {
            Value::On(v) => Some(v),
            Value::Number(v) => Some(v != 0),
            _ => None,
        }
    }

    pub fn block(&self, id: u8) -> Option<Fields<'a>> {
        match self.get(id)? {
            Value::Block(b) => Some(Fields::read(b)),
            _ => None,
        }
    }

    /// A block that is not a list of values.
    pub fn bytes(&self, id: u8) -> Option<&'a [u8]> {
        match self.get(id)? {
            Value::Block(b) => Some(b),
            _ => None,
        }
    }

    pub fn text(&self, id: u8) -> Option<String> {
        match self.get(id)? {
            Value::Text(t) => Some(utf16(t)).filter(|t| !t.is_empty()),
            _ => None,
        }
    }

    /// The values in order, for a block that is a list.
    pub fn values(&self) -> impl Iterator<Item = Value<'a>> + '_ {
        self.0.iter().map(|f| f.1)
    }

    /// The numbers of the list `id`.
    pub fn numbers(&self, id: u8) -> Vec<u32> {
        let list = self.block(id).unwrap_or_default();
        list.values().filter_map(|v| if let Value::Number(n) = v { Some(n) } else { None }).collect()
    }

    /// The blocks of the list `id`; anything else in it counts as an empty one, so places stay right.
    pub fn blocks(&self, id: u8) -> Vec<Fields<'a>> {
        let list = self.block(id).unwrap_or_default();
        list.values().map(|v| if let Value::Block(b) = v { Fields::read(b) } else { Fields::default() }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_every_length_are_told_apart() {
        let d = [
            1, 0x08, // on
            2, 0x00, // off
            3, 0x10, 7, 0, // two bytes
            4, 0x20, 1, 0, 0, 0x80, // four bytes
            5, 0x28, 1, 2, 3, 4, 5, 6, 7, 8, // eight bytes
            6, 0x88, 8, 0, 0, 0, 1, 0x10, 9, 0, // a block; its length counts itself
            7, 0xc0, 10, 0, 0, 0, b'h', 0, b'i', 0, 0, 0, // text
        ];
        let f = Fields::read(&d);
        assert_eq!((f.on(1), f.on(2), f.num(3)), (Some(true), Some(false), Some(7)));
        assert_eq!(f.int(4), Some(i32::MIN + 1));
        assert_eq!(f.get(5), Some(Value::Raw));
        assert_eq!(f.block(6).and_then(|b| b.num(1)), Some(9));
        assert_eq!(f.num(7), None);
    }

    #[test]
    fn what_is_cut_off_is_left_out() {
        for d in [&[1u8][..], &[1, 0x20, 1, 2], &[1, 0x88, 200, 0, 0, 0, 1], &[1, 0x88, 2, 0, 0, 0], &[1, 0xff, 255, 255, 255, 255]] {
            assert_eq!(Fields::read(d), Fields::default(), "{d:?}");
        }
        assert_eq!(sized(&[255, 255, 255, 255], 0), None);
        assert_eq!(u32_at(&[0; 4], usize::MAX), None);
    }
}
