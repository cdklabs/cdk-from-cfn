// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use indexmap::IndexMap;

use super::*;

use std::borrow::Cow;
use std::str::FromStr;

use crate::cdk::{Schema, TypeUnion};
use crate::code::CodeBuffer;
use crate::ir::importer::ImportInstruction;
use crate::ir::resources::ResourceIr;
use crate::primitives::WrapperF64;

#[test]
fn test_invalid_organization() {
    let bad_org = "NotAws";
    let import_instruction = ImportInstruction {
        organization: bad_org.to_string(),
        service: Option::None,
    };
    let result = import_instruction.to_java_import().unwrap_err();
    let expected = format!("Expected organization to be AWS or Alexa. Found {bad_org}");
    assert_eq!(expected, result.to_string());
}

#[test]
fn test_alexa_organization() {
    let import_instruction = ImportInstruction {
        organization: "Alexa".to_string(),
        service: Some("service".to_string()),
    };
    let result = import_instruction.to_java_import();
    assert_eq!(
        "import software.amazon.awscdk.alexa.service.*;",
        result.unwrap()
    );
}

#[test]
fn test_resource_ir_bool() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Bool(true);
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_number() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Number(10);
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_double() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Double(WrapperF64::new(2.0));
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_string_escapes_double_quotes() {
    // Values like the CFN::Init metadata in issue #615 contain embedded double
    // quotes (e.g. `'{ "Namespace": "EFS" }'`). Java string literals must escape
    // those quotes, or the generated source fails to compile with "unclosed
    // string literal".
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::String(r#"say "hello""#.to_string());
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());

    let mut bytes = Vec::new();
    output.write(&mut bytes).unwrap();
    let code = String::from_utf8(bytes).unwrap();

    assert_eq!(
        code, "\"say \\\"hello\\\"\"",
        "double quotes inside string literals must be escaped, got invalid Java: {code}"
    );
}

#[test]
fn test_resource_ir_sub_escapes_double_quotes() {
    // The literal parts of an Fn::Sub are emitted the same way as plain
    // strings and need the same escaping, or the generated source fails to
    // compile with "unclosed string literal".
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Sub(vec![ResourceIr::String(r#"say "hello""#.to_string())]);
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());

    let mut bytes = Vec::new();
    output.write(&mut bytes).unwrap();
    let code = String::from_utf8(bytes).unwrap();

    assert_eq!(
        code, "\"say \\\"hello\\\"\"",
        "double quotes inside Fn::Sub string literals must be escaped, got invalid Java: {code}"
    );
}

const QUOTED_VALUES_TEMPLATE: &str = r#"{
    "Parameters": {
        "KeyName": {
            "Type": "AWS::EC2::KeyPair::KeyName",
            "Default": "the \"default\" key"
        },
        "DataPath": { "Type": "String", "Default": "C:\\data" },
        "Stage": { "Type": "String" }
    },
    "Mappings": {
        "Names": {
            "Prod\"1": { "Label": "it's\u00a0\"prod\"", "Tags": ["a\"b", "c\\d"] }
        }
    },
    "Conditions": {
        "IsProd": { "Fn::Equals": [{ "Ref": "Stage" }, "prod"] },
        "IsFirst": {
            "Fn::Equals": [{ "Fn::Select": [0, { "Fn::Split": ["\"", "x\"y"] }] }, { "Ref": "Stage" }]
        }
    },
    "Resources": {
        "Bucket": {
            "Type": "AWS::S3::Bucket",
            "Condition": "IsProd",
            "Metadata": { "we\"ird": "1" }
        },
        "Queue": {
            "Type": "AWS::SQS::Queue",
            "Properties": {
                "QueueName": { "Fn::Join": ["\u00a0", ["a", "b"]] },
                "RedrivePolicy": { "max\"Receive": 3 },
                "Tags": [{ "Key": "Name", "Value": { "Fn::Select": [1, { "Fn::Split": ["-", "my-queue"] }] } }]
            }
        },
        "Custom": {
            "Type": "Custom::Thing",
            "Metadata": { "me\"ta": "1" },
            "Properties": {
                "ServiceToken": "arn:aws:lambda:us-east-1:123456789012:function:f",
                "we\"ird": "1",
                "Parts": { "Fn::Split": ["\\", { "Ref": "Stage" }] }
            }
        },
        "ProdCustom": {
            "Type": "Custom::Thing",
            "Condition": "IsProd",
            "Properties": { "ServiceToken": "arn:aws:lambda:us-east-1:123456789012:function:f" }
        }
    },
    "Outputs": {
        "Attr": {
            "Value": { "Fn::GetAtt": ["Custom", "it\"s"] },
            "Description": "The \"Custom\" thing\nin C:\\x"
        },
        "ProdAttr": { "Value": { "Fn::GetAtt": ["ProdCustom", "it\"s"] } }
    }
}"#;

#[test]
fn test_quotes_in_template_strings_are_escaped() {
    let cfn: CloudformationParseTree = serde_json::from_str(QUOTED_VALUES_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    for expected in [
        r#".defaultValue("the \"default\" key")"#,
        r#": "C:\\data";"#,
        "names.setValue(\"Prod\\\"1\", \"Label\", \"it's\u{a0}\\\"prod\\\"\");",
        r#"names.setValue("Prod\"1", "Tags", Arrays.asList("a\"b", "c\\d"));"#,
        r#"Fn.select(0, Arrays.asList("x\"y".split("\"")))"#,
        r#"_bucket.addMetadata("we\"ird", "1")"#,
        "String.join(\"\u{a0}\",",
        r#"Map.of("max\"Receive", 3)"#,
        r#"Fn.select(1, Fn.split("-", "my-queue"))"#,
        r#"custom.addPropertyOverride("we\"ird", "1");"#,
        r#"custom.addPropertyOverride("Parts", Fn.split("\\", stage));"#,
        r#"custom.addMetadata("me\"ta", "1");"#,
        r#"custom.getAtt("it\"s")"#,
        r#"prodCustom.get().getAtt("it\"s")"#,
        r#".description("The \"Custom\" thing\nin C:\\x")"#,
    ] {
        assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
    }
}

#[test]
fn test_tag_value_resource_ir_bool() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Bool(true);
    let result = emit_tag_value(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

#[test]
fn test_tag_value_resource_ir_double() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Double(WrapperF64::new(2.0));
    let result = emit_tag_value(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

#[test]
fn test_tag_value_resource_ir_number() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Number(10);
    let result = emit_tag_value(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_object_type_reference_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Object(
        TypeReference::Union(TypeUnion::Static(&[])),
        IndexMap::new(),
    );
    let result = emit_tag_value(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    )
    .unwrap_err();
    assert_eq!(
        "Type reference Union(\n    Static(\n        [],\n    ),\n) not implemented for ResourceIr::Object",
        result.to_string(),
    );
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
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_split_non_string() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Split("-".to_string(), Box::new(ResourceIr::Null));
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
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
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_cidr_string_mask() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Cidr(
        Box::new(ResourceIr::String("0.0.0.0".into())),
        Box::new(ResourceIr::String("16".into())),
        Box::new(ResourceIr::String("255.255.255.0".into())),
    );
    let result = emit_java(
        resource_ir,
        &output,
        Option::None,
        &schema,
        ClassType::Stack,
    );
    assert_eq!((), result.unwrap());
}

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
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("class TestStack extends Stack"),
        "Should extend Stack"
    );
    assert!(
        code.contains("this.getStackName()"),
        "Should use this.getStackName() for pseudo-params"
    );
}

#[test]
fn test_class_type_construct_mode() {
    let cfn: CloudformationParseTree = serde_json::from_str(SIMPLE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("class TestConstruct extends Construct"),
        "Should extend Construct"
    );
    assert!(
        code.contains("super(scope, id);"),
        "Should call super without props"
    );
    assert!(
        code.contains("Stack.of(this).getStackName()"),
        "Should use Stack.of(this) for pseudo-params"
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
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("this.addTransform(\"AWS::Serverless-2016-10-31\")"),
        "Stack mode should use this.addTransform"
    );
}

#[test]
fn test_add_transform_construct_mode() {
    let cfn: CloudformationParseTree = serde_json::from_str(TEMPLATE_WITH_TRANSFORM).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("Stack.of(this).addTransform(\"AWS::Serverless-2016-10-31\")"),
        "Construct mode should use Stack.of(this).addTransform"
    );
}

#[test]
fn test_class_type_default_is_stack() {
    let cfn: CloudformationParseTree = serde_json::from_str(SIMPLE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::default())
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("extends Stack"),
        "Default should extend Stack"
    );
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
    ir.synthesize("java", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // Should extend Construct
    assert!(
        code.contains("class TestConstruct extends Construct"),
        "Should extend Construct"
    );

    // Should have no-args constructor that delegates
    assert!(
        code.contains("public TestConstruct(final Construct scope, final String id) {"),
        "Should have no-args constructor"
    );
    assert!(
        code.contains("this(scope, id, null, null);"),
        "No-args constructor should delegate with nulls for each prop"
    );

    // Should have constructor with props
    assert!(
        code.contains("public TestConstruct(final Construct scope, final String id,"),
        "Should have props constructor signature"
    );
    assert!(
        code.contains("String bucketName"),
        "Should have bucketName parameter"
    );
    assert!(
        code.contains("String enableVersioning"),
        "Should have enableVersioning parameter"
    );

    // Props constructor should call super(scope, id) without StackProps
    let super_calls: Vec<_> = code.match_indices("super(scope, id);").collect();
    assert!(
        !super_calls.is_empty(),
        "Props constructor should call super(scope, id)"
    );
}

#[test]
fn test_stack_mode_with_props() {
    let cfn: CloudformationParseTree = serde_json::from_str(TEMPLATE_WITH_PARAMS).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // Should extend Stack
    assert!(
        code.contains("class TestStack extends Stack"),
        "Should extend Stack"
    );

    // Should have StackProps in constructor
    assert!(
        code.contains("final StackProps props"),
        "Stack mode should have StackProps parameter"
    );

    // Should call super with props
    assert!(
        code.contains("super(scope, id, props);"),
        "Stack mode should call super with props"
    );
}

#[test]
fn test_cfn_parameter_description() {
    let cfn: CloudformationParseTree = serde_json::from_str(
        r#"{
            "Parameters": {
                "Password": {
                    "Type": "String",
                    "Default": "secret",
                    "NoEcho": "true",
                    "Description": "The \"admin\" password"
                },
                "Vpc": {
                    "Type": "AWS::EC2::VPC::Id",
                    "Default": "",
                    "Description": "VPC to use"
                }
            },
            "Resources": {
                "Bucket": { "Type": "AWS::S3::Bucket" }
            }
        }"#,
    )
    .unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains(".description(\"The \\\"admin\\\" password\")"),
        "CfnParameter should keep the escaped description:\n{code}"
    );
    assert!(
        code.contains(".description(\"VPC to use\")"),
        "AWS-typed CfnParameter should have a description:\n{code}"
    );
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
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains(": CfnParameter.Builder.create(this, \"SSHKeyName\")"),
        "unexpected output:\n{code}"
    );
    assert!(
        code.contains(": CfnParameter.Builder.create(this, \"DBPassword\")"),
        "unexpected output:\n{code}"
    );
}

// --- Custom Resource Tests ---

const CUSTOM_RESOURCE_BASIC_TEMPLATE: &str = r#"{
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
            "Type": "Custom::DatabaseSetup",
            "DeletionPolicy": "Retain",
            "DependsOn": ["BackingLambda"],
            "Properties": {
                "ServiceToken": { "Fn::GetAtt": ["BackingLambda", "Arn"] },
                "DatabaseName": "mydb",
                "TableCount": 5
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
                        "DB_ENDPOINT": { "Fn::GetAtt": ["MyCustomResource", "Endpoint"] }
                    }
                }
            }
        }
    }
}"#;

#[test]
fn test_custom_resource_basic() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_BASIC_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("CfnCustomResource myCustomResource = CfnCustomResource.Builder.create(this, \"MyCustomResource\")"));
    assert!(code.contains(".serviceToken(backingLambda.getAttrArn())"));
    assert!(code.contains(".build();"));
    assert!(code.contains("myCustomResource.addOverride(\"Type\", \"Custom::DatabaseSetup\")"));
    assert!(code.contains("myCustomResource.addPropertyOverride(\"DatabaseName\","));
    assert!(code.contains("myCustomResource.addPropertyOverride(\"TableCount\","));
    assert!(!code.contains("addPropertyOverride(\"ServiceToken\""));
}

#[test]
fn test_custom_resource_deletion_policy() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_BASIC_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code
        .contains("myCustomResource.getCfnOptions().setDeletionPolicy(CfnDeletionPolicy.RETAIN)"));
}

#[test]
fn test_custom_resource_depends_on() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_BASIC_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("myCustomResource.addDependency(backingLambda)"));
}

#[test]
fn test_custom_resource_getatt_uses_dynamic_lookup() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_BASIC_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // Custom resource GetAtt should use dynamic getAtt().toString()
    assert!(code.contains("myCustomResource.getAtt(\"Endpoint\").toString()"));
    // Standard resource GetAtt should use typed accessor
    assert!(code.contains("backingLambda.getAttrArn()"));
}

const CUSTOM_RESOURCE_CONDITIONAL_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Conditions": {
        "IsProduction": { "Fn::Equals": ["prod", "prod"] }
    },
    "Resources": {
        "MyCustomResource": {
            "Type": "Custom::Setup",
            "Condition": "IsProduction",
            "Properties": {
                "ServiceToken": "arn:aws:lambda:us-east-1:123456789:function:handler"
            }
        }
    }
}"#;

#[test]
fn test_custom_resource_conditional() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_CONDITIONAL_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("Optional<CfnCustomResource>"));
    assert!(code.contains("Optional.of(CfnCustomResource.Builder.create("));
    assert!(code.contains("Optional.empty()"));
}

const CUSTOM_RESOURCE_DELETE_POLICY_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Resources": {
        "MyCustomResource": {
            "Type": "Custom::Cleanup",
            "DeletionPolicy": "Delete",
            "Properties": {
                "ServiceToken": "arn:aws:lambda:us-east-1:123456789:function:handler"
            }
        }
    }
}"#;

#[test]
fn test_custom_resource_deletion_policy_delete() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_DELETE_POLICY_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code
        .contains("myCustomResource.getCfnOptions().setDeletionPolicy(CfnDeletionPolicy.DELETE)"));
}

const CUSTOM_RESOURCE_RETAIN_EXCEPT_ON_CREATE_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Resources": {
        "MyCustomResource": {
            "Type": "Custom::Cleanup",
            "DeletionPolicy": "RetainExceptOnCreate",
            "Properties": {
                "ServiceToken": "arn:aws:lambda:us-east-1:123456789:function:handler"
            }
        }
    }
}"#;

#[test]
fn test_custom_resource_deletion_policy_retain_except_on_create() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_RETAIN_EXCEPT_ON_CREATE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains(
        "myCustomResource.getCfnOptions().setDeletionPolicy(CfnDeletionPolicy.RETAIN_EXCEPT_ON_CREATE)"
    ));
}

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
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("myCustomResource.addMetadata(\"CostCenter\","));
    assert!(code.contains("myCustomResource.addMetadata(\"Environment\","));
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
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains(
            "myCustomResource.addOverride(\"UpdatePolicy\", Map.of(\"AutoScalingRollingUpdate\""
        ),
        "got:\n{code}"
    );
    assert!(!code.contains("setUpdatePolicy("), "got:\n{code}");
}

#[test]
fn test_custom_resource_construct_mode() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CUSTOM_RESOURCE_BASIC_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("class TestConstruct extends Construct"));
    assert!(code.contains("CfnCustomResource myCustomResource = CfnCustomResource.Builder.create(this, \"MyCustomResource\")"));
}

#[test]
fn test_emit_reference_custom_resource_getatt() {
    let reference = Reference::new(
        "MyCustom",
        Origin::GetAttribute {
            attribute: "Endpoint".to_string(),
            conditional: false,
            is_custom_resource: true,
        },
    );
    let result = emit_reference(reference, ClassType::Stack);
    assert_eq!(result, "myCustom.getAtt(\"Endpoint\").toString()");
}

#[test]
fn test_emit_reference_custom_resource_getatt_conditional() {
    let reference = Reference::new(
        "MyCustom",
        Origin::GetAttribute {
            attribute: "Endpoint".to_string(),
            conditional: true,
            is_custom_resource: true,
        },
    );
    let result = emit_reference(reference, ClassType::Stack);
    assert!(
        result.contains("myCustom.isPresent() ? myCustom.get().getAtt(\"Endpoint\").toString()")
    );
    assert!(result.contains("Optional.empty()"));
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
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("CfnCustomResource myCustomResource = CfnCustomResource.Builder.create(this, \"MyCustomResource\")"));
    assert!(code.contains(".serviceToken(backingLambda.getAttrArn())"));
    assert!(code.contains("myCustomResource.addPropertyOverride(\"DatabaseName\","));
    assert!(!code.contains("addOverride(\"Type\","));
    assert!(!code.contains("aws.cloudformation"));
    assert!(code.contains("myCustomResource.getAtt(\"Endpoint\").toString()"));
}

const CONDITIONAL_DEPENDS_ON_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Parameters": {
        "Env": { "Type": "String" }
    },
    "Conditions": {
        "IsProd": { "Fn::Equals": [{ "Ref": "Env" }, "prod"] }
    },
    "Resources": {
        "ResourceA": { "Type": "AWS::SQS::Queue", "Condition": "IsProd" },
        "ResourceB": { "Type": "AWS::SQS::Queue", "Condition": "IsProd", "DependsOn": "ResourceA" },
        "ResourceC": { "Type": "AWS::SQS::Queue", "DependsOn": "ResourceA" },
        "ResourceD": { "Type": "AWS::SQS::Queue", "Condition": "IsProd", "DependsOn": "ResourceC" },
        "ResourceE": { "Type": "AWS::SQS::Queue", "DependsOn": "ResourceC" }
    }
}"#;

#[test]
fn test_depends_on_unwraps_conditional_resources() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(CONDITIONAL_DEPENDS_ON_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // conditional resource depending on a conditional resource
    assert!(code.contains(
        "resourceB.ifPresent(_resourceB -> resourceA.ifPresent(_resourceA -> _resourceB.addDependency(_resourceA)));"
    ));
    // unconditional resource depending on a conditional resource
    assert!(
        code.contains("resourceA.ifPresent(_resourceA -> resourceC.addDependency(_resourceA));")
    );
    // conditional resource depending on an unconditional resource
    assert!(
        code.contains("resourceD.ifPresent(_resourceD -> _resourceD.addDependency(resourceC));")
    );
    // both unconditional
    assert!(code.contains("resourceE.addDependency(resourceC);"));
}

const SNAPSHOT_DELETION_POLICY_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Resources": {
        "Volume": {
            "Type": "AWS::EC2::Volume",
            "DeletionPolicy": "Snapshot",
            "Properties": {
                "AvailabilityZone": "us-east-1a",
                "Size": 10
            }
        }
    }
}"#;

#[test]
fn test_resource_deletion_policy_snapshot() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(SNAPSHOT_DELETION_POLICY_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("volume.getCfnOptions().setDeletionPolicy(CfnDeletionPolicy.SNAPSHOT)"));
    assert!(!code.contains("applyRemovalPolicy"));
}

const PARAMETER_CONDITION_NAME_CLASH_TEMPLATE: &str = r#"{
    "AWSTemplateFormatVersion": "2010-09-09",
    "Parameters": {
        "Env": { "Type": "String", "Default": "dev" },
        "UseEncryption": {
            "Type": "String",
            "AllowedValues": ["true", "false"],
            "Default": "false"
        }
    },
    "Conditions": {
        "IsProduction": { "Fn::Equals": [{ "Ref": "Env" }, "prod"] },
        "UseEncryption": {
            "Fn::And": [
                { "Condition": "IsProduction" },
                { "Fn::Equals": [{ "Ref": "UseEncryption" }, "true"] }
            ]
        }
    },
    "Resources": {
        "Bucket": {
            "Type": "AWS::S3::Bucket",
            "Condition": "UseEncryption",
            "Properties": {
                "BucketName": {
                    "Fn::If": ["UseEncryption", "encrypted-bucket", "plain-bucket"]
                }
            }
        }
    }
}"#;

#[test]
fn test_parameter_condition_name_clash() {
    let cfn: CloudformationParseTree =
        serde_json::from_str(PARAMETER_CONDITION_NAME_CLASH_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // The constructor parameter keeps the camelCase name.
    assert!(
        code.contains("Boolean useEncryption"),
        "constructor parameter should stay useEncryption:\n{code}"
    );
    // The colliding condition gets a distinct identifier.
    assert!(
        code.contains("Boolean useEncryptionCondition ="),
        "condition should be declared as useEncryptionCondition:\n{code}"
    );
    // Nested Condition: IsProduction must use the declared camelCase identifier,
    // not the raw logical ID (which does not compile).
    assert!(
        code.contains("Boolean isProduction ="),
        "IsProduction should be declared as isProduction:\n{code}"
    );
    assert!(
        !code.contains("IsProduction"),
        "condition references should not use the raw logical ID:\n{code}"
    );
    assert!(
        code.contains("useEncryptionCondition = (isProduction &&")
            || code.contains("useEncryptionCondition = (isProduction&&"),
        "UseEncryption condition should reference isProduction:\n{code}"
    );
    // The resource Condition: UseEncryption must use the renamed identifier.
    assert!(
        code.contains("useEncryptionCondition ? Optional.of("),
        "conditional resource should test useEncryptionCondition:\n{code}"
    );
    // Fn::If must use the same condition identifier, not the parameter.
    assert!(
        code.contains("useEncryptionCondition ? \"encrypted-bucket\""),
        "Fn::If should test useEncryptionCondition:\n{code}"
    );
    assert!(
        !code.contains("useEncryption ? \"encrypted-bucket\""),
        "Fn::If must not test the colliding parameter name:\n{code}"
    );
    // And there must be only one `Boolean useEncryption` binding — the parameter.
    let declarations: Vec<_> = code
        .lines()
        .filter(|line| line.contains("Boolean useEncryption") && !line.contains("Condition"))
        .collect();
    assert_eq!(
        declarations.len(),
        1,
        "useEncryption should be declared only as the constructor parameter:\n{code}"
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
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    for expected in [
        ".allowedValues(Arrays.asList(\"it's\", \"other\"))",
        ".allowedPattern(\"^[\\\\w'\\\"-]+$\")",
        ".constraintDescription(\"don't use \\\"quotes\\\"\")",
        ".minLength(1)",
        ".maxLength(255)",
        ".minValue(1024)",
        ".maxValue(4294967294D)",
    ] {
        assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
    }
}

const REGULAR_RESOURCE_UPDATE_POLICY_TEMPLATE: &str = r#"{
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
    ir.synthesize("java", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // setUpdatePolicy takes a CfnUpdatePolicy, which a Map does not satisfy.
    assert!(
        code.contains("asg.addOverride(\"UpdatePolicy\", Map.of(\"AutoScalingRollingUpdate\", Map.of(\"MinInstancesInService\", 1)));"),
        "got:\n{code}"
    );
    assert!(!code.contains("setUpdatePolicy("), "got:\n{code}");
}
