//! Schemas of serde's internally tagged enums whose variants are named structs (`#[serde(tag = "...")]`,
//! `Variant(Struct)`): a `oneOf` of the variants' components with a discriminator mapping, and each variant's
//! component with the tag property it has on the wire. The derive has no form for this (its discriminator wants an
//! untagged enum); [`tagged_union_schema!`] writes it.

use utoipa::openapi::schema::{Discriminator, ObjectBuilder, OneOfBuilder, Schema, Type};
use utoipa::openapi::{Ref, RefOr};

/// The union: `oneOf` the variants' components, `discriminator` on `property` with every tag mapped.
pub(crate) fn union_schema(property: &str, description: &str, variants: &[(&str, &str)]) -> RefOr<Schema> {
    let discriminator = Discriminator::with_mapping(
        property,
        variants.iter().map(|(tag, name)| (*tag, format!("#/components/schemas/{name}"))),
    );
    let mut union = OneOfBuilder::new().description(Some(description)).discriminator(Some(discriminator));
    for (_, name) in variants {
        union = union.item(Ref::from_schema_name(*name));
    }
    union.into()
}

/// A variant's component: its struct's schema with `property` (one value, `tag`) added and required first.
pub(crate) fn variant_schema(property: &str, tag: &str, schema: RefOr<Schema>) -> RefOr<Schema> {
    let RefOr::T(Schema::Object(mut object)) = schema else {
        panic!("a tagged variant must be a struct (an object schema)");
    };
    let tag_schema = ObjectBuilder::new().schema_type(Type::String).enum_values(Some([tag])).build();
    object.properties.insert(property.to_owned(), RefOr::T(Schema::Object(tag_schema)));
    object.required.insert(0, property.to_owned());
    RefOr::T(Schema::Object(object))
}

/// `PartialSchema` and `ToSchema` for an internally tagged enum of named structs:
/// `tagged_union_schema!(Enum, "Name", "property", "description", { "tag" => Variant, ... })`. The variant structs'
/// components are registered with the tag property; they must not be referenced on their own elsewhere.
macro_rules! tagged_union_schema {
    ($union:ty, $name:literal, $property:literal, $description:literal, { $($tag:literal => $variant:ty),+ $(,)? }) => {
        impl utoipa::PartialSchema for $union {
            fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
                $crate::tagged::union_schema(
                    $property,
                    $description,
                    &[$(($tag, &<$variant as utoipa::ToSchema>::name())),+],
                )
            }
        }

        impl utoipa::ToSchema for $union {
            fn name() -> std::borrow::Cow<'static, str> {
                std::borrow::Cow::Borrowed($name)
            }

            fn schemas(schemas: &mut Vec<(String, utoipa::openapi::RefOr<utoipa::openapi::schema::Schema>)>) {
                $(
                    schemas.push((
                        <$variant as utoipa::ToSchema>::name().into_owned(),
                        $crate::tagged::variant_schema(
                            $property,
                            $tag,
                            <$variant as utoipa::PartialSchema>::schema(),
                        ),
                    ));
                    <$variant as utoipa::ToSchema>::schemas(schemas);
                )+
            }
        }
    };
}

pub(crate) use tagged_union_schema;
