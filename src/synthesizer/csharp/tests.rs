// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use std::borrow::Cow;
use std::str::FromStr;

use indexmap::IndexMap;

use crate::{
    cdk::{ItemType, Primitive, Schema, TypeReference, TypeUnion},
    code::CodeBuffer,
    ir::{
        conditions::ConditionIr, importer::ImportInstruction, outputs::OutputInstruction,
        resources::ResourceIr,
    },
    primitives::WrapperF64,
    synthesizer::ClassType,
};

use super::CsharpEmitter;

#[test]
fn test_fn_split() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Split(
        "-".into(),
        Box::new(ResourceIr::String("My-EC2-Instance".into())),
    );
    let result = resource_ir.emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_fn_split_other() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Split(
        "-".into(),
        Box::new(ResourceIr::Join(
            ",".to_string(),
            vec![
                ResourceIr::String("a".into()),
                ResourceIr::String("b".into()),
                ResourceIr::String("c".into()),
            ],
        )),
    );
    let result = resource_ir.emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_condition_ir_map() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let condition_ir = ConditionIr::Map(
        "ConditionIrMap".into(),
        Box::new(ConditionIr::Str("FirstLevelKey".into())),
        Box::new(ConditionIr::Str("SecondLevelKey".into())),
    );
    condition_ir.emit_csharp(&output, &schema, ClassType::Stack);
}

#[test]
fn test_condition_ir_split() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let condition_ir = ConditionIr::Split(
        "-".into(),
        Box::new(ConditionIr::Str("string-to-split".into())),
    );
    condition_ir.emit_csharp(&output, &schema, ClassType::Stack);
}

#[test]
fn test_alexa_org() {
    let import_instruction = ImportInstruction {
        organization: "Alexa".into(),
        service: Some("Ask".into()),
    };
    let result = import_instruction.to_csharp();
    assert_eq!("using Amazon.CDK.Alexa.Ask;", result.unwrap());
}

#[test]
fn test_resource_ir_double() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Double(WrapperF64::new(2.0));
    let result = resource_ir.emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_select() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Select(1, Box::new(ResourceIr::String("Not an array".into())));
    let result = resource_ir.emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_cidr() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Cidr(
        Box::new(ResourceIr::String("0.0.0.0".into())),
        Box::new(ResourceIr::String("16".into())),
        Box::new(ResourceIr::String("255.255.255.0".into())),
    );
    let result = resource_ir.emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_invalid_resource_object_structure() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Object(
        TypeReference::Union(TypeUnion::Static(&[])),
        IndexMap::default(),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    let expected = "Type reference Union(\n    Static(\n        [],\n    ),\n) not implemented for ResourceIr::Object";
    assert_eq!(expected, result.to_string());
}

#[test]
fn test_invalid_resource_object_primitive() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Object(
        TypeReference::Primitive(Primitive::String),
        IndexMap::default(),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    let expected =
        "Type reference Primitive(\n    String,\n) not implemented for ResourceIr::Object";
    assert_eq!(expected, result.to_string());
}

#[test]
fn test_invalid_organization() {
    let bad_org = "NotAws";
    let import_instruction = ImportInstruction {
        organization: bad_org.to_string(),
        service: Option::None,
    };
    let result = import_instruction.to_csharp().unwrap_err();
    let expected = format!("Expected organization to be AWS or Alexa. Found {bad_org}");
    assert_eq!(expected, result.to_string());
}

#[test]
fn test_resource_ir_select_idx_greater_than_list_len() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let named_type = TypeReference::Named("AWS::Service::Resource".into());
    let resource_ir = ResourceIr::Select(
        1,
        Box::new(ResourceIr::Array(
            TypeReference::List(ItemType::Boxed(Box::new(named_type))),
            vec![],
        )),
    );
    let result = resource_ir.emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_cidr_null_mask() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Cidr(
        Box::new(ResourceIr::String("0.0.0.0".into())),
        Box::new(ResourceIr::String("16".into())),
        Box::new(ResourceIr::Null),
    );
    let result = resource_ir.emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_output_instruction() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let output_instruction = OutputInstruction {
        name: "instruction".to_string(),
        export: Some(ResourceIr::Number(2)),
        value: ResourceIr::Number(2),
        condition: Option::None,
        description: Option::None,
    };
    let result = output_instruction.emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_array_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Array(
        TypeReference::Primitive(Primitive::Json),
        vec![ResourceIr::Object(
            TypeReference::Union(TypeUnion::Vec(Vec::new())),
            IndexMap::new(),
        )],
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_object_named_structure_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Object(
        TypeReference::Named("AWS::ACMPCA::CertificateAuthority.Subject".into()),
        IndexMap::from([(
            "map".into(),
            ResourceIr::Object(
                TypeReference::Union(TypeUnion::Vec(Vec::new())),
                IndexMap::new(),
            ),
        )]),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_object_primitive_structure_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Object(
        TypeReference::Primitive(Primitive::Json),
        IndexMap::from([(
            "map".into(),
            ResourceIr::Object(
                TypeReference::Union(TypeUnion::Vec(Vec::new())),
                IndexMap::new(),
            ),
        )]),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_object_map_structure_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Object(
        TypeReference::Map(ItemType::Boxed(Box::new(TypeReference::Primitive(
            Primitive::Json,
        )))),
        IndexMap::from([(
            "map".into(),
            ResourceIr::Object(
                TypeReference::Union(TypeUnion::Vec(Vec::new())),
                IndexMap::new(),
            ),
        )]),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_if_when_true_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::If(
        "if".into(),
        Box::new(ResourceIr::Object(
            TypeReference::Primitive(Primitive::Json),
            IndexMap::from([(
                "map".into(),
                ResourceIr::Object(
                    TypeReference::Union(TypeUnion::Vec(Vec::new())),
                    IndexMap::new(),
                ),
            )]),
        )),
        Box::new(ResourceIr::Null),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_if_when_false_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::If(
        "if".into(),
        Box::new(ResourceIr::Null),
        Box::new(ResourceIr::Object(
            TypeReference::Primitive(Primitive::Json),
            IndexMap::from([(
                "map".into(),
                ResourceIr::Object(
                    TypeReference::Union(TypeUnion::Vec(Vec::new())),
                    IndexMap::new(),
                ),
            )]),
        )),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_join_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Join(
        "-".into(),
        vec![ResourceIr::Object(
            TypeReference::Union(TypeUnion::Vec(Vec::new())),
            IndexMap::new(),
        )],
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_split_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Split(
        "-".into(),
        Box::new(ResourceIr::Object(
            TypeReference::Union(TypeUnion::Vec(Vec::new())),
            IndexMap::new(),
        )),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_sub_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Sub(vec![ResourceIr::Object(
        TypeReference::Union(TypeUnion::Vec(Vec::new())),
        IndexMap::new(),
    )]);
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_map_top_level_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Map(
        "map".into(),
        Box::new(ResourceIr::Object(
            TypeReference::Union(TypeUnion::Vec(Vec::new())),
            IndexMap::new(),
        )),
        Box::new(ResourceIr::Null),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_map_second_level_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Map(
        "map".into(),
        Box::new(ResourceIr::Null),
        Box::new(ResourceIr::Object(
            TypeReference::Union(TypeUnion::Vec(Vec::new())),
            IndexMap::new(),
        )),
    );
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_base64_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Base64(Box::new(ResourceIr::Object(
        TypeReference::Union(TypeUnion::Vec(Vec::new())),
        IndexMap::new(),
    )));
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_import_value_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::ImportValue(Box::new(ResourceIr::Object(
        TypeReference::Union(TypeUnion::Vec(Vec::new())),
        IndexMap::new(),
    )));
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_get_azs_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::GetAZs(Box::new(ResourceIr::Object(
        TypeReference::Union(TypeUnion::Vec(Vec::new())),
        IndexMap::new(),
    )));
    let result = resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Vec(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
}

// Class type integration tests
use crate::ir::CloudformationProgramIr;
use crate::CloudformationParseTree;

const SIMPLE_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Description": "Test template",
    "Resources": {
        "MyBucket": {
            "Type": "AWS::S3::Bucket",
            "Properties": {
                "BucketName": {"Fn::Sub": "${AWS::StackName}-bucket"}
            }
        }
    }
}"#;

#[test]
fn test_class_type_stack_mode() {
    let cfn: CloudformationParseTree = serde_json::from_str(SIMPLE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("public class TestStack : Stack"),
        "Should extend Stack"
    );
    assert!(
        code.contains("public class TestStackProps : StackProps"),
        "Props should extend StackProps"
    );
    assert!(
        code.contains(": base(scope, id, props)"),
        "Should call base with props"
    );
    assert!(
        code.contains("StackName"),
        "Should use StackName for pseudo-params"
    );
}

#[test]
fn test_class_type_construct_mode() {
    let cfn: CloudformationParseTree = serde_json::from_str(SIMPLE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("public class TestConstruct : Construct"),
        "Should extend Construct"
    );
    assert!(
        !code.contains("public class TestConstructProps : StackProps"),
        "Props should NOT extend StackProps"
    );
    assert!(
        code.contains(": base(scope, id)"),
        "Should call base without props"
    );
    assert!(
        code.contains("Stack.Of(this).StackName"),
        "Should use Stack.Of(this) for pseudo-params"
    );
}

const TEMPLATE_WITH_TRANSFORM: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Transform": "AWS::Serverless-2016-10-31",
    "Resources": {
        "MyBucket": {
            "Type": "AWS::S3::Bucket"
        }
    }
}"#;

#[test]
fn test_add_transform_stack_mode() {
    let cfn: CloudformationParseTree = serde_json::from_str(TEMPLATE_WITH_TRANSFORM).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("AddTransform(\"AWS::Serverless-2016-10-31\");"),
        "Stack mode should use AddTransform directly"
    );
    assert!(
        !code.contains("Stack.Of(this).AddTransform"),
        "Stack mode should NOT use Stack.Of(this)"
    );
}

#[test]
fn test_add_transform_construct_mode() {
    let cfn: CloudformationParseTree = serde_json::from_str(TEMPLATE_WITH_TRANSFORM).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("Stack.Of(this).AddTransform(\"AWS::Serverless-2016-10-31\");"),
        "Construct mode should use Stack.Of(this).AddTransform"
    );
}

#[test]
fn test_class_type_default_is_stack() {
    let cfn: CloudformationParseTree = serde_json::from_str(SIMPLE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::default())
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains(": Stack"), "Default should extend Stack");
}

#[test]
fn test_class_type_from_str_valid() {
    assert_eq!(ClassType::from_str("stack").unwrap(), ClassType::Stack);
    assert_eq!(
        ClassType::from_str("construct").unwrap(),
        ClassType::Construct
    );
}

#[test]
fn test_class_type_from_str_invalid() {
    let result = ClassType::from_str("invalid");
    assert!(result.is_err());
    assert_eq!(
        result.unwrap_err(),
        "Invalid class type: 'invalid'. Expected 'stack' or 'construct'"
    );
}

const TEMPLATE_WITH_PARAMS: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Parameters": {
        "BucketName": {
            "Type": "String",
            "Default": "my-bucket"
        },
        "EnableVersioning": {
            "Type": "String",
            "Default": "false"
        }
    },
    "Resources": {
        "MyBucket": {
            "Type": "AWS::S3::Bucket",
            "Properties": {
                "BucketName": {"Ref": "BucketName"}
            }
        }
    }
}"#;

#[test]
fn test_construct_mode_with_props() {
    let cfn: CloudformationParseTree = serde_json::from_str(TEMPLATE_WITH_PARAMS).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // Should extend Construct
    assert!(
        code.contains("public class TestConstruct : Construct"),
        "Should extend Construct"
    );

    // Should have props with parameters
    assert!(
        code.contains("BucketName"),
        "Should have BucketName parameter"
    );
    assert!(
        code.contains("EnableVersioning"),
        "Should have EnableVersioning parameter"
    );

    // Should call base without props
    assert!(
        code.contains(": base(scope, id)"),
        "Should call base without props"
    );

    // Props should NOT extend StackProps
    assert!(
        !code.contains("TestConstructProps : StackProps"),
        "Construct props should NOT extend StackProps"
    );
}

#[test]
fn test_stack_mode_with_props() {
    let cfn: CloudformationParseTree = serde_json::from_str(TEMPLATE_WITH_PARAMS).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // Should extend Stack
    assert!(
        code.contains("public class TestStack : Stack"),
        "Should extend Stack"
    );

    // Should have props with parameters
    assert!(
        code.contains("BucketName"),
        "Should have BucketName parameter"
    );
    assert!(
        code.contains("EnableVersioning"),
        "Should have EnableVersioning parameter"
    );

    // Should call base with props
    assert!(
        code.contains(": base(scope, id, props)"),
        "Should call base with props"
    );

    // Props should extend StackProps
    assert!(
        code.contains("TestStackProps : StackProps"),
        "Stack props should extend StackProps"
    );
}

// --- Custom Resource Tests ---

const CUSTOM_RESOURCE_METADATA_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Resources": {
        "MyCustomResource": {
            "Type": "Custom::Setup",
            "Metadata": {
                "CostCenter": "12345",
                "Environment": "production"
            },
            "Properties": {
                "ServiceToken": "arn:aws:lambda:us-east-1:123456789:function:handler"
            }
        }
    }
}"#;

#[test]
fn test_custom_resource_metadata() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_METADATA_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("myCustomResource.CfnOptions.Metadata ="));
}

const CUSTOM_RESOURCE_UPDATE_POLICY_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Resources": {
        "MyCustomResource": {
            "Type": "Custom::Setup",
            "UpdatePolicy": {
                "AutoScalingRollingUpdate": {
                    "MinInstancesInService": 1
                }
            },
            "Properties": {
                "ServiceToken": "arn:aws:lambda:us-east-1:123456789:function:handler"
            }
        }
    }
}"#;

#[test]
fn test_custom_resource_update_policy() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_UPDATE_POLICY_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("myCustomResource.AddOverride(\"UpdatePolicy\""));
    assert!(!code.contains("myCustomResource.CfnOptions.UpdatePolicy ="));
}

// --- AWS::CloudFormation::CustomResource Tests ---

const CFN_CUSTOM_RESOURCE_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Resources": {
        "BackingLambda": {
            "Type": "AWS::Lambda::Function",
            "Properties": {
                "Runtime": "python3.9",
                "Handler": "index.handler",
                "Role": "arn:aws:iam::123456789:role/role",
                "Code": { "S3Bucket": "bucket", "S3Key": "key.zip" }
            }
        },
        "MyCustomResource": {
            "Type": "AWS::CloudFormation::CustomResource",
            "Properties": {
                "ServiceToken": { "Fn::GetAtt": ["BackingLambda", "Arn"] },
                "DatabaseName": "mydb"
            }
        },
        "ConsumerLambda": {
            "Type": "AWS::Lambda::Function",
            "Properties": {
                "Runtime": "python3.9",
                "Handler": "index.handler",
                "Role": "arn:aws:iam::123456789:role/role",
                "Code": { "S3Bucket": "bucket", "S3Key": "key.zip" },
                "Environment": {
                    "Variables": {
                        "RESULT": { "Fn::GetAtt": ["MyCustomResource", "Endpoint"] }
                    }
                }
            }
        }
    }
}"#;

#[test]
fn test_cfn_custom_resource_no_type_override() {
    let cfn: CloudformationParseTree = serde_json::from_str(CFN_CUSTOM_RESOURCE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code
        .contains("new CfnCustomResource(this, \"MyCustomResource\", new CfnCustomResourceProps"));
    assert!(code.contains("AddPropertyOverride(\"DatabaseName\","));
    assert!(!code.contains("AddOverride(\"Type\","));
    assert!(!code.contains("Amazon.CDK.AWS.CloudFormation"));
    assert!(code.contains("myCustomResource.GetAtt(\"Endpoint\").ToString()"));
}

const PARAMETER_LOGICAL_IDS_TEMPLATE: &str = r#"{
    "Parameters": {
        "SSHKeyName": { "Type": "AWS::EC2::KeyPair::KeyName", "Default": "my-key" },
        "DBPassword": { "Type": "String", "NoEcho": "true", "Default": "secret" }
    },
    "Resources": {
        "Instance": {
            "Type": "AWS::EC2::Instance",
            "Properties": {
                "KeyName": { "Ref": "SSHKeyName" }
            }
        }
    }
}"#;

#[test]
fn test_cfn_parameter_keeps_logical_id() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(PARAMETER_LOGICAL_IDS_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("props.SshKeyName = new CfnParameter(this, \"SSHKeyName\","),
        "unexpected output:\n{code}"
    );
    assert!(
        code.contains("props.DbPassword = new CfnParameter(this, \"DBPassword\","),
        "unexpected output:\n{code}"
    );
}

fn rendered(output: CodeBuffer) -> String {
    let mut bytes = Vec::new();
    output.write(&mut bytes).unwrap();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn test_resource_ir_string_escapes_quotes_and_backslashes() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::String(r#"say "hi" C:\temp"#.into());
    resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap();
    assert_eq!(rendered(output), r#""say \"hi\" C:\\temp""#);
}

#[test]
fn test_resource_ir_multiline_string_doubles_quotes() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::String("echo \"a\"\necho b".into());
    resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap();
    assert_eq!(rendered(output), "@\"echo \"\"a\"\"\necho b\"");
}

#[test]
fn test_resource_ir_sub_escapes_literals() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Sub(vec![ResourceIr::String("{\"k\": \"v\"}\nnext".into())]);
    resource_ir
        .emit_csharp(&output, &schema, ClassType::Stack)
        .unwrap();
    assert_eq!(rendered(output), r#"$"{{\"k\": \"v\"}}\nnext""#);
}

#[test]
fn test_condition_ir_str_escapes_quotes() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    ConditionIr::Str(r#"a"b"#.into()).emit_csharp(&output, &schema, ClassType::Stack);
    assert_eq!(rendered(output), r#""a\"b""#);
}

#[test]
fn test_condition_ir_split_emits_a_string_literal() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    ConditionIr::Split("-".into(), Box::new(ConditionIr::Str("a-b".into()))).emit_csharp(
        &output,
        &schema,
        ClassType::Stack,
    );
    assert_eq!(rendered(output), r#""a-b".Split("-")"#);
}

#[test]
fn test_split_separators_are_string_literals() {
    let schema = Cow::Borrowed(Schema::builtin());
    for (sep, literal) in [
        (",", r#"",""#),
        ("::", r#""::""#),
        ("'", r#""'""#),
        ("\"", r#""\"""#),
        ("\\", r#""\\""#),
        ("\n", r#""\n""#),
        // `str::escape_debug` would write this one as `\u{200b}`, which is not valid C#.
        ("\u{200b}", "\"\u{200b}\""),
    ] {
        let output = CodeBuffer::default();
        ResourceIr::Split(sep.into(), Box::new(ResourceIr::String("a".into())))
            .emit_csharp(&output, &schema, ClassType::Stack)
            .unwrap();
        assert_eq!(rendered(output), format!(r#""a".Split({literal})"#));

        let output = CodeBuffer::default();
        ResourceIr::Split(sep.into(), Box::new(ResourceIr::Null))
            .emit_csharp(&output, &schema, ClassType::Stack)
            .unwrap();
        assert_eq!(rendered(output), format!("Fn.Split({literal}, null)"));

        let output = CodeBuffer::default();
        ConditionIr::Split(sep.into(), Box::new(ConditionIr::Str("a".into()))).emit_csharp(
            &output,
            &schema,
            ClassType::Stack,
        );
        assert_eq!(rendered(output), format!(r#""a".Split({literal})"#));

        let output = CodeBuffer::default();
        ConditionIr::Split(sep.into(), Box::new(ConditionIr::Condition("Other".into())))
            .emit_csharp(&output, &schema, ClassType::Stack);
        assert_eq!(rendered(output), format!("Fn.Split({literal}, other)"));
    }
}

#[test]
fn test_strings_do_not_use_rust_unicode_escapes() {
    let template = serde_json::json!({
        "Parameters": {
            "Name": { "Type": "String", "Default": "a\u{200b}b" },
            "Names": { "Type": "CommaDelimitedList", "Default": "c\u{200b}d,e" }
        },
        "Resources": {
            "Topic": {
                "Type": "AWS::SNS::Topic",
                "Properties": {
                    "TopicName": { "Ref": "Name" },
                    "DisplayName": { "Fn::Join": ["\u{200b}", [{ "Ref": "Name" }, "x"]] }
                }
            }
        },
        "Outputs": {
            "TopicName": {
                "Description": "f\u{200b}g",
                "Value": { "Ref": "Topic" },
                "Export": { "Name": "topic-name" }
            }
        }
    });
    let cfn: CloudformationParseTree = serde_json::from_value(template).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();
    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(!code.contains("\\u{"), "{code}");
    for expected in [
        "\"a\u{200b}b\"",
        "\"c\u{200b}d\"",
        "string.Join(\"\u{200b}\", ",
        "Description = \"f\u{200b}g\",",
    ] {
        assert!(code.contains(expected), "missing {expected:?} in {code}");
    }
}

const REGULAR_RESOURCE_CFN_OPTIONS_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Resources": {
        "Queue": {
            "Type": "AWS::SQS::Queue",
            "DeletionPolicy": "RetainExceptOnCreate",
            "Properties": {
                "QueueName": "demo"
            }
        },
        "Bucket": {
            "Type": "AWS::S3::Bucket",
            "DeletionPolicy": "Delete",
            "Metadata": {
                "CostCenter": 1337
            },
            "DependsOn": ["Queue"],
            "Properties": {
                "BucketName": "demo-bucket"
            }
        }
    }
}"#;

#[test]
fn test_regular_resource_cfn_options() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(REGULAR_RESOURCE_CFN_OPTIONS_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains(
            "queue.CfnOptions.DeletionPolicy = CfnDeletionPolicy.RETAIN_EXCEPT_ON_CREATE;"
        ),
        "queue deletion policy should be on CfnOptions:\n{code}"
    );
    assert!(
        code.contains("bucket.CfnOptions.DeletionPolicy = CfnDeletionPolicy.DELETE;"),
        "bucket deletion policy should be on CfnOptions:\n{code}"
    );
    assert!(
        code.contains("bucket.CfnOptions.Metadata ="),
        "bucket metadata should be on CfnOptions:\n{code}"
    );
    assert!(
        code.contains("bucket.AddDependency(queue);"),
        "bucket should depend on queue:\n{code}"
    );
}

const REGULAR_RESOURCE_UPDATE_POLICY_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Resources": {
        "ASG": {
            "Type": "AWS::AutoScaling::AutoScalingGroup",
            "UpdatePolicy": {
                "AutoScalingRollingUpdate": {
                    "MinInstancesInService": 1
                }
            },
            "Properties": {
                "MaxSize": "2",
                "MinSize": "1"
            }
        }
    }
}"#;

#[test]
fn test_regular_resource_update_policy() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(REGULAR_RESOURCE_UPDATE_POLICY_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("asg.AddOverride(\"UpdatePolicy\""),
        "regular resource update policy should use AddOverride:\n{code}"
    );
    assert!(
        !code.contains("asg.CfnOptions.UpdatePolicy ="),
        "UpdatePolicy must not be assigned on CfnOptions:\n{code}"
    );
}

const PARAMETER_CONSTRAINTS_TEMPLATE: &str = r#"{
    "Parameters": {
        "KeyName": {
            "Type": "AWS::EC2::KeyPair::KeyName",
            "Default": "my-key",
            "AllowedValues": ["it's", "other"],
            "AllowedPattern": "^[\\w'\"-]+$",
            "ConstraintDescription": "don't use \"quotes\"",
            "MinLength": "1",
            "MaxLength": "255"
        },
        "Port": {
            "Type": "Number",
            "NoEcho": "true",
            "Default": "5432",
            "MinValue": "01024",
            "MaxValue": "4294967294"
        }
    },
    "Resources": {
        "Instance": {
            "Type": "AWS::EC2::Instance",
            "Properties": {
                "KeyName": { "Ref": "KeyName" }
            }
        }
    }
}"#;

#[test]
fn test_cfn_parameter_keeps_constraints() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(PARAMETER_CONSTRAINTS_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("csharp", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    for expected in [
        "AllowedValues = new [] { \"it's\", \"other\" },",
        "AllowedPattern = \"^[\\\\w'\\\"-]+$\",",
        "ConstraintDescription = \"don't use \\\"quotes\\\"\",",
        "MinLength = 1,",
        "MaxLength = 255,",
        "MinValue = 1024,",
        "MaxValue = 4294967294,",
    ] {
        assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
    }
}
