//! Values the derived JSON Schema can't see: plain strings and numbers with a fixed set, and what custom
//! deserializers accept

use std::borrow::Cow;
use std::marker::PhantomData;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

macro_rules! fixed_values {
    ($name:ident: $($value:expr),+ $(,)?) => {
        pub struct $name;

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                json_schema!({ "enum": [$($value),+] })
            }
        }
    };
}

fixed_values!(Difficulty:
    "story", "veteran", "master",
    "story_4", "veteran_4", "master_4",
    "story_8", "veteran_8", "master_8",
    "story_16", "veteran_16", "master_16",
);
fixed_values!(GroupSize: 4, 8, 16);
fixed_values!(RoleName: crate::Role::Tank, crate::Role::Healer, crate::Role::Dps);
fixed_values!(Columns:
    crate::ChallengeColumns::TotalPercent,
    crate::ChallengeColumns::TotalPerSecond,
    crate::ChallengeColumns::PerSecondPercent,
    crate::ChallengeColumns::TotalOnly,
    crate::ChallengeColumns::PerSecondOnly,
    crate::ChallengeColumns::PercentOnly,
);

/// A list, or one entry without the brackets
pub struct OneOrMany<T>(PhantomData<T>);

impl<T: JsonSchema> JsonSchema for OneOrMany<T> {
    fn schema_name() -> Cow<'static, str> {
        format!("OneOrMany{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let one = generator.subschema_for::<T>();
        json_schema!({ "anyOf": [{ "type": "array", "items": one }, one] })
    }
}
