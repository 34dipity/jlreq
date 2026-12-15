// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::{fmt, iter::Peekable, str::Chars};

use serde_json::{Map, Value, map::Entry};

const MAX_NESTING: u8 = 127;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonFault {
    Syntax,
    Keys,
    Integer,
}

impl fmt::Display for JsonFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Syntax => "expected one complete JSON value",
            Self::Keys => "object key appears more than once",
            Self::Integer => "expected a protocol integer",
        })
    }
}

impl std::error::Error for JsonFault {}

impl From<JsonFault> for std::io::Error {
    fn from(error: JsonFault) -> Self {
        Self::new(std::io::ErrorKind::InvalidData, error)
    }
}

struct JsonReader<'a> {
    input: Peekable<Chars<'a>>,
    repeated: bool,
    outside: bool,
}

pub(crate) fn parse_json(source: &str) -> Result<Value, JsonFault> {
    let mut reader = JsonReader {
        input: source.chars().peekable(),
        repeated: false,
        outside: false,
    };
    let value = reader.read_value(MAX_NESTING)?;
    reader.space();
    if reader.input.next().is_some() {
        return Err(JsonFault::Syntax);
    }
    if reader.repeated {
        return Err(JsonFault::Keys);
    }
    if reader.outside {
        return Err(JsonFault::Integer);
    }
    Ok(value)
}

fn after_digits(input: &[u8]) -> Option<&[u8]> {
    let mut rest = input;
    while let [b'0'..=b'9', tail @ ..] = rest {
        rest = tail;
    }
    (rest.len() < input.len()).then_some(rest)
}

pub(super) fn number_syntax(token: &[u8]) -> bool {
    let digits = match token {
        [b'-', rest @ ..] => rest,
        _ => token,
    };
    let mut rest = if let [b'0', tail @ ..] = digits {
        tail
    } else if let Some(end) = after_digits(digits) {
        end
    } else {
        return false;
    };
    if let [b'.', decimal @ ..] = rest {
        let Some(end) = after_digits(decimal) else {
            return false;
        };
        rest = end;
    }
    if let [b'e' | b'E', exponent @ ..] = rest {
        let magnitude = match exponent {
            [b'+' | b'-', tail @ ..] => tail,
            _ => exponent,
        };
        return matches!(after_digits(magnitude), Some([]));
    }
    rest.is_empty()
}

impl JsonReader<'_> {
    fn space(&mut self) {
        while self
            .input
            .next_if(|ch| matches!(ch, ' ' | '\n' | '\t' | '\r'))
            .is_some()
        {}
    }

    fn expect(&mut self, ch: char) -> Result<(), JsonFault> {
        self.input
            .next_if_eq(&ch)
            .map(|_| ())
            .ok_or(JsonFault::Syntax)
    }

    fn literal(&mut self, rest: &[char]) -> Result<(), JsonFault> {
        rest.iter().try_for_each(|&ch| self.expect(ch))
    }

    fn read_value(&mut self, depth: u8) -> Result<Value, JsonFault> {
        self.space();
        match self.input.next().ok_or(JsonFault::Syntax)? {
            'n' => self.literal(&['u', 'l', 'l']).map(|()| Value::Null),
            't' => self.literal(&['r', 'u', 'e']).map(|()| Value::Bool(true)),
            'f' => self
                .literal(&['a', 'l', 's', 'e'])
                .map(|()| Value::Bool(false)),
            '"' => self.string().map(Value::String),
            '[' => self.array(depth.checked_sub(1).ok_or(JsonFault::Syntax)?),
            '{' => self.visit_map(depth.checked_sub(1).ok_or(JsonFault::Syntax)?),
            first @ ('-' | '0'..='9') => self.read_number(first),
            _ => Err(JsonFault::Syntax),
        }
    }

    fn array(&mut self, depth: u8) -> Result<Value, JsonFault> {
        let mut values = Vec::new();
        self.space();
        if self.input.next_if_eq(&']').is_none() {
            loop {
                values.push(self.read_value(depth)?);
                self.space();
                if self.input.next_if_eq(&']').is_some() {
                    break;
                }
                self.expect(',')?;
            }
        }
        Ok(Value::Array(values))
    }

    fn visit_map(&mut self, depth: u8) -> Result<Value, JsonFault> {
        let mut object = Map::new();
        self.space();
        if self.input.next_if_eq(&'}').is_none() {
            loop {
                self.expect('"')?;
                let name = self.string()?;
                self.space();
                self.expect(':')?;
                let value = self.read_value(depth)?;
                match object.entry(name) {
                    Entry::Vacant(entry) => {
                        entry.insert(value);
                    },
                    Entry::Occupied(_) => self.repeated = true,
                }
                self.space();
                if self.input.next_if_eq(&'}').is_some() {
                    break;
                }
                self.expect(',')?;
                self.space();
            }
        }
        Ok(Value::Object(object))
    }

    fn read_number(&mut self, first: char) -> Result<Value, JsonFault> {
        let mut token = String::from(first);
        while let Some(ch) = self
            .input
            .next_if(|ch| matches!(ch, '0'..='9' | '+' | '-' | '.' | 'e' | 'E'))
        {
            token.push(ch);
        }
        if !number_syntax(token.as_bytes()) {
            return Err(JsonFault::Syntax);
        }
        if let Ok(number) = token.parse::<i64>() {
            Ok(Value::from(number))
        } else {
            self.outside = true;
            Ok(Value::Null)
        }
    }

    fn string(&mut self) -> Result<String, JsonFault> {
        let mut text = String::new();
        loop {
            match self.input.next().ok_or(JsonFault::Syntax)? {
                '"' => return Ok(text),
                '\\' => text.push(self.escape()?),
                '\0'..='\u{1f}' => return Err(JsonFault::Syntax),
                ch => text.push(ch),
            }
        }
    }

    fn escape(&mut self) -> Result<char, JsonFault> {
        match self.input.next().ok_or(JsonFault::Syntax)? {
            ch @ ('"' | '\\' | '/') => Ok(ch),
            'b' => Ok('\u{8}'),
            'f' => Ok('\u{c}'),
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            'u' => self.unicode_escape(),
            _ => Err(JsonFault::Syntax),
        }
    }

    fn hex4(&mut self) -> Result<u32, JsonFault> {
        (0..4).try_fold(0_u32, |value, _| {
            let digit = self
                .input
                .next()
                .and_then(|ch| ch.to_digit(16))
                .ok_or(JsonFault::Syntax)?;
            Ok((value << 4) | digit)
        })
    }

    fn unicode_escape(&mut self) -> Result<char, JsonFault> {
        let unit = self.hex4()?;
        if !(0xd800..=0xdbff).contains(&unit) {
            return char::from_u32(unit).ok_or(JsonFault::Syntax);
        }
        self.expect('\\')?;
        self.expect('u')?;
        let low = self.hex4()?;
        if !(0xdc00..=0xdfff).contains(&low) {
            return Err(JsonFault::Syntax);
        }
        let offset = ((unit & 0x3ff) << 10) | (low & 0x3ff);
        offset
            .checked_add(0x1_0000)
            .and_then(char::from_u32)
            .ok_or(JsonFault::Syntax)
    }
}
