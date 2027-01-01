// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use std::collections::{BTreeSet, HashMap};

use indexmap::IndexMap;

use crate::ir::reference::{Origin, Reference};
use crate::ir::resources::{
    drop_read_only_properties, order, ResourceInstruction, ResourceIr, ResourceType,
};
use crate::ir::{CloudformationProgramIr, ReferenceOrigins};
use crate::parser::resource::{IntrinsicFunction, ResourceValue};
use crate::primitives::WrapperF64;
use crate::CloudformationParseTree;
use crate::Hasher;

use super::{Primitive, ResourceTranslator, Schema, TypeReference};

#[test]
fn test_ir_ordering() {
    let ir_instruction = ResourceInstruction {
        name: "A".to_string(),
        condition: None,
        metadata: None,
        deletion_policy: None,
        update_replace_policy: None,
        update_policy: None,
        dependencies: Vec::new(),
        resource_type: ResourceType::Custom("Dummy".into()),
        references: BTreeSet::default(),
        properties: IndexMap::default(),
    };

    let later = ResourceInstruction {
        name: "B".to_string(),
        condition: None,
        dependencies: Vec::new(),
        metadata: None,
        deletion_policy: None,
        update_replace_policy: None,
        update_policy: None,
        resource_type: ResourceType::Custom("Dummy".into()),
        references: BTreeSet::default(),
        properties: create_property(
            "something",
            ResourceIr::Ref(Reference::new(
                "A",
                Origin::LogicalId {
                    conditional: false,
                    is_custom_resource: false,
                },
            )),
        ),
    };

    let misordered = vec![later.clone(), ir_instruction.clone()];

    let actual = order(misordered).unwrap();
    assert_eq!(actual, vec![ir_instruction, later]);
}

#[test]
fn test_ref_links() {
    let mut ir_instruction = ResourceInstruction {
        name: "A".to_string(),
        condition: None,
        metadata: None,
        deletion_policy: None,
        update_replace_policy: None,
        update_policy: None,
        dependencies: vec!["foo".to_string()],
        resource_type: ResourceType::Custom("Dummy".into()),
        references: BTreeSet::default(),
        properties: create_property(
            "something",
            ResourceIr::Ref(Reference::new(
                "bar",
                Origin::LogicalId {
                    conditional: false,
                    is_custom_resource: false,
                },
            )),
        ),
    };

    ir_instruction.generate_references();

    assert_eq!(
        ir_instruction.references,
        BTreeSet::from([String::from("foo"), String::from("bar")])
    );
}

#[test]
fn parse_resource_type() {
    // Classical resource
    assert_eq!(
        ResourceType::parse("AWS::S3::Bucket").unwrap(),
        ResourceType::AWS {
            service: "S3".into(),
            type_name: "Bucket".into()
        },
    );

    // Custom resource with user-defined name
    assert_eq!(
        ResourceType::parse("Custom::FancyResource").unwrap(),
        ResourceType::Custom("FancyResource".into()),
    );

    // Invalid syntax
    assert!(ResourceType::parse("Custom").is_err());
    assert!(ResourceType::parse("Custom::").is_err());
    assert!(ResourceType::parse("Custom::With::").is_err());
    assert!(ResourceType::parse("Custom::With::TooManyItems").is_err());
    assert!(ResourceType::parse("AWS").is_err());
    assert!(ResourceType::parse("AWS::").is_err());
    assert!(ResourceType::parse("AWS::S3").is_err());
    assert!(ResourceType::parse("AWS::S3::").is_err());
    assert!(ResourceType::parse("AWS::S3::Bucket::").is_err());

    // Unknown namespace
    assert!(ResourceType::parse("SWA::3S::tekcuB").is_err());
}

#[test]
fn invalid_custom_resource_type() {
    let bad_resource_type = "Custom::First::Second";
    let result = ResourceType::parse(bad_resource_type).unwrap_err();
    let expected =
        format!("Invalid resource type \"{bad_resource_type}\" (only two segments expected)");
    assert_eq!(expected, result.to_string());
}

#[test]
fn alexa_resource_type_missing_service_name() {
    let bad_resource_type = "Alexa::";
    let result = ResourceType::parse(bad_resource_type).unwrap_err();
    let expected = format!("Invalid resource type \"{bad_resource_type}\" (missing service name)");
    assert_eq!(expected, result.to_string());
}

#[test]
fn alexa_resource_type_missing_resource_type() {
    let bad_resource_type = "Alexa::ASK";
    let result = ResourceType::parse(bad_resource_type).unwrap_err();
    let expected =
        format!("Invalid resource type \"{bad_resource_type}\" (missing resource type name)");
    assert_eq!(expected, result.to_string());
}

#[test]
fn invalid_alexa_resource_type() {
    let bad_resource_type = "Alexa::ASK::Skill::Invalid";
    let result = ResourceType::parse(bad_resource_type).unwrap_err();
    let expected =
        format!("Invalid resource type \"{bad_resource_type}\" (only three segments expected)");
    assert_eq!(expected, result.to_string());
}

#[test]
fn aws_resource_type_missing_service_name() {
    let bad_resource_type = "AWS::";
    let result = ResourceType::parse(bad_resource_type).unwrap_err();
    let expected = format!("Invalid resource type \"{bad_resource_type}\" (missing service name)");
    assert_eq!(expected, result.to_string());
}

#[test]
fn aws_resource_type_missing_resource_type() {
    let bad_resource_type = "AWS::Dynamo::";
    let result = ResourceType::parse(bad_resource_type).unwrap_err();
    let expected =
        format!("Invalid resource type \"{bad_resource_type}\" (missing resource type name)");
    assert_eq!(expected, result.to_string());
}

#[test]
fn invalid_aws_resource_type() {
    let bad_resource_type = "AWS::Dynamo::GlobalTable::Invalid";
    let result = ResourceType::parse(bad_resource_type).unwrap_err();
    let expected =
        format!("Invalid resource type \"{bad_resource_type}\" (only three segments expected)");
    assert_eq!(expected, result.to_string());
}

#[test]
fn unknown_resource_type() {
    let bad_resource_type = "Unknown::Resource::Type";
    let result = ResourceType::parse(bad_resource_type).unwrap_err();
    let expected = format!("Unknown resource type namespace Unknown in \"{bad_resource_type}\"");
    assert_eq!(expected, result.to_string());
}

#[test]
fn test_boolean_parse_error() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::Boolean)),
    };
    let resource_value = ResourceValue::String("fals".into());
    let result = translator.translate(resource_value).unwrap_err();
    assert_eq!(
        "provided string was not `true` or `false`",
        result.to_string()
    );
}

#[test]
fn test_number_parse_float() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::Number)),
    };
    let resource_value = ResourceValue::String("1.5".into());
    let result = translator.translate(resource_value).unwrap();
    assert_eq!(ResourceIr::Double(WrapperF64::new(1.5)), result);
}

#[test]
fn test_number_parse_error() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::Number)),
    };
    let resource_value = ResourceValue::String("15abc".into());
    let result = translator.translate(resource_value).unwrap_err();
    assert_eq!("invalid digit found in string", result.to_string());
}

#[test]
fn test_scalar_where_string_expected() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::String)),
    };
    for (resource_value, expected) in [
        (ResourceValue::Number(0), "0"),
        (ResourceValue::Number(-8080), "-8080"),
        (ResourceValue::Double(WrapperF64::new(1.5)), "1.5"),
        (ResourceValue::Double(WrapperF64::new(2.0)), "2.0"),
        (ResourceValue::Bool(true), "true"),
    ] {
        let result = translator.translate(resource_value).unwrap();
        assert_eq!(ResourceIr::String(expected.into()), result);
    }
}

#[test]
fn test_scalar_property_where_string_expected() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let property_type = TypeReference::Named("AWS::EC2::Instance.NetworkInterface".into());
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(property_type.clone()),
    };
    let mut properties = IndexMap::default();
    properties.insert("DeviceIndex".to_string(), ResourceValue::Number(0));
    properties.insert(
        "DeleteOnTermination".to_string(),
        ResourceValue::Bool(false),
    );

    let result = translator
        .translate(ResourceValue::Object(properties))
        .unwrap();

    let mut expected = IndexMap::default();
    expected.insert("DeviceIndex".to_string(), ResourceIr::String("0".into()));
    expected.insert("DeleteOnTermination".to_string(), ResourceIr::Bool(false));
    assert_eq!(ResourceIr::Object(property_type, expected), result);
}

#[test]
fn test_find_in_map_number_key() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::String)),
    };
    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::FindInMap {
        map_name: "PortMap".into(),
        top_level_key: ResourceValue::Number(1),
        second_level_key: ResourceValue::String("Port".into()),
    }));
    let result = translator.translate(resource_value).unwrap();
    assert_eq!(
        ResourceIr::Map(
            "PortMap".into(),
            Box::new(ResourceIr::String("1".into())),
            Box::new(ResourceIr::String("Port".into())),
        ),
        result
    );
}

#[test]
fn test_cidr_keeps_numbers_where_string_expected() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::String)),
    };
    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::Cidr {
        ip_block: ResourceValue::String("10.0.0.0/16".into()),
        count: ResourceValue::Number(6),
        cidr_bits: ResourceValue::Number(8),
    }));
    let result = translator.translate(resource_value).unwrap();
    assert_eq!(
        ResourceIr::Cidr(
            Box::new(ResourceIr::String("10.0.0.0/16".into())),
            Box::new(ResourceIr::Number(6)),
            Box::new(ResourceIr::Number(8)),
        ),
        result
    );
}

#[test]
fn test_sub_excess_map_error() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::Number)),
    };
    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::Sub {
        string: "BadSub".into(),
        replaces: Some(ResourceValue::String("Invalid".into())),
    }));
    let result = translator.translate(resource_value).unwrap_err();
    assert_eq!("Sub excess map must be an object", result.to_string());
}

#[test]
fn test_invalid_base_64() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::Number)),
    };
    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::Base64(
        ResourceValue::String("Base64".into()),
    )));
    let result = translator.translate(resource_value).unwrap_err();
    assert_eq!(
        "Invalid base64 \"Base64\" -- Invalid padding",
        result.to_string()
    );
}

#[test]
fn test_invalid_select_index() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::Number)),
    };
    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::Select {
        index: ResourceValue::String("two".into()),
        list: ResourceValue::Array(Vec::new()),
    }));
    let result = translator.translate(resource_value).unwrap_err();
    assert_eq!("Index must be int for Select", result.to_string());
}

#[test]
fn test_invalid_select_index_range_error() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::Number)),
    };
    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::Select {
        index: ResourceValue::Number(-1),
        list: ResourceValue::Array(Vec::new()),
    }));
    let result = translator.translate(resource_value).unwrap_err();
    assert_eq!("Index is out of range for Select", result.to_string());
}

#[test]
fn test_select_index_int_error() {
    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::Number)),
    };
    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::Select {
        index: ResourceValue::Bool(false),
        list: ResourceValue::Array(Vec::new()),
    }));
    let result = translator.translate(resource_value).unwrap_err();
    assert_eq!("Index must be int for Select", result.to_string());
}

#[inline]
fn create_property(name: &str, resource: ResourceIr) -> IndexMap<String, ResourceIr, Hasher> {
    IndexMap::from_iter([(name.into(), resource)])
}

// --- Custom Resource IR Tests ---

use crate::parser::resource::ResourceAttributes;

#[test]
fn test_custom_resource_missing_service_token() {
    let mut properties = IndexMap::default();
    properties.insert(
        "DatabaseName".to_string(),
        ResourceValue::String("mydb".into()),
    );

    let mut parse_tree: IndexMap<String, ResourceAttributes, Hasher> = IndexMap::default();
    parse_tree.insert(
        "MyCustomResource".to_string(),
        ResourceAttributes {
            resource_type: "Custom::Setup".to_string(),
            condition: None,
            metadata: None,
            update_policy: None,
            deletion_policy: None,
            update_replace_policy: None,
            depends_on: vec![],
            properties,
        },
    );

    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };

    let result = ResourceInstruction::from(parse_tree, Schema::builtin(), &origins);
    let err = result.unwrap_err();
    assert!(err
        .to_string()
        .contains("missing required ServiceToken property"));
}

#[test]
fn test_custom_resource_json_passthrough() {
    let mut properties = IndexMap::default();
    properties.insert(
        "ServiceToken".to_string(),
        ResourceValue::String("arn:aws:lambda:us-east-1:123456789:function:handler".into()),
    );
    properties.insert(
        "StringProp".to_string(),
        ResourceValue::String("hello".into()),
    );
    properties.insert("NumberProp".to_string(), ResourceValue::Number(42));

    let mut parse_tree: IndexMap<String, ResourceAttributes, Hasher> = IndexMap::default();
    parse_tree.insert(
        "MyCustomResource".to_string(),
        ResourceAttributes {
            resource_type: "Custom::Setup".to_string(),
            condition: None,
            metadata: None,
            update_policy: None,
            deletion_policy: None,
            update_replace_policy: None,
            depends_on: vec![],
            properties,
        },
    );

    let origins = ReferenceOrigins {
        origins: HashMap::from([(
            "MyCustomResource".to_string(),
            Origin::LogicalId {
                conditional: false,
                is_custom_resource: true,
            },
        )]),
    };

    let result = ResourceInstruction::from(parse_tree, Schema::builtin(), &origins).unwrap();
    assert_eq!(result[0].properties.len(), 3);
    assert!(result[0].properties.contains_key("ServiceToken"));
    assert!(result[0].properties.contains_key("StringProp"));
    assert!(result[0].properties.contains_key("NumberProp"));
}

#[test]
fn test_translate_ref_custom_resource_getatt() {
    let origins = ReferenceOrigins {
        origins: HashMap::from([(
            "MyCustom".to_string(),
            Origin::LogicalId {
                conditional: false,
                is_custom_resource: true,
            },
        )]),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::String)),
    };

    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::GetAtt {
        logical_name: "MyCustom".into(),
        attribute_name: "Endpoint".into(),
    }));
    let result = translator.translate(resource_value).unwrap();

    match result {
        ResourceIr::Ref(reference) => match &reference.origin {
            Origin::GetAttribute {
                is_custom_resource,
                attribute,
                ..
            } => {
                assert!(is_custom_resource);
                assert_eq!(attribute, "Endpoint");
            }
            other => panic!("Expected GetAttribute, got {:?}", other),
        },
        other => panic!("Expected Ref, got {:?}", other),
    }
}

#[test]
fn test_translate_ref_dotted_ref_custom_resource() {
    let origins = ReferenceOrigins {
        origins: HashMap::from([(
            "MyCustom".to_string(),
            Origin::LogicalId {
                conditional: false,
                is_custom_resource: true,
            },
        )]),
    };
    let translator = ResourceTranslator {
        schema: Schema::builtin(),
        origins: &origins,
        value_type: Some(TypeReference::Primitive(Primitive::String)),
    };

    // Dotted Ref like {"Ref": "MyCustom.Endpoint"} goes through translate_ref's split_once path
    let resource_value = ResourceValue::IntrinsicFunction(Box::new(IntrinsicFunction::Ref(
        "MyCustom.Endpoint".into(),
    )));
    let result = translator.translate(resource_value).unwrap();

    match result {
        ResourceIr::Ref(reference) => {
            assert_eq!(reference.name, "MyCustom");
            match &reference.origin {
                Origin::GetAttribute {
                    is_custom_resource,
                    attribute,
                    ..
                } => {
                    assert!(is_custom_resource);
                    assert_eq!(attribute, "Endpoint");
                }
                other => panic!("Expected GetAttribute, got {:?}", other),
            }
        }
        other => panic!("Expected Ref, got {:?}", other),
    }
}

#[test]
fn test_standard_resource_invalid_property() {
    let mut properties = IndexMap::default();
    properties.insert(
        "FakeProperty".to_string(),
        ResourceValue::String("value".into()),
    );

    let mut parse_tree: IndexMap<String, ResourceAttributes, Hasher> = IndexMap::default();
    parse_tree.insert(
        "MyBucket".to_string(),
        ResourceAttributes {
            resource_type: "AWS::S3::Bucket".to_string(),
            condition: None,
            metadata: None,
            update_policy: None,
            deletion_policy: None,
            update_replace_policy: None,
            depends_on: vec![],
            properties,
        },
    );

    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };

    let result = ResourceInstruction::from(parse_tree, Schema::builtin(), &origins);
    let err = result.unwrap_err();
    assert!(err
        .to_string()
        .contains("is not a valid property for resource MyBucket"));
}

// --- Read-only property tests ---

fn template(yaml: &str) -> CloudformationParseTree {
    serde_yaml::from_str(yaml).unwrap()
}

const READ_ONLY_PROPERTIES: &str = r#"
Resources:
  Database:
    Type: AWS::RDS::DBCluster
    Properties:
      Engine: aurora-postgresql
      ReadEndpoint:
        Address: cluster-ro.example.com
  Gateway:
    Type: AWS::EC2::NatGateway
    Properties:
      EniId: eni-12345678
      SubnetId: subnet-12345678
"#;

#[test]
fn test_read_only_property_error() {
    for (resource, expected) in [
        (
            "Database",
            "ReadEndpoint is a read-only property of AWS::RDS::DBCluster and can't be set in a template. Remove it from resource Database, or use --drop-read-only-properties to remove read-only properties.",
        ),
        (
            "Gateway",
            "EniId is a read-only property of AWS::EC2::NatGateway and can't be set in a template. Remove it from resource Gateway, or use --drop-read-only-properties to remove read-only properties.",
        ),
    ] {
        let mut tree = template(READ_ONLY_PROPERTIES);
        tree.resources.retain(|name, _| name == resource);

        let err = CloudformationProgramIr::from(tree, Schema::builtin()).unwrap_err();
        assert_eq!(err.to_string(), expected);
    }
}

#[test]
fn test_drop_read_only_properties() {
    let mut tree = template(READ_ONLY_PROPERTIES);

    let warnings = drop_read_only_properties(&mut tree, Schema::builtin());

    assert_eq!(
        warnings,
        [
            "removed read-only property ReadEndpoint from resource Database of type AWS::RDS::DBCluster",
            "removed read-only property EniId from resource Gateway of type AWS::EC2::NatGateway",
        ]
    );
    let properties =
        |name: &str| -> Vec<String> { tree.resources[name].properties.keys().cloned().collect() };
    assert_eq!(properties("Database"), ["Engine"]);
    assert_eq!(properties("Gateway"), ["SubnetId"]);
    CloudformationProgramIr::from(tree, Schema::builtin()).unwrap();
}

#[test]
fn test_drop_read_only_properties_keeps_other_properties() {
    // BranchName is both a property and an attribute, NotAProperty is neither, and custom
    // resources accept any property, including one named like the Id attribute.
    let mut tree = template(
        r#"
Resources:
  Branch:
    Type: AWS::Amplify::Branch
    Properties:
      AppId: app
      BranchName: main
      NotAProperty: value
  Custom:
    Type: AWS::CloudFormation::CustomResource
    Properties:
      ServiceToken: arn:aws:lambda:us-east-1:123456789012:function:handler
      Id: my-id
"#,
    );

    let warnings = drop_read_only_properties(&mut tree, Schema::builtin());

    assert_eq!(warnings, Vec::<String>::new());
    assert_eq!(tree.resources["Branch"].properties.len(), 3);
    assert_eq!(tree.resources["Custom"].properties.len(), 2);

    let err = CloudformationProgramIr::from(tree, Schema::builtin()).unwrap_err();
    assert!(err
        .to_string()
        .contains("NotAProperty is not a valid property for resource Branch"));
}

// --- AWS::CloudFormation::CustomResource Tests ---

use crate::ir::resources::CFN_CUSTOM_RESOURCE;

#[test]
fn test_cfn_custom_resource_parses_as_custom() {
    let result = ResourceType::parse("AWS::CloudFormation::CustomResource").unwrap();
    assert_eq!(result, ResourceType::Custom(CFN_CUSTOM_RESOURCE.into()),);
}

#[test]
fn test_cfn_custom_resource_missing_service_token() {
    let mut properties = IndexMap::default();
    properties.insert(
        "DatabaseName".to_string(),
        ResourceValue::String("mydb".into()),
    );

    let mut parse_tree: IndexMap<String, ResourceAttributes, Hasher> = IndexMap::default();
    parse_tree.insert(
        "MyCustomResource".to_string(),
        ResourceAttributes {
            resource_type: "AWS::CloudFormation::CustomResource".to_string(),
            condition: None,
            metadata: None,
            update_policy: None,
            deletion_policy: None,
            update_replace_policy: None,
            depends_on: vec![],
            properties,
        },
    );

    let origins = ReferenceOrigins {
        origins: HashMap::default(),
    };

    let result = ResourceInstruction::from(parse_tree, Schema::builtin(), &origins);
    let err = result.unwrap_err();
    assert!(err
        .to_string()
        .contains("missing required ServiceToken property"));
}

#[test]
fn test_cfn_custom_resource_json_passthrough() {
    let mut properties = IndexMap::default();
    properties.insert(
        "ServiceToken".to_string(),
        ResourceValue::String("arn:aws:lambda:us-east-1:123456789:function:handler".into()),
    );
    properties.insert(
        "CustomProp".to_string(),
        ResourceValue::String("hello".into()),
    );
    properties.insert("NumberProp".to_string(), ResourceValue::Number(42));

    let mut parse_tree: IndexMap<String, ResourceAttributes, Hasher> = IndexMap::default();
    parse_tree.insert(
        "MyCustomResource".to_string(),
        ResourceAttributes {
            resource_type: "AWS::CloudFormation::CustomResource".to_string(),
            condition: None,
            metadata: None,
            update_policy: None,
            deletion_policy: None,
            update_replace_policy: None,
            depends_on: vec![],
            properties,
        },
    );

    let origins = ReferenceOrigins {
        origins: HashMap::from([(
            "MyCustomResource".to_string(),
            Origin::LogicalId {
                conditional: false,
                is_custom_resource: true,
            },
        )]),
    };

    let result = ResourceInstruction::from(parse_tree, Schema::builtin(), &origins).unwrap();
    assert_eq!(result[0].properties.len(), 3);
    assert!(result[0].properties.contains_key("ServiceToken"));
    assert!(result[0].properties.contains_key("CustomProp"));
    assert!(result[0].properties.contains_key("NumberProp"));
}

mod union_types {
    use std::borrow::Cow;

    use super::*;
    use crate::cdk::{ItemType, TypeUnion};
    use crate::Error;

    const VERSIONING: &str = "AWS::S3::Bucket.VersioningConfiguration";

    fn named(name: &'static str) -> TypeReference {
        TypeReference::Named(Cow::Borrowed(name))
    }

    fn list(item: TypeReference) -> TypeReference {
        TypeReference::List(ItemType::from(item))
    }

    fn union(members: Vec<TypeReference>) -> TypeReference {
        TypeReference::Union(TypeUnion::Vec(members))
    }

    fn json() -> TypeReference {
        TypeReference::Primitive(Primitive::Json)
    }

    fn object(entries: &[(&str, &str)]) -> ResourceValue {
        ResourceValue::Object(
            entries
                .iter()
                .map(|(k, v)| (k.to_string(), ResourceValue::String(v.to_string())))
                .collect(),
        )
    }

    fn translate(value_type: TypeReference, value: ResourceValue) -> Result<ResourceIr, Error> {
        let origins = ReferenceOrigins {
            origins: HashMap::default(),
        };
        ResourceTranslator {
            schema: Schema::builtin(),
            origins: &origins,
            value_type: Some(value_type),
        }
        .translate(value)
    }

    fn object_type(ir: ResourceIr) -> TypeReference {
        match ir {
            ResourceIr::Object(value_type, _) => value_type,
            other => panic!("expected an object, got {other:?}"),
        }
    }

    // Type history `[current, original]`: AWS CDK still exposes the original type.
    #[test]
    fn struct_replacing_json_is_translated_as_json() {
        let ir = translate(
            union(vec![named(VERSIONING), json()]),
            object(&[("Status", "Enabled")]),
        )
        .unwrap();
        assert_eq!(json(), object_type(ir));
    }

    #[test]
    fn json_replacing_struct_is_translated_as_the_struct() {
        let ir = translate(
            union(vec![json(), named(VERSIONING)]),
            object(&[("Status", "Enabled")]),
        )
        .unwrap();
        assert_eq!(named(VERSIONING), object_type(ir));
    }

    #[test]
    fn nested_union_is_resolved_per_value() {
        let value_type = union(vec![
            union(vec![TypeReference::Primitive(Primitive::String), json()]),
            json(),
        ]);
        let ir = translate(value_type.clone(), object(&[("maxDays", "90")])).unwrap();
        assert_eq!(json(), object_type(ir));

        let ir = translate(value_type, ResourceValue::String("text".into())).unwrap();
        assert_eq!(ResourceIr::String("text".into()), ir);
    }

    #[test]
    fn string_stays_text_when_a_member_holds_text() {
        // AWS::ControlTower::EnabledControl.EnabledControlParameter.Value
        let value_type = union(vec![
            list(json()),
            TypeReference::Primitive(Primitive::String),
            TypeReference::Primitive(Primitive::Number),
            json(),
            TypeReference::Primitive(Primitive::Boolean),
        ]);
        for text in ["text", "5", "true"] {
            let ir = translate(value_type.clone(), ResourceValue::String(text.into())).unwrap();
            assert_eq!(ResourceIr::String(text.into()), ir);
        }
    }

    #[test]
    fn string_is_parsed_when_no_member_holds_text() {
        let number = TypeReference::Primitive(Primitive::Number);
        let ir = translate(
            union(vec![number.clone(), number]),
            ResourceValue::String("5".into()),
        )
        .unwrap();
        assert_eq!(ResourceIr::Number(5), ir);
    }

    #[test]
    fn tags_are_translated_as_cfn_tag() {
        let ir = translate(
            union(vec![list(named("CfnTag")), list(json())]),
            ResourceValue::Array(vec![object(&[("Key", "k"), ("Value", "v")])]),
        )
        .unwrap();
        match ir {
            ResourceIr::Array(item_type, items) => {
                assert_eq!(named("CfnTag"), item_type);
                assert_eq!(named("CfnTag"), object_type(items[0].clone()));
            }
            other => panic!("expected an array, got {other:?}"),
        }
    }

    #[test]
    fn array_uses_the_list_member() {
        let ir = translate(
            union(vec![named(VERSIONING), list(named(VERSIONING))]),
            ResourceValue::Array(vec![object(&[("Status", "Enabled")])]),
        )
        .unwrap();
        assert!(matches!(ir, ResourceIr::Array(ref t, _) if *t == named(VERSIONING)));
    }

    // Alternative structs (SAM event sources): AWS CDK accepts every member.
    #[test]
    fn alternative_structs_are_matched_by_declared_keys() {
        let events = union(vec![
            named("AWS::Serverless::Function.SQSEvent"),
            named("AWS::Serverless::Function.ApiEvent"),
            named("AWS::Serverless::Function.ScheduleEvent"),
        ]);
        let ir = translate(
            events.clone(),
            object(&[("Queue", "arn"), ("BatchSize", "5")]),
        );
        assert_eq!(
            named("AWS::Serverless::Function.SQSEvent"),
            object_type(ir.unwrap())
        );

        let ir = translate(events, object(&[("Schedule", "rate(1 day)")]));
        assert_eq!(
            named("AWS::Serverless::Function.ScheduleEvent"),
            object_type(ir.unwrap())
        );
    }

    #[test]
    fn value_no_member_can_hold_is_an_error() {
        let error = translate(
            union(vec![TypeReference::Primitive(Primitive::Number)]),
            object(&[("Status", "Enabled")]),
        )
        .unwrap_err();
        assert!(error.to_string().starts_with("no member of"), "{error}");
    }
}
