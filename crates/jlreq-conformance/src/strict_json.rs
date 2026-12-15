// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::{cell::Cell, fmt};

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value, map::Entry};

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

impl From<serde_json::Error> for JsonFault {
    fn from(_error: serde_json::Error) -> Self {
        Self::Syntax
    }
}

impl From<JsonFault> for std::io::Error {
    fn from(error: JsonFault) -> Self {
        Self::new(std::io::ErrorKind::InvalidData, error)
    }
}

pub(crate) fn parse_json(source: &str) -> Result<Value, JsonFault> {
    let (text, outside) = check_numbers(source);
    let mut deserializer = serde_json::Deserializer::from_str(&text);
    let repeated = Cell::new(false);
    let value = StrictValue(&repeated).deserialize(&mut deserializer)?;
    deserializer.end()?;
    if repeated.get() {
        return Err(JsonFault::Keys);
    }
    if outside {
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

fn copy_quoted(input: &mut std::iter::Peekable<std::str::Chars<'_>>, text: &mut String) {
    text.push('"');
    while let Some(c) = input.next() {
        text.push(c);
        if c == '"' {
            break;
        }
        if c == '\\'
            && let Some(escape) = input.next()
        {
            text.push(escape);
        }
    }
}

/// Keep nonintegers out of floating point conversion while checking the rest of the text.
fn check_numbers(source: &str) -> (String, bool) {
    let mut text = String::with_capacity(source.len());
    let mut input = source.chars().peekable();
    let mut token = String::new();
    let mut outside = false;
    while let Some(c) = input.next() {
        match c {
            '"' => copy_quoted(&mut input, &mut text),
            '-' | '0'..='9' => {
                token.clear();
                token.push(c);
                while let Some(next) =
                    input.next_if(|ch| matches!(ch, '0'..='9' | '+' | '-' | '.' | 'e' | 'E'))
                {
                    token.push(next);
                }
                if token == "-0" {
                    text.push('0');
                } else if token.parse::<i64>().is_err() && number_syntax(token.as_bytes()) {
                    outside = true;
                    text.push('0');
                } else {
                    text.push_str(&token);
                }
            },
            _ => text.push(c),
        }
    }
    (text, outside)
}

#[derive(Debug, Clone, Copy)]
struct StrictValue<'a>(&'a Cell<bool>);

impl<'de> DeserializeSeed<'de> for StrictValue<'_> {
    type Value = Value;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for StrictValue<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("one JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
        Ok(Value::Number(Number::from(value)))
    }

    fn visit_i128<E>(self, value: i128) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Number::from_i128(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("integer is outside JSON's exact range"))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
        Ok(Value::Number(Number::from(value)))
    }

    fn visit_u128<E>(self, value: u128) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Number::from_u128(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("integer is outside JSON's exact range"))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Number::from_f64(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("number is not finite"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(Value::String(value))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(Value::Null)
    }

    fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        self.deserialize(deserializer)
    }

    fn visit_newtype_struct<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        self.deserialize(deserializer)
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element_seed(self)? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }

    fn visit_map<A>(self, mut members: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut object = Map::new();
        while let Some(name) = members.next_key::<String>()? {
            let value = members.next_value_seed(self)?;
            match object.entry(name) {
                Entry::Vacant(entry) => {
                    entry.insert(value);
                },
                Entry::Occupied(_) => self.0.set(true),
            }
        }
        Ok(Value::Object(object))
    }
}
