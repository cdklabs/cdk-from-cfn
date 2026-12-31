// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use serde::de::{Error, VariantAccess};

#[derive(Clone, Debug, PartialEq)]
pub enum ConditionFunction {
    And(Vec<ConditionValue>),
    Or(Vec<ConditionValue>),
    Equals(ConditionValue, ConditionValue),
    If {
        condition_name: String,
        if_true: ConditionValue,
        if_false: ConditionValue,
    },
    Not(ConditionValue),
    Condition(String),
}

impl ConditionFunction {
    fn from_variant_access<'de, A: serde::de::VariantAccess<'de>>(
        variant: &str,
        data: A,
    ) -> Result<Self, A::Error> {
        match variant {
            "And" => Ok(Self::And(data.newtype_variant()?)),
            "Or" => Ok(Self::Or(data.newtype_variant()?)),
            "Equals" => {
                let (left, right) = data.newtype_variant()?;
                Ok(Self::Equals(left, right))
            }
            "If" => {
                let (condition_name, if_true, if_false) = data.newtype_variant()?;
                Ok(Self::If {
                    condition_name,
                    if_true,
                    if_false,
                })
            }
            "Not" => Ok(Self::Not(data.newtype_variant::<Singleton>()?.unwrap())),
            "Condition" => Ok(Self::Condition(data.newtype_variant()?)),

            unknown => Err(A::Error::unknown_variant(
                unknown,
                &["And", "Or", "Equals", "If", "Not", "Condition"],
            )),
        }
    }

    fn from_map_access<'de, A: serde::de::MapAccess<'de>>(
        variant: &str,
        data: &mut A,
    ) -> Result<Self, A::Error> {
        match variant {
            "!And" | "Fn::And" => Ok(Self::And(data.next_value()?)),
            "!Or" | "Fn::Or" => Ok(Self::Or(data.next_value()?)),
            "Condition" => Ok(Self::Condition(data.next_value()?)),
            "!Equals" | "Fn::Equals" => {
                let (left, right) = data.next_value()?;
                Ok(Self::Equals(left, right))
            }
            "!If" | "Fn::If" => {
                let (condition_name, if_true, if_false) = data.next_value()?;
                Ok(Self::If {
                    condition_name,
                    if_true,
                    if_false,
                })
            }
            "!Not" | "Fn::Not" => Ok(Self::Not(data.next_value::<Singleton>()?.unwrap())),
            unknown => Err(A::Error::unknown_variant(
                unknown,
                &[
                    "Fn::And",
                    "Fn::Or",
                    "Fn::Equals",
                    "Fn::If",
                    "Fn::Not",
                    "Condition",
                ],
            )),
        }
    }
}

impl<'de> serde::Deserialize<'de> for ConditionFunction {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<ConditionFunction, D::Error> {
        struct ConditionVisitor;
        impl<'de> serde::de::Visitor<'de> for ConditionVisitor {
            type Value = ConditionFunction;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a CloudFormation condition function")
            }

            fn visit_enum<A: serde::de::EnumAccess<'de>>(
                self,
                data: A,
            ) -> Result<Self::Value, A::Error> {
                let (variant, data) = data.variant::<String>()?;
                Self::Value::from_variant_access(&variant, data)
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut data: A,
            ) -> Result<Self::Value, A::Error> {
                let variant: String = match data.next_key()? {
                    Some(key) => key,
                    None => return Err(A::Error::invalid_length(0, &Self)),
                };
                let value = Self::Value::from_map_access(&variant, &mut data)?;
                if data.next_key::<String>()?.is_some() {
                    return Err(A::Error::invalid_length(2, &Self));
                }
                Ok(value)
            }
        }

        deserializer.deserialize_any(ConditionVisitor)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConditionValue {
    // Higher level boolean operators
    Function(Box<ConditionFunction>),

    // Cloudformation meta-functions
    FindInMap(String, Box<ConditionValue>, Box<ConditionValue>),
    Join(String, Box<ConditionValue>),
    Split(String, Box<ConditionValue>),
    Select(usize, Box<ConditionValue>),
    // End of recursion, the base primitives to work with
    String(String),
    Ref(String),
    Condition(String),
}

impl From<ConditionFunction> for ConditionValue {
    fn from(f: ConditionFunction) -> Self {
        Self::Function(Box::new(f))
    }
}

impl<'de> serde::Deserialize<'de> for ConditionValue {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<ConditionValue, D::Error> {
        struct ConditionValueVisitor;
        impl<'de> serde::de::Visitor<'de> for ConditionValueVisitor {
            type Value = ConditionValue;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a CloudFormation condition value")
            }

            fn visit_bool<E: serde::de::Error>(self, val: bool) -> Result<Self::Value, E> {
                Ok(ConditionValue::String(val.to_string()))
            }

            fn visit_enum<A: serde::de::EnumAccess<'de>>(
                self,
                data: A,
            ) -> Result<Self::Value, A::Error> {
                let (variant, data) = data.variant::<String>()?;
                match variant.as_str() {
                    "Condition" => Ok(Self::Value::Condition(data.newtype_variant()?)),
                    "FindInMap" => {
                        let (map_name, top_level_key, second_level_key) = data.newtype_variant()?;
                        Ok(Self::Value::FindInMap(
                            map_name,
                            top_level_key,
                            second_level_key,
                        ))
                    }
                    "Join" => {
                        let (delimiter, values) = data.newtype_variant()?;
                        Ok(Self::Value::Join(delimiter, values))
                    }
                    "Split" => {
                        let (delimiter, source_string) = data.newtype_variant()?;
                        Ok(Self::Value::Split(delimiter, source_string))
                    }
                    "Select" => {
                        let (index, source_array) = data.newtype_variant()?;
                        Ok(Self::Value::Select(index, source_array))
                    }
                    "Ref" => Ok(Self::Value::Ref(data.newtype_variant()?)),
                    other => Ok(ConditionFunction::from_variant_access(other, data)?.into()),
                }
            }

            fn visit_f64<E: serde::de::Error>(self, val: f64) -> Result<Self::Value, E> {
                Ok(ConditionValue::String(val.to_string()))
            }

            fn visit_i128<E: serde::de::Error>(self, val: i128) -> Result<Self::Value, E> {
                Ok(ConditionValue::String(val.to_string()))
            }

            fn visit_i64<E: serde::de::Error>(self, val: i64) -> Result<Self::Value, E> {
                Ok(ConditionValue::String(val.to_string()))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut data: A,
            ) -> Result<Self::Value, A::Error> {
                let key: String = match data.next_key()? {
                    Some(key) => key,
                    None => return Err(A::Error::invalid_length(0, &Self)),
                };
                match key.as_str() {
                    "!Condition" | "Condition" => Ok(Self::Value::Condition(data.next_value()?)),
                    "!FindInMap" | "Fn::FindInMap" => {
                        let (map_name, top_level_key, second_level_key) = data.next_value()?;
                        Ok(Self::Value::FindInMap(
                            map_name,
                            top_level_key,
                            second_level_key,
                        ))
                    }
                    "!Join" | "Fn::Join" => {
                        let (delimiter, values) = data.next_value()?;
                        Ok(Self::Value::Join(delimiter, values))
                    }
                    "!Split" | "Fn::Split" => {
                        let (delimiter, split_str) = data.next_value()?;
                        Ok(Self::Value::Split(delimiter, split_str))
                    }
                    "!Select" | "Fn::Select" => {
                        let (index_wrapped, array) =
                            data.next_value::<(StringOrUsize, Box<ConditionValue>)>()?;
                        let index = index_wrapped.into()?;
                        Ok(Self::Value::Select(index, array))
                    }
                    "!Ref" | "Ref" => Ok(Self::Value::Ref(data.next_value()?)),
                    other => Ok(ConditionFunction::from_map_access(other, &mut data)?.into()),
                }
            }

            fn visit_u128<E: serde::de::Error>(self, val: u128) -> Result<Self::Value, E> {
                Ok(ConditionValue::String(val.to_string()))
            }

            fn visit_str<E: serde::de::Error>(self, val: &str) -> Result<Self::Value, E> {
                Ok(ConditionValue::String(val.into()))
            }

            fn visit_u64<E: serde::de::Error>(self, val: u64) -> Result<Self::Value, E> {
                Ok(ConditionValue::String(val.to_string()))
            }
        }

        deserializer.deserialize_any(ConditionValueVisitor)
    }
}

// `Fn::Not` takes its operand either as a bare condition value or wrapped in a
// single-element list. This was previously modeled with `#[serde(untagged)]`,
// but serde's untagged deserialization buffers the input through `Content` and
// then refuses enum input ("untagged and internally tagged enums do not support
// enum input"). serde_yaml surfaces shorthand tags such as `!Equals` AS enum
// input, so `!Not [!Equals [...]]` failed to parse. Deserializing the inner
// `ConditionValue` directly — it has its own visitor that understands tags —
// avoids the buffering entirely.
struct Singleton(ConditionValue);

impl Singleton {
    fn unwrap(self) -> ConditionValue {
        self.0
    }
}

impl<'de> serde::Deserialize<'de> for Singleton {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SingletonVisitor;
        impl<'de> serde::de::Visitor<'de> for SingletonVisitor {
            type Value = ConditionValue;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a condition value or a single-element list containing one")
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let value: ConditionValue = match seq.next_element()? {
                    Some(value) => value,
                    None => return Err(A::Error::invalid_length(0, &self)),
                };
                // `Fn::Not` takes exactly one operand; a trailing element means
                // a malformed template, so surface it instead of dropping it.
                if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(A::Error::invalid_length(2, &self));
                }
                Ok(value)
            }

            // Every non-list form delegates to `ConditionValue` so the two
            // deserializers can't drift apart.
            fn visit_str<E: Error>(self, val: &str) -> Result<Self::Value, E> {
                <ConditionValue as serde::Deserialize>::deserialize(
                    serde::de::value::StrDeserializer::new(val),
                )
            }
            fn visit_bool<E: Error>(self, val: bool) -> Result<Self::Value, E> {
                <ConditionValue as serde::Deserialize>::deserialize(
                    serde::de::value::BoolDeserializer::new(val),
                )
            }
            fn visit_i64<E: Error>(self, val: i64) -> Result<Self::Value, E> {
                <ConditionValue as serde::Deserialize>::deserialize(
                    serde::de::value::I64Deserializer::new(val),
                )
            }
            fn visit_u64<E: Error>(self, val: u64) -> Result<Self::Value, E> {
                <ConditionValue as serde::Deserialize>::deserialize(
                    serde::de::value::U64Deserializer::new(val),
                )
            }
            fn visit_f64<E: Error>(self, val: f64) -> Result<Self::Value, E> {
                <ConditionValue as serde::Deserialize>::deserialize(
                    serde::de::value::F64Deserializer::new(val),
                )
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                <ConditionValue as serde::Deserialize>::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )
            }
            fn visit_enum<A: serde::de::EnumAccess<'de>>(
                self,
                data: A,
            ) -> Result<Self::Value, A::Error> {
                <ConditionValue as serde::Deserialize>::deserialize(
                    serde::de::value::EnumAccessDeserializer::new(data),
                )
            }
        }

        deserializer
            .deserialize_any(SingletonVisitor)
            .map(Singleton)
    }
}

// We want to eventually parse to actual types in intrinsics/conditions. Valid CFN templates will do a lot of the heavy lifting
// of moving strings to valid types. Right now our only use of a valid type is usize, so this type translates to that.
//
// TODO - we may want to simplify this into a generic type if we find more valid typed use cases. E.g. StringToOther<T>
#[derive(Debug, serde::Deserialize)]
#[serde(untagged)]
enum StringOrUsize {
    String(String),
    Usize(usize),
}

impl StringOrUsize {
    fn into<E: serde::de::Error>(self) -> Result<usize, E> {
        match self {
            Self::String(string) => match string.parse::<usize>() {
                Ok(usize) => Ok(usize),
                Err(_) => Err(E::invalid_value(
                    serde::de::Unexpected::Str(&string),
                    &"couldn't parse string",
                )),
            },
            Self::Usize(usize) => Ok(usize),
        }
    }
}

#[cfg(test)]
mod tests;
