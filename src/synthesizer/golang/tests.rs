// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use indexmap::IndexMap;

use super::*;

use std::borrow::Cow;
use std::str::FromStr;

use crate::cdk::Schema;
use crate::code::CodeBuffer;
use crate::ir::conditions::ConditionIr;
use crate::ir::importer::ImportInstruction;
use crate::primitives::WrapperF64;
use crate::synthesizer::ClassType;

use super::GolangEmitter;

#[test]
fn test_invalid_organization() {
    let bad_org = "NotAws";
    let import_instruction = ImportInstruction {
        organization: bad_org.to_string(),
        service: Option::None,
    };
    let result = import_instruction.to_golang().unwrap_err();
    let expected = format!("Expected organization to be AWS or Alexa. Found {bad_org}");
    assert_eq!(expected, result.to_string());
}

#[test]
fn test_alexa_organization() {
    let import_instruction = ImportInstruction {
        organization: "Alexa".to_string(),
        service: Some("service".to_string()),
    };
    let result = import_instruction.to_golang();
    assert_eq!(
        "service \"github.com/aws/aws-cdk-go/awscdk/v2/alexaservice\"",
        result.unwrap()
    );
}

#[test]
fn test_condition_ir_map() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let condition_ir = ConditionIr::Map(
        "ConditionIrMap".to_string(),
        Box::new(ConditionIr::Str("key".to_string())),
        Box::new(ConditionIr::Str("value".to_string())),
    );
    let context = &mut GoContext::new(
        &schema,
        output.section(false),
        output.section(false),
        output.section(false),
        output.section(false),
        ClassType::Stack,
    );
    let result = condition_ir.emit_golang(context, &output, Some(","));
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_double() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Double(WrapperF64::new(2.0));
    let context = &mut GoContext::new(
        &schema,
        output.section(false),
        output.section(false),
        output.section(false),
        output.section(false),
        ClassType::Stack,
    );
    let result = resource_ir.emit_golang(context, &output, Some(","));
    assert_eq!((), result.unwrap());
}

#[test]
fn test_resource_ir_object_primitive_error() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Object(
        TypeReference::Primitive(Primitive::Boolean),
        IndexMap::new(),
    );
    let context = &mut GoContext::new(
        &schema,
        output.section(false),
        output.section(false),
        output.section(false),
        output.section(false),
        ClassType::Stack,
    );
    let result = resource_ir
        .emit_golang(context, &output, Option::None)
        .unwrap_err();
    assert_eq!(
        "Cannot emit ResourceIr::Object with non-json simple structure (Boolean)",
        result.to_string(),
    );
}

#[test]
fn test_resource_ir_object_list_structure() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let resource_ir = ResourceIr::Object(
        TypeReference::List(ItemType::Static(&TypeReference::Primitive(
            Primitive::Number,
        ))),
        IndexMap::new(),
    );
    let context = &mut GoContext::new(
        &schema,
        output.section(false),
        output.section(false),
        output.section(false),
        output.section(false),
        ClassType::Stack,
    );
    let result = resource_ir.emit_golang(context, &output, Option::None);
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
    let context = &mut GoContext::new(
        &schema,
        output.section(false),
        output.section(false),
        output.section(false),
        output.section(false),
        ClassType::Stack,
    );
    let result = resource_ir.emit_golang(context, &output, Option::None);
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
    let context = &mut GoContext::new(
        &schema,
        output.section(false),
        output.section(false),
        output.section(false),
        output.section(false),
        ClassType::Stack,
    );
    let result = resource_ir.emit_golang(context, &output, Option::None);
    assert_eq!((), result.unwrap());
}

#[test]
fn test_reference_with_trailer() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let context = &mut GoContext::new(
        &schema,
        output.section(false),
        output.section(false),
        output.section(false),
        output.section(false),
        ClassType::Stack,
    );
    let reference = Reference {
        origin: Origin::Condition {},
        name: "origin".into(),
    };
    let result = reference.emit_golang(context, &output, Some(","));
    assert_eq!((), result.unwrap());
}

#[test]
fn test_boolean_primitive() {
    let schema = Cow::Borrowed(Schema::builtin());
    let primitive = Primitive::Boolean;
    let result = primitive.as_golang(&schema);
    assert_eq!(Cow::from("*bool"), result);
}

#[test]
fn test_string_primitive() {
    let schema = Cow::Borrowed(Schema::builtin());
    let primitive = Primitive::String;
    let result = primitive.as_golang(&schema);
    assert_eq!(Cow::from("*string"), result);
}

#[test]
fn test_timestamp_primitive() {
    let schema = Cow::Borrowed(Schema::builtin());
    let primitive = Primitive::Timestamp;
    let result = primitive.as_golang(&schema);
    assert_eq!(Cow::from("*time.Time"), result);
}

#[test]
fn test_json_primitive() {
    let schema = Cow::Borrowed(Schema::builtin());
    let primitive = Primitive::Json;
    let result = primitive.as_golang(&schema);
    assert_eq!(Cow::from("interface{}{"), result);
}

#[test]
fn test_unknown_primitive() {
    let schema = Cow::Borrowed(Schema::builtin());
    let primitive = Primitive::Unknown;
    let result = primitive.as_golang(&schema);
    assert_eq!(Cow::from("cdk.IResolvable"), result);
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
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("cdk.StackProps"),
        "Props should embed cdk.StackProps"
    );
    assert!(code.contains("cdk.Stack"), "Struct should embed cdk.Stack");
    assert!(
        code.contains("cdk.NewStack(scope, &id, &sprops)"),
        "Should use cdk.NewStack"
    );
    assert!(
        code.contains("stack.StackName()"),
        "Should use stack.StackName() for pseudo-params"
    );
}

#[test]
fn test_class_type_construct_mode() {
    let cfn: CloudformationParseTree = serde_json::from_str(SIMPLE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        !props_struct(&code, "TestConstructProps").contains("cdk.StackProps"),
        "Props should NOT embed cdk.StackProps"
    );
    assert!(
        code.contains("constructs.Construct"),
        "Struct should embed constructs.Construct"
    );
    assert!(
        code.contains("constructs.NewConstruct(scope, &id)"),
        "Should use constructs.NewConstruct"
    );
    assert!(
        code.contains("cdk.Stack_Of(construct).StackName()"),
        "Should use cdk.Stack_Of(construct) for pseudo-params"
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
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("stack.AddTransform(jsii.String(\"AWS::Serverless-2016-10-31\"))"),
        "Stack mode should use stack.AddTransform"
    );
}

#[test]
fn test_add_transform_construct_mode() {
    let cfn: CloudformationParseTree = serde_json::from_str(TEMPLATE_WITH_TRANSFORM).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains(
            "cdk.Stack_Of(construct).AddTransform(jsii.String(\"AWS::Serverless-2016-10-31\"))"
        ),
        "Construct mode should use cdk.Stack_Of(stack).AddTransform"
    );
}

#[test]
fn test_class_type_default_is_stack() {
    let cfn: CloudformationParseTree = serde_json::from_str(SIMPLE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::default())
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(
        code.contains("cdk.NewStack"),
        "Default should use cdk.NewStack"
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

/// Returns the body of the Go struct named `name`.
fn props_struct<'a>(code: &'a str, name: &str) -> &'a str {
    let start = code.find(&format!("type {name} struct {{")).unwrap();
    let end = start + code[start..].find("\n}").unwrap();
    &code[start..end]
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
    ir.synthesize("go", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // Should embed constructs.Construct
    assert!(
        code.contains("constructs.Construct"),
        "Struct should embed constructs.Construct"
    );

    // Should NOT have StackProps
    assert!(
        !props_struct(&code, "TestConstructProps").contains("cdk.StackProps"),
        "Construct mode should NOT have StackProps"
    );

    // Should have props struct with parameters
    assert!(
        code.contains("BucketName"),
        "Should have BucketName in props"
    );
    assert!(
        code.contains("EnableVersioning"),
        "Should have EnableVersioning in props"
    );

    // Should use constructs.NewConstruct
    assert!(
        code.contains("constructs.NewConstruct(scope, &id)"),
        "Should use constructs.NewConstruct"
    );

    // Resources should use construct variable
    assert!(
        code.contains("construct,"),
        "Resources should use construct as scope"
    );
}

#[test]
fn test_stack_mode_with_props() {
    let cfn: CloudformationParseTree = serde_json::from_str(TEMPLATE_WITH_PARAMS).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // Should embed cdk.Stack
    assert!(code.contains("cdk.Stack"), "Struct should embed cdk.Stack");

    // Should have StackProps
    assert!(
        code.contains("cdk.StackProps"),
        "Stack mode should have StackProps"
    );

    // Should have props struct with parameters
    assert!(
        code.contains("BucketName"),
        "Should have BucketName in props"
    );
    assert!(
        code.contains("EnableVersioning"),
        "Should have EnableVersioning in props"
    );

    // Should use cdk.NewStack
    assert!(
        code.contains("cdk.NewStack(scope, &id, &sprops)"),
        "Should use cdk.NewStack"
    );

    // Resources should use stack variable
    assert!(
        code.contains("stack,"),
        "Resources should use stack as scope"
    );
}

const MAIN_TEMPLATE: &str = r#"{
    "Parameters": {
        "Stage": { "Type": "String", "Default": "it's \"dev\"" },
        "Replicas": { "Type": "Number", "Default": "3.5" },
        "UseCache": { "Type": "String", "AllowedValues": ["true", "false"], "Default": "true" },
        "NoDefault": { "Type": "String" },
        "Big": { "Type": "Number", "Default": "99999999999999999999999" },
        "NotANumber": { "Type": "Number", "Default": "abc" }
    },
    "Resources": {
        "Queue": { "Type": "AWS::SQS::Queue", "Properties": { "QueueName": { "Ref": "Stage" } } }
    }
}"#;

#[test]
fn test_main_creates_the_stack() {
    let cfn: CloudformationParseTree = serde_json::from_str(MAIN_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();
    let main = &code[code.find("func main()").unwrap()..];

    // The props are passed by pointer, the embedded StackProps is a keyed field (Go doesn't
    // allow mixing keyed and positional fields), and defaults have the field's pointer type.
    assert!(
        main.contains(
            "\tNewTestStack(app, \"Test\", &TestStackProps{\n\t\tStackProps: cdk.StackProps{\n\t\t\tEnv: env(),\n\t\t},\n"
        ),
        "{main}"
    );
    for expected in [
        r#"Stage: jsii.String("it's \"dev\""),"#,
        "Replicas: jsii.Number(3.5),",
        "Big: jsii.Number(1e23),",
        r#"UseCache: "true","#,
    ] {
        assert!(main.contains(expected), "missing {expected:?} in:\n{main}");
    }
    assert!(!main.contains("NoDefault"), "{main}");
    assert!(!main.contains("NotANumber"), "{main}");
}

#[test]
fn test_main_puts_the_construct_in_a_stack() {
    let cfn: CloudformationParseTree = serde_json::from_str(MAIN_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestConstruct", ClassType::Construct)
        .unwrap();
    let code = String::from_utf8(output).unwrap();
    let main = &code[code.find("func main()").unwrap()..];

    // A construct directly under the app has no stack for its resources.
    for expected in [
        "\tstack := cdk.NewStack(app, jsii.String(\"TestConstructStack\"), &cdk.StackProps{\n\t\tEnv: env(),\n\t})\n",
        "\tNewTestConstruct(stack, \"TestConstruct\", &TestConstructProps{\n",
        "Replicas: jsii.Number(3.5),",
    ] {
        assert!(main.contains(expected), "missing {expected:?} in:\n{main}");
    }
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
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("myCustomResource.CfnOptions().SetMetadata("));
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
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("myCustomResource.CfnOptions().SetUpdatePolicy("));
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
        }
    }
}"#;

#[test]
fn test_cfn_custom_resource_no_type_override() {
    let cfn: CloudformationParseTree = serde_json::from_str(CFN_CUSTOM_RESOURCE_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    assert!(code.contains("cdk.NewCfnCustomResource("));
    assert!(code.contains("AddPropertyOverride(jsii.String(\"DatabaseName\"),"));
    assert!(!code.contains("AddOverride(jsii.String(\"Type\"),"));
    assert!(!code.contains("awscloudformation"));
}

const MAPPING_LOOKUP_TEMPLATE: &str = r#"{
    "Parameters": {
        "Env": { "Type": "String", "Default": "prod" },
        "Replicas": { "Type": "Number", "Default": "2" },
        "UseCache": { "Type": "String", "AllowedValues": ["true", "false"], "Default": "true" }
    },
    "Mappings": {
        "Sizes": {
            "prod": { "Queue": "large" },
            "dev": { "Queue": "small" },
            "2": { "Queue": "medium" }
        },
        "Limits": {
            "prod": { "Max": 1000000 }
        }
    },
    "Conditions": {
        "IsProd": { "Fn::Equals": [{ "Ref": "Env" }, "prod"] },
        "IsLarge": { "Fn::Equals": [{ "Fn::FindInMap": ["Sizes", "prod", "Queue"] }, "large"] },
        "HasTwo": { "Fn::Equals": [{ "Ref": "Replicas" }, "2"] },
        "IsMillion": { "Fn::Equals": [{ "Fn::FindInMap": ["Limits", "prod", "Max"] }, "1000000"] },
        "CacheOn": { "Fn::Equals": [{ "Ref": "UseCache" }, "true"] },
        "NotProd": { "Fn::Not": [{ "Fn::Equals": [{ "Ref": "Env" }, "prod"] }] },
        "Either": { "Fn::And": [{ "Condition": "IsProd" }, { "Fn::Or": [{ "Condition": "HasTwo" }, { "Condition": "CacheOn" }] }] }
    },
    "Resources": {
        "Queue": {
            "Type": "AWS::SQS::Queue",
            "Properties": {
                "QueueName": { "Fn::FindInMap": ["Sizes", "prod", "Queue"] }
            }
        }
    },
    "Outputs": {
        "EnvSize": { "Value": { "Fn::FindInMap": ["Sizes", { "Ref": "Env" }, "Queue"] } },
        "ReplicasSize": { "Value": { "Fn::FindInMap": ["Sizes", { "Ref": "Replicas" }, "Queue"] } },
        "RegionSize": { "Value": { "Fn::FindInMap": ["Sizes", { "Ref": "AWS::Region" }, "Queue"] } }
    }
}"#;

#[test]
fn test_mapping_lookups_and_conditions_compare_values() {
    let cfn: CloudformationParseTree = serde_json::from_str(MAPPING_LOOKUP_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // Go compares pointers by address, so a map keyed by `*string` never finds
    // `jsii.String("prod")`, and `props.Env == jsii.String("prod")` is always false.
    // Fn::Equals compares the values as strings, like CloudFormation does.
    for expected in [
        "sizes := map[string]map[string]*string{",
        r#""prod": map[string]*string{"#,
        r#""Queue": jsii.String("large"),"#,
        r#"QueueName: sizes["prod"]["Queue"],"#,
        r#"sizes[*props.Env]["Queue"]"#,
        "sizesCfnMapping.SetValue(jsii.String(topLevelKey), jsii.String(secondLevelKey), value)",
        r#"sizesCfnMapping.FindInMap(stack.Region(), jsii.String("Queue"), nil)"#,
        r#"isProd := *props.Env == "prod""#,
        r#"isLarge := *sizes["prod"]["Queue"] == "large""#,
        r#"sizes[cfnString(props.Replicas)]["Queue"]"#,
        r#"hasTwo := cfnString(props.Replicas) == "2""#,
        r#"isMillion := cfnString(limits["prod"]["Max"]) == "1000000""#,
        r#"cacheOn := cfnString(props.UseCache) == "true""#,
        r#"notProd := !(*props.Env == "prod")"#,
        "either := (isProd && (hasTwo || cacheOn))",
        "\t\"fmt\"",
        "func cfnString(value interface{}) string {",
    ] {
        assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
    }
    assert!(!code.contains("*string]"), "pointer-keyed map in:\n{code}");
}

const SPECIAL_CHARACTERS_TEMPLATE: &str = r#"{
    "Parameters": {
        "Stage": { "Type": "String", "Default": "it's \"dev\"" }
    },
    "Mappings": {
        "Names": { "Prod": { "Label": "a\u00a0b", "Null": "a\u0000b" } }
    },
    "Resources": {
        "Fn": {
            "Type": "AWS::Lambda::Function",
            "Properties": {
                "Code": { "ZipFile": "x" },
                "Handler": "index.handler",
                "Role": "arn",
                "Runtime": "python3.12",
                "Environment": { "Variables": { "MY\"VAR": "x" } },
                "Description": { "Fn::Sub": "100% of ${AWS::Region}" },
                "FunctionName": { "Fn::FindInMap": ["Names", "Prod", "Label"] }
            }
        },
        "Custom": {
            "Type": "Custom::Thing",
            "Properties": { "ServiceToken": "arn" }
        }
    },
    "Outputs": {
        "Attr": { "Value": { "Fn::GetAtt": ["Custom", "it\"s"] } }
    }
}"#;

#[test]
fn test_special_characters_in_template_strings() {
    let cfn: CloudformationParseTree = serde_json::from_str(SPECIAL_CHARACTERS_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    for expected in [
        r#"Stage: jsii.String("it's \"dev\""),"#,
        "jsii.String(\"a\u{a0}b\")",
        r#"jsii.String("a\u0000b")"#,
        r#""MY\"VAR": "#,
        r#"fmt.Sprintf("100%% of %v""#,
        r#"GetAtt(jsii.String("it\"s"))"#,
    ] {
        assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
    }
}

const POINTER_VALUES_TEMPLATE: &str = r#"{
    "Parameters": {
        "Stage": { "Type": "String" },
        "SubnetBits": { "Type": "Number" },
        "Port": { "Type": "Number" },
        "ExistingVpc": { "Type": "AWS::EC2::VPC::Id" }
    },
    "Mappings": {
        "Sizes": { "prod": { "Gb": 1000000, "Name": "big" } },
        "Counts": { "prod": { "Max": 2000000 } }
    },
    "Conditions": {
        "IsProd": { "Fn::Equals": [{ "Ref": "Stage" }, "prod"] }
    },
    "Resources": {
        "Vpc": {
            "Type": "AWS::EC2::VPC",
            "Properties": { "CidrBlock": "10.0.0.0/16" }
        },
        "Subnet": {
            "Type": "AWS::EC2::Subnet",
            "Properties": {
                "VpcId": { "Ref": "Vpc" },
                "CidrBlock": { "Fn::Select": [0, { "Fn::Cidr": ["10.0.0.0/16", 2, { "Ref": "SubnetBits" }] }] }
            }
        },
        "Bucket": {
            "Type": "AWS::S3::Bucket",
            "Properties": {
                "BucketName": { "Fn::Sub": "${AWS::StackName}-${Stage}-${Vpc}" },
                "ObjectLockConfiguration": {
                    "ObjectLockEnabled": {
                        "Fn::Sub": [
                            "${ExistingVpc}:${Port}:${Gb}:${Name}:${Max}",
                            {
                                "Max": { "Fn::FindInMap": ["Counts", "prod", "Max"] },
                                "Gb": { "Fn::FindInMap": ["Sizes", "prod", "Gb"] },
                                "Name": { "Fn::FindInMap": ["Sizes", "prod", "Name"] }
                            }
                        ]
                    }
                },
                "Tags": [{
                    "Key": "Env",
                    "Value": {
                        "Fn::Sub": [
                            "env-${Env}",
                            { "Env": { "Fn::If": ["IsProd", "prod", { "Ref": "Stage" }] } }
                        ]
                    }
                }]
            }
        }
    }
}"#;

#[test]
fn test_sub_and_cidr_dereference_values() {
    let cfn: CloudformationParseTree = serde_json::from_str(POINTER_VALUES_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    for expected in [
        r#"fmt.Sprintf("%v-%v-%v", *stack.StackName(), *props.Stage, *vpc.Ref())"#,
        r#"fmt.Sprintf("env-%v", *ifCondition("#,
        r#"fmt.Sprintf("%v", cfnString(props.SubnetBits))"#,
        r#"fmt.Sprintf("%v:%v:%v:%v:%v", cfnString(props.ExistingVpc), cfnString(props.Port), cfnString(sizes["prod"]["Gb"]), cfnString(sizes["prod"]["Name"]), cfnString(counts["prod"]["Max"]))"#,
    ] {
        assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
    }
}

const SUB_MAPPING_TYPES_TEMPLATE: &str = r#"{
    "Mappings": {
        "Amis": { "prod": { "Id": "ami-123" } },
        "Flags": { "prod": { "Enabled": true } },
        "Zones": { "prod": { "Names": ["a", "b"] } }
    },
    "Resources": {
        "Bucket": {
            "Type": "AWS::S3::Bucket",
            "Properties": {
                "BucketName": {
                    "Fn::Sub": [
                        "${Ami}-${Enabled}-${Names}",
                        {
                            "Ami": { "Fn::FindInMap": ["Amis", "prod", "Id"] },
                            "Enabled": { "Fn::FindInMap": ["Flags", "prod", "Enabled"] },
                            "Names": { "Fn::FindInMap": ["Zones", "prod", "Names"] }
                        }
                    ]
                }
            }
        }
    }
}"#;

#[test]
fn test_sub_mapping_values_by_leaf_type() {
    let cfn: CloudformationParseTree = serde_json::from_str(SUB_MAPPING_TYPES_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    // A list is not valid in Fn::Sub; `Names` only pins the pass-through fallback.
    let expected = r#"fmt.Sprintf("%v-%v-%v", *amis["prod"]["Id"], cfnString(flags["prod"]["Enabled"]), zones["prod"]["Names"])"#;
    assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
}

#[test]
fn test_resource_ir_object_named_type_is_package_qualified() {
    let output = CodeBuffer::default();
    let schema = Cow::Borrowed(Schema::builtin());
    let mut properties = IndexMap::new();
    properties.insert(
        "IpProtocol".to_string(),
        ResourceIr::String("tcp".to_string()),
    );
    let resource_ir = ResourceIr::Object(
        TypeReference::Named("AWS::EC2::SecurityGroup.Ingress".into()),
        properties,
    );
    let context = &mut GoContext::new(
        &schema,
        output.section(false),
        output.section(false),
        output.section(false),
        output.section(false),
        ClassType::Stack,
    );
    resource_ir
        .emit_golang(context, &output, Option::None)
        .unwrap();
    let mut buffer = Vec::new();
    output.write(&mut buffer).unwrap();
    let golang = String::from_utf8(buffer).unwrap();
    assert!(
        golang.starts_with("&ec2.CfnSecurityGroup_IngressProperty{"),
        "unexpected output: {golang}"
    );
}

const JOIN_CONDITION_TEMPLATE: &str = r#"{
    "Parameters": {
        "CustomAZsToUse": { "Type": "CommaDelimitedList", "Default": "" }
    },
    "Conditions": {
        "IsCustomAZsToUseListNotPassed": {
            "Fn::Equals": [{ "Fn::Join": ["", { "Ref": "CustomAZsToUse" }] }, ""]
        },
        "IsCustomAZsToUseListPassed": {
            "Fn::Not": [{ "Fn::Equals": [{ "Fn::Join": ["", { "Ref": "CustomAZsToUse" }] }, ""] }]
        }
    },
    "Resources": {
        "Topic": { "Type": "AWS::SNS::Topic", "Condition": "IsCustomAZsToUseListPassed" }
    }
}"#;

#[test]
fn test_join_in_condition_is_evaluated_natively() {
    let cfn: CloudformationParseTree = serde_json::from_str(JOIN_CONDITION_TEMPLATE).unwrap();
    let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

    let mut output = Vec::new();
    ir.synthesize("go", &mut output, "TestStack", ClassType::Stack)
        .unwrap();
    let code = String::from_utf8(output).unwrap();

    for expected in [
        r#"*cdk.Fn_Join(jsii.String(""), props.CustomAZsToUse) == """#,
        r#"!(*cdk.Fn_Join(jsii.String(""), props.CustomAZsToUse) == "")"#,
    ] {
        assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
    }
}
