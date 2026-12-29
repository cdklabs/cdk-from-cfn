// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use crate::cdk::{ItemType, Primitive, Schema, TypeReference};
use crate::code::{CodeBuffer, IndentOptions};
use crate::ir::conditions::ConditionIr;
use crate::ir::constructor::ConstructorParameter;
use crate::ir::importer::ImportInstruction;
use crate::ir::mappings::OutputType;
use crate::ir::outputs::OutputInstruction;
use crate::ir::reference::{Origin, PseudoParameter, Reference};
use crate::ir::resources::{ResourceInstruction, ResourceIr, ResourceType, CFN_CUSTOM_RESOURCE};
use crate::ir::CloudformationProgramIr;
use crate::parser::lookup_table::MappingInnerValue;
use crate::Error;
use std::borrow::Cow;
use std::io;
use voca_rs::case::{camel_case, pascal_case};

use super::{ClassType, Synthesizer};

impl ClassType {
    fn base_class_csharp(&self) -> &'static str {
        match self {
            ClassType::Stack => "Stack",
            ClassType::Construct => "Construct",
        }
    }

    fn props_base_csharp(&self) -> &'static str {
        match self {
            ClassType::Stack => " : StackProps",
            ClassType::Construct => "",
        }
    }

    fn add_transform_call_csharp(&self, transform: &str) -> String {
        match self {
            ClassType::Stack => format!("AddTransform(\"{transform}\");"),
            ClassType::Construct => format!("Stack.Of(this).AddTransform(\"{transform}\");"),
        }
    }
}

const INDENT: Cow<'static, str> = Cow::Borrowed("    ");

pub struct CSharp<'a> {
    schema: &'a Schema,
}

impl<'a> CSharp<'a> {
    pub fn new(schema: &'a Schema) -> Self {
        Self { schema }
    }
}

impl Default for CSharp<'_> {
    fn default() -> Self {
        Self::new(Schema::builtin())
    }
}

impl Synthesizer for CSharp<'_> {
    fn synthesize(
        &self,
        ir: CloudformationProgramIr,
        into: &mut dyn io::Write,
        class_name: &str,
        class_type: super::ClassType,
    ) -> Result<(), Error> {
        // Initialize the code buffer in which all of the code will be generated
        let code = CodeBuffer::default();

        // Imports
        for import in &ir.imports {
            code.line(import.to_csharp()?)
        }
        code.line("using Constructs;");
        code.line("using System.Collections.Generic;");
        code.newline();

        // Namespace definition
        let namespace = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("namespace {class_name}\n{{").into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        // Props
        let stack_props_class = namespace.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(
                format!(
                    "public class {class_name}Props{}\n{{",
                    class_type.props_base_csharp()
                )
                .into(),
            ),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        for param in &ir.constructor.inputs {
            if let Some(description) = &param.description {
                stack_props_class.line("/// <summary>");
                for description_line in description.split('\n') {
                    stack_props_class.line(format!("/// {description_line}"));
                }
                stack_props_class.line("/// </summary>");
            }
            stack_props_class.line(param.to_csharp_auto_property());
            stack_props_class.newline();
        }

        namespace.newline();

        // Description - comment before the stack class
        if let Some(descr) = &ir.description {
            namespace.line("/// <summary>");
            for description_line in descr.split('\n') {
                namespace.line(format!("/// {description_line}"));
            }
            namespace.line("/// </summary>");
        }

        // Stack class definition
        let stack_class = namespace.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(
                format!(
                    "public class {class_name} : {}\n{{",
                    class_type.base_class_csharp()
                )
                .into(),
            ),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        // Properties for each output
        for output in &ir.outputs {
            if let Some(description) = &output.description {
                stack_class.line("/// <summary>");
                for description_line in description.split('\n') {
                    stack_class.line(format!("/// {description_line}"));
                }
                stack_class.line("/// </summary>");
            }
            stack_class.line(format!("public object {} {{ get; }} ", output.name));
            stack_class.newline();
        }

        // Constructor
        let ctor_base_call = match class_type {
            ClassType::Stack => " : base(scope, id, props)".to_string(),
            ClassType::Construct => " : base(scope, id)".to_string(),
        };
        let ctor = stack_class.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!(
                "public {class_name}(Construct scope, string id, {class_name}Props props = null){ctor_base_call}\n{{"
            ).into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        // Default values for input props
        let have_default_or_special_type_params = &ir
            .constructor
            .inputs
            .iter()
            .filter(|p| p.constructor_type.contains("AWS::") || p.default_value.is_some())
            .collect::<Vec<&ConstructorParameter>>();
        if !have_default_or_special_type_params.is_empty() {
            ctor.line("// Applying default props");
            ctor.line(format!("props ??= new {class_name}Props();"));
            for param in have_default_or_special_type_params {
                let name = pascal_case(&param.name);
                // example: AWS::EC2::Image::Id, List<AWS::EC2::VPC::Id>, AWS::SSM::Parameter::Value<List<String>>
                if param.constructor_type.contains("AWS::")
                    || param.no_echo.as_ref().is_some_and(|x| x == "true")
                {
                    let value_as = match &param.constructor_type {
                        t if t.contains("List") => "ValueAsList",
                        _ => "ValueAsString",
                    };
                    let cfn_param = ctor.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(
                            format!(
                                "props.{name} = new CfnParameter(this, \"{}\", new CfnParameterProps\n{{",
                                param.logical_id
                            )
                            .into(),
                        ),
                        trailing: Some(format!("}}).{value_as};").into()),
                        trailing_newline: true,
                    });
                    cfn_param.line(format!("Type = \"{}\",", param.constructor_type));
                    let list_optional_prefix = match &param.constructor_type {
                        t if t.contains("List") => "string.Join(\",\", ",
                        _ => "",
                    };
                    let list_optional_suffix = match &param.constructor_type {
                        t if t.contains("List") => ")",
                        _ => "",
                    };
                    if let Some(v) = &param.default_value {
                        cfn_param.line(format!(
                            "Default = {list_optional_prefix}props.{name}{list_optional_suffix} ?? \"{}\",",
                            v.escape_debug()
                        ));
                    } else {
                        cfn_param.line(format!(
                            "Default = {list_optional_prefix}props.{name}{list_optional_suffix},"
                        ));
                    };
                    if let Some(v) = &param.description {
                        cfn_param.line(format!("Description = \"{}\",", escape_csharp_string(v)));
                    };
                    if let Some(values) = &param.allowed_values {
                        let values: Vec<String> = values
                            .iter()
                            .map(|v| format!("\"{}\"", escape_csharp_string(v)))
                            .collect();
                        cfn_param.line(format!(
                            "AllowedValues = new [] {{ {} }},",
                            values.join(", ")
                        ));
                    }
                    if let Some(v) = &param.allowed_pattern {
                        cfn_param
                            .line(format!("AllowedPattern = \"{}\",", escape_csharp_string(v)));
                    }
                    if let Some(v) = &param.constraint_description {
                        cfn_param.line(format!(
                            "ConstraintDescription = \"{}\",",
                            escape_csharp_string(v)
                        ));
                    }
                    for (key, value) in [
                        ("MinLength", &param.min_length),
                        ("MaxLength", &param.max_length),
                        ("MinValue", &param.min_value),
                        ("MaxValue", &param.max_value),
                    ] {
                        if let Some(n) = value.as_deref().and_then(super::constraint_number) {
                            cfn_param.line(format!("{key} = {n},"));
                        }
                    }
                    if let Some(v) = &param.no_echo {
                        cfn_param.line(format!("NoEcho = {v},"));
                    }
                } else {
                    let value = match &param.default_value {
                        None => "".to_owned(),
                        Some(value) => {
                            let value = match param.constructor_type.as_str() {
                                "String" => format!("\"{}\"", value.escape_debug()),
                                "List<Number>" => format!("[{value}]"),
                                "CommaDelimitedList" => format!(
                                    "[{}]",
                                    value
                                        .split(',')
                                        .map(|v| format!("\"{}\"", v.escape_debug()))
                                        .collect::<Vec<String>>()
                                        .join(",")
                                ),
                                "Boolean" => value.clone(),
                                _ => value.clone(),
                            };
                            value
                        }
                    };

                    ctor.line(format!("props.{name} ??= {value};"));
                };
            }
            ctor.newline();
        }

        // Transforms
        if !ir.transforms.is_empty() {
            ctor.line("// Transforms");
            for transform in &ir.transforms {
                ctor.line(class_type.add_transform_call_csharp(transform));
            }
        }

        // Mappings
        if !ir.mappings.is_empty() {
            ctor.line("// Mappings");
        }
        for mapping in &ir.mappings {
            let leaf_type = match mapping.output_type() {
                OutputType::Complex => "object",
                OutputType::Consistent(inner) => match inner {
                    MappingInnerValue::Bool(_) => "bool",
                    MappingInnerValue::Float(_) => "double",
                    MappingInnerValue::Number(_) => "int",
                    MappingInnerValue::String(_) => "string",
                    MappingInnerValue::List(_) => "string[]",
                },
            };

            let map = ctor.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some(
                    format!(
                        "var {} = new Dictionary<string, Dictionary<string,{leaf_type}>> \n{{",
                        camel_case(&mapping.name)
                    )
                    .into(),
                ),
                trailing: Some("};".into()),
                trailing_newline: true,
            });

            for (key, inner) in &mapping.map {
                map.text(format!(
                    "[\"{key}\"] = new Dictionary<string, {leaf_type}> {{",
                    key = escape_csharp_string(key)
                ));
                for (inner_key, inner_value) in inner {
                    match inner_value {
                        MappingInnerValue::Bool(_)
                        | MappingInnerValue::Float(_)
                        | MappingInnerValue::Number(_) => {
                            map.text(format!(
                                "[\"{}\"] = {inner_value}, ",
                                escape_csharp_string(inner_key)
                            ));
                        }
                        MappingInnerValue::String(s) => {
                            map.text(format!(
                                "[\"{}\"] = \"{}\", ",
                                escape_csharp_string(inner_key),
                                escape_csharp_string(s)
                            ));
                        }
                        MappingInnerValue::List(l) => {
                            map.text(format!(
                                "[\"{}\"] = new string[] {{",
                                escape_csharp_string(inner_key)
                            ));
                            for list_item in l {
                                map.text(format!("\"{}\", ", escape_csharp_string(list_item)));
                            }
                            map.text("}, ");
                        }
                    }
                }
                map.line("},");
            }

            if ir.has_deploy_time_lookup(&mapping.name) {
                let var = camel_case(&mapping.name);
                ctor.line(format!(
                    "var {var}CfnMapping = new CfnMapping(this, \"{}\");",
                    mapping.name.escape_debug()
                ));
                ctor.line(format!(
                    "foreach (var entry in {var}) foreach (var item in entry.Value) {var}CfnMapping.SetValue(entry.Key, item.Key, item.Value);"
                ));
            }
        }

        // Conditions
        if !ir.conditions.is_empty() {
            ctor.newline();
            ctor.line("// Conditions");
        }
        for condition in &ir.conditions {
            ctor.text(format!("bool {} = ", camel_case(&condition.name)));
            condition.value.emit_csharp(&ctor, self.schema, class_type);
            ctor.text(";");
            ctor.newline();
        }

        // Resources
        ctor.newline();
        ctor.line("// Resources");
        for resource in &ir.resources {
            if matches!(resource.resource_type, ResourceType::Custom(_)) {
                emit_custom_resource(&ctor, resource, self.schema, class_type)?;
            } else {
                let class = resource.resource_type.type_name();
                let var_name = camel_case(&resource.name);
                let resource_constructor = ctor.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(format!("var {var_name} = new Cfn{class}(this, \"{construct_id}\", new Cfn{class}Props\n{{",
                        construct_id = resource.name,
                    ).into()),
                    trailing: Some("});".into()),
                    trailing_newline: true,
                });
                for (name, value) in &resource.properties {
                    resource_constructor.text(format!("{name} = ", name = pascal_case(name)));
                    value.emit_csharp(&resource_constructor, self.schema, class_type)?;
                    resource_constructor.text(",");
                    resource_constructor.newline();
                }
                emit_cfn_options(&ctor, &var_name, resource, self.schema, class_type)?;
            }
        }

        // Set values for the outputs
        if !ir.outputs.is_empty() {
            ctor.newline();
            ctor.line("// Outputs");

            for op in &ir.outputs {
                op.emit_csharp(&ctor, self.schema, class_type)?;
            }
        }

        Ok(code.write(into)?)
    }
}

fn emit_custom_resource(
    output: &CodeBuffer,
    resource: &ResourceInstruction,
    schema: &Schema,
    class_type: ClassType,
) -> Result<(), Error> {
    let var_name = camel_case(&resource.name);
    let resource_type_name = match &resource.resource_type {
        ResourceType::Custom(name) => name.clone(),
        _ => unreachable!("emit_custom_resource called with non-custom resource"),
    };

    // Extract ServiceToken property
    let service_token = resource.properties.get("ServiceToken");

    // Emit constructor using CfnCustomResource
    let resource_constructor = output.indent_with_options(IndentOptions {
        indent: INDENT,
        leading: Some(
            format!(
                "var {var_name} = new CfnCustomResource(this, \"{construct_id}\", new CfnCustomResourceProps\n{{",
                construct_id = resource.name,
            )
            .into(),
        ),
        trailing: Some("});".into()),
        trailing_newline: true,
    });
    if let Some(token) = service_token {
        resource_constructor.text("ServiceToken = ");
        token.emit_csharp(&resource_constructor, schema, class_type)?;
        resource_constructor.text(",");
        resource_constructor.newline();
    }

    // CfnCustomResource synthesizes as AWS::CloudFormation::CustomResource by default.
    // Override the type to match the original Custom::XXX type from the input template.
    // Skipped for AWS::CloudFormation::CustomResource since the type is already correct.
    if resource_type_name != CFN_CUSTOM_RESOURCE {
        let custom_type = format!("Custom::{resource_type_name}");
        output.line(format!(
            "{var_name}.AddOverride(\"Type\", \"{custom_type}\");"
        ));
    }

    // Emit custom properties via AddPropertyOverride (excluding ServiceToken which is in constructor)
    for (name, value) in &resource.properties {
        if name != "ServiceToken" {
            output.text(format!("{var_name}.AddPropertyOverride(\"{name}\", "));
            value.emit_csharp(output, schema, class_type)?;
            output.line(");");
        }
    }

    emit_cfn_options(output, &var_name, resource, schema, class_type)?;

    Ok(())
}

/// Deletion policy, metadata, update policy and DependsOn for a C# L1 resource.
/// Shared by regular resources and custom resources; previously only the
/// custom-resource path emitted these `CfnOptions` assignments.
fn emit_cfn_options(
    output: &CodeBuffer,
    var_name: &str,
    resource: &ResourceInstruction,
    schema: &Schema,
    class_type: ClassType,
) -> Result<(), Error> {
    if let Some(deletion_policy) = &resource.deletion_policy {
        output.line(format!(
            "{var_name}.CfnOptions.DeletionPolicy = CfnDeletionPolicy.{deletion_policy};"
        ));
    }

    if let Some(update_replace_policy) = &resource.update_replace_policy {
        output.line(format!(
            "{var_name}.CfnOptions.UpdateReplacePolicy = CfnDeletionPolicy.{update_replace_policy};"
        ));
    }

    if let Some(metadata) = &resource.metadata {
        output.text(format!("{var_name}.CfnOptions.Metadata = "));
        metadata.emit_csharp(output, schema, class_type)?;
        output.line(";");
    }

    if let Some(update_policy) = &resource.update_policy {
        output.text(format!("{var_name}.AddOverride(\"UpdatePolicy\", "));
        update_policy.emit_csharp(output, schema, class_type)?;
        output.line(");");
    }

    for dependency in &resource.dependencies {
        output.line(format!(
            "{var_name}.AddDependency({});",
            camel_case(dependency)
        ));
    }

    Ok(())
}

impl ImportInstruction {
    fn to_csharp(&self) -> Result<String, Error> {
        let mut parts: Vec<String> = vec!["Amazon".to_string(), "CDK".to_string()];
        match self.organization.as_str() {
            "AWS" => {
                if let Some(service) = &self.service {
                    parts.push("AWS".to_string());
                    parts.push(service.into());
                };
            }
            "Alexa" => {
                parts.push("Alexa".to_string());
                parts.push(pascal_case(self.service.as_ref().unwrap()));
            }
            org => {
                return Err(Error::ImportInstructionError {
                    message: format!("Expected organization to be AWS or Alexa. Found {org}"),
                })
            }
        };
        let namespace = parts.join(".");

        Ok(format!("using {namespace};"))
    }
}

impl ConstructorParameter {
    fn to_csharp_auto_property(&self) -> String {
        let prop_type = match &self.constructor_type {
            t if t.contains("List") => "string[]",
            t if t == "Boolean" => "bool?",
            t if t == "Number" => "double?",
            _ => "string",
        };

        format!(
            "public {prop_type} {} {{ get; set; }}",
            pascal_case(&self.name)
        )
    }
}

trait CsharpEmitter {
    fn emit_csharp(
        &self,
        output: &CodeBuffer,
        schema: &Schema,
        class_type: ClassType,
    ) -> Result<(), Error>;
}

impl ConditionIr {
    fn emit_csharp(&self, output: &CodeBuffer, _schema: &Schema, class_type: ClassType) {
        match self {
            ConditionIr::Ref(reference) => reference.emit_csharp(output, class_type),
            ConditionIr::Str(str) => output.text(format!("\"{}\"", escape_csharp_string(str))),
            ConditionIr::Bool(bool) => output.text(bool.to_string()),
            ConditionIr::Condition(condition) => output.text(camel_case(condition)),

            ConditionIr::And(list) => {
                for (index, condition) in list.iter().enumerate() {
                    if index > 0 {
                        output.text(" && ");
                    }
                    condition.emit_csharp(output, _schema, class_type);
                }
            }
            ConditionIr::Or(list) => {
                for (index, condition) in list.iter().enumerate() {
                    if index > 0 {
                        output.text(" || ");
                    }
                    condition.emit_csharp(output, _schema, class_type);
                }
            }

            ConditionIr::Not(condition) => {
                if condition.is_simple() {
                    output.text("!");
                    condition.emit_csharp(output, _schema, class_type);
                } else {
                    output.text("!(");
                    condition.emit_csharp(output, _schema, class_type);
                    output.text(")");
                }
            }

            ConditionIr::Equals(left, right) => {
                left.emit_csharp(output, _schema, class_type);
                output.text(" == ");
                right.emit_csharp(output, _schema, class_type);
            }

            ConditionIr::Map(map, top_level_key, second_level_key) => {
                output.text(camel_case(map));
                output.text("[");
                top_level_key.emit_csharp(output, _schema, class_type);
                output.text("][");
                second_level_key.emit_csharp(output, _schema, class_type);
                output.text("]");
            }
            ConditionIr::Split(sep, str) => match str.as_ref() {
                ConditionIr::Str(str) => {
                    output.text(format!("\"{}\"", escape_csharp_string(str)));
                    output.text(format!(".Split('{sep}')", sep = sep.escape_debug()))
                }
                other => {
                    output.text(format!("Fn.Split(\"{sep}\", "));
                    other.emit_csharp(output, _schema, class_type);
                    output.text(")")
                }
            },
            ConditionIr::Select(index, str) => {
                output.text(format!("Fn.Select({index}, "));
                str.emit_csharp(output, _schema, class_type);
                output.text(")");
            }
        }
    }
}

impl Reference {
    fn emit_csharp(&self, output: &CodeBuffer, class_type: ClassType) {
        match &self.origin {
            Origin::Condition => output.text(camel_case(&self.name)),
            Origin::GetAttribute {
                attribute,
                conditional: _,
                is_custom_resource,
            } => {
                if *is_custom_resource {
                    output.text(format!(
                        "{}.GetAtt(\"{attribute}\").ToString()",
                        camel_case(&self.name),
                    ))
                } else {
                    output.text(format!(
                        "{}.Attr{}",
                        camel_case(&self.name),
                        attribute.replace('.', "")
                    ))
                }
            }
            Origin::LogicalId { .. } => {
                output.text(format!("{}.Ref", camel_case(&self.name.replace('.', ""))))
            }
            Origin::CfnParameter | Origin::Parameter => {
                output.text(format!("props.{}", pascal_case(&self.name)))
            }
            Origin::PseudoParameter(pseudo) => {
                let prefix = match class_type {
                    ClassType::Stack => "",
                    ClassType::Construct => "Stack.Of(this).",
                };
                let pseudo = match pseudo {
                    PseudoParameter::AccountId => "Account",
                    PseudoParameter::Partition => "Partition",
                    PseudoParameter::Region => "Region",
                    PseudoParameter::StackId => "StackId",
                    PseudoParameter::StackName => "StackName",
                    PseudoParameter::URLSuffix => "UrlSuffix",
                    PseudoParameter::NotificationArns => "NotificationArns",
                };
                output.text(format!("{prefix}{pseudo}"));
            }
        }
    }
}

impl ResourceIr {
    fn emit_csharp(
        &self,
        output: &CodeBuffer,
        schema: &Schema,
        class_type: ClassType,
    ) -> Result<(), Error> {
        match self {
            ResourceIr::Null => {
                output.text("null");
                Ok(())
            }
            ResourceIr::Bool(bool) => {
                output.text(bool.to_string());
                Ok(())
            }
            ResourceIr::Number(number) => {
                output.text(number.to_string());
                Ok(())
            }
            ResourceIr::Double(double) => {
                output.text(double.to_string());
                Ok(())
            }
            ResourceIr::String(str) => {
                if str.lines().count() > 1 {
                    output.text(format!("@\"{}\"", str.replace('"', "\"\"")));
                } else {
                    output.text(format!("\"{}\"", escape_csharp_string(str)));
                };
                Ok(())
            }
            ResourceIr::Array(_structure, array) => {
                let array_block = output.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some("new []\n{".into()),
                    trailing: Some("}".into()),
                    trailing_newline: false,
                });
                for item in array {
                    item.emit_csharp(&array_block, schema, class_type)?;
                    array_block.text(",");
                    array_block.newline();
                }
                Ok(())
            }
            ResourceIr::Object(structure, properties) => match &structure {
                TypeReference::Named(name)
                | TypeReference::List(ItemType::Static(TypeReference::Named(name))) => {
                    match name.as_ref() {
                        "CfnTag" => {
                            let object_block = output.indent_with_options(IndentOptions {
                                indent: INDENT,
                                leading: Some("new CfnTag\n{".into()),
                                trailing: Some("}".into()),
                                trailing_newline: false,
                            });
                            for (name, val) in properties {
                                object_block.text(format!("{name} = "));
                                val.emit_csharp(&object_block, schema, class_type)?;
                                object_block.text(",");
                                object_block.newline();
                            }
                            Ok(())
                        }
                        name => {
                            let name = &schema.type_named(name).unwrap().name.csharp;
                            let object_block = output.indent_with_options(IndentOptions {
                                indent: INDENT,
                                leading: Some(format!("new {}\n{{", name.name).into()),
                                trailing: Some("}".into()),
                                trailing_newline: false,
                            });
                            for (name, val) in properties {
                                object_block.text(format!("{name} = "));
                                val.emit_csharp(&object_block, schema, class_type)?;
                                object_block.text(",");
                                object_block.newline();
                            }
                            Ok(())
                        }
                    }
                }
                TypeReference::Primitive(Primitive::Json) => {
                    let object_block = output.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some("new Dictionary<string, object>\n{".into()),
                        trailing: Some("}".into()),
                        trailing_newline: false,
                    });
                    for (name, val) in properties {
                        object_block.text(format!("{{ \"{}\", ", escape_csharp_string(name)));
                        val.emit_csharp(&object_block, schema, class_type)?;
                        object_block.text("},");
                        object_block.newline();
                    }
                    Ok(())
                }
                TypeReference::Map(_) => {
                    let object_block = output.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some("new Dictionary<string, string>\n{".into()),
                        trailing: Some("}".into()),
                        trailing_newline: false,
                    });
                    for (name, val) in properties {
                        object_block.text(format!("{{ \"{}\", ", escape_csharp_string(name)));
                        val.emit_csharp(&object_block, schema, class_type)?;
                        object_block.text("},");
                        object_block.newline();
                    }
                    Ok(())
                }
                other => Err(Error::TypeReferenceError {
                    message: format!(
                        "Type reference {other:#?} not implemented for ResourceIr::Object"
                    ),
                }),
            },
            ResourceIr::If(cond, when_true, when_false) => {
                output.text(format!("{} ? ", camel_case(cond)));
                when_true.emit_csharp(output, schema, class_type)?;
                output.text(" : ");
                when_false.emit_csharp(output, schema, class_type)?;
                Ok(())
            }
            ResourceIr::Join(sep, list) => {
                let items = output.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(
                        format!(
                            "string.Join(\"{sep}\", new []\n{{",
                            sep = sep.escape_debug()
                        )
                        .into(),
                    ),
                    trailing: Some("})".into()),
                    trailing_newline: false,
                });
                for item in list {
                    item.emit_csharp(&items, schema, class_type)?;
                    items.text(",");
                    items.newline();
                }
                Ok(())
            }
            ResourceIr::Split(sep, str) => match str.as_ref() {
                ResourceIr::String(str) => {
                    output.text(format!("\"{}\"", escape_csharp_string(str)));
                    output.text(format!(".Split('{sep}')", sep = sep.escape_debug()));
                    Ok(())
                }
                other => {
                    output.text(format!("Fn.Split('{sep}', "));
                    other.emit_csharp(output, schema, class_type)?;
                    output.text(")");
                    Ok(())
                }
            },
            ResourceIr::Ref(reference) => {
                reference.emit_csharp(output, class_type);
                Ok(())
            }
            ResourceIr::Sub(parts) => {
                output.text("$\"");
                for part in parts {
                    match part {
                        ResourceIr::String(lit) => output.text(
                            escape_csharp_string(lit)
                                .replace('{', "{{")
                                .replace('}', "}}"),
                        ),
                        other => {
                            output.text("{");
                            other.emit_csharp(output, schema, class_type)?;
                            output.text("}");
                        }
                    }
                }
                output.text("\"");
                Ok(())
            }
            ResourceIr::Map(table, top_level_key, second_level_key)
                if ResourceIr::is_deploy_time_lookup(top_level_key, second_level_key) =>
            {
                output.text(format!("{}CfnMapping.FindInMap(", camel_case(table)));
                top_level_key.emit_csharp(output, schema, class_type)?;
                output.text(", ");
                second_level_key.emit_csharp(output, schema, class_type)?;
                output.text(")");
                Ok(())
            }
            ResourceIr::Map(table, top_level_key, second_level_key) => {
                output.text(camel_case(table));
                output.text("[");
                top_level_key.emit_csharp(output, schema, class_type)?;
                output.text("][");
                second_level_key.emit_csharp(output, schema, class_type)?;
                output.text("]");
                Ok(())
            }
            ResourceIr::Base64(value) => {
                output.text("Fn.Base64(");
                value.emit_csharp(output, schema, class_type)?;
                output.text(" as string)");
                Ok(())
            }
            ResourceIr::ImportValue(import) => {
                output.text("Fn.ImportValue(");
                import.emit_csharp(output, schema, class_type)?;
                output.text(")");
                Ok(())
            }
            ResourceIr::GetAZs(region) => {
                output.text("Fn.GetAzs(");
                region.emit_csharp(output, schema, class_type)?;
                output.text(")");
                Ok(())
            }
            ResourceIr::Select(idx, list) => match list.as_ref() {
                ResourceIr::Array(_, array) => {
                    if *idx <= array.len() {
                        array[*idx].emit_csharp(output, schema, class_type)?;
                    } else {
                        output.text("null");
                    }
                    Ok(())
                }
                other => {
                    output.text(format!("Fn.Select({idx}, "));
                    other.emit_csharp(output, schema, class_type)?;
                    output.text(")");
                    Ok(())
                }
            },
            ResourceIr::Cidr(cidr_block, count, mask) => {
                output.text("Fn.Cidr(");
                cidr_block.emit_csharp(output, schema, class_type)?;
                output.text(", ");
                count.emit_csharp(output, schema, class_type)?;
                output.text(", ");
                match mask.as_ref() {
                    ResourceIr::Number(mask) => {
                        output.text(format!("\"{mask}\""));
                    }
                    ResourceIr::String(mask) => {
                        output.text(mask.to_string());
                    }
                    mask => mask.emit_csharp(output, schema, class_type)?,
                }
                output.text(")");
                Ok(())
            }
        }
    }
}

impl CsharpEmitter for OutputInstruction {
    fn emit_csharp(
        &self,
        output: &CodeBuffer,
        schema: &Schema,
        class_type: ClassType,
    ) -> Result<(), Error> {
        let var_name = &self.name;

        if let Some(cond) = &self.condition {
            output.line(format!("{var_name} = {}", camel_case(cond)));
            output.text(format!("{INDENT}? "));
            let indented = output.indent(INDENT);
            self.value.emit_csharp(&indented, schema, class_type)?;
            output.line(format!("\n{INDENT}: null;"));
        } else {
            output.text(format!("{var_name} = "));
            self.value.emit_csharp(output, schema, class_type)?;
            output.line(";");
        }

        // Create CfnOutputs if the output is an export
        if let Some(export) = &self.export {
            if let Some(cond) = &self.condition {
                let indented = output.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(format!("if ({}) {{", camel_case(cond)).into()),
                    trailing: Some("}".into()),
                    trailing_newline: true,
                });
                self.emit_cfn_output(&indented, export, var_name, schema, class_type)?;
            } else {
                self.emit_cfn_output(output, export, var_name, schema, class_type)?;
            }
        }

        Ok(())
    }
}

impl OutputInstruction {
    fn emit_cfn_output(
        &self,
        output: &CodeBuffer,
        export: &ResourceIr,
        var_name: &str,
        schema: &Schema,
        class_type: ClassType,
    ) -> Result<(), Error> {
        let output = output.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(
                format!(
                    "new CfnOutput(this, \"CfnOutput{}\", new CfnOutputProps {{",
                    self.name
                )
                .into(),
            ),
            trailing: Some("});".into()),
            trailing_newline: true,
        });

        output.line(format!("Key = \"{}\",", self.name));
        if let Some(description) = &self.description {
            output.line(format!("Description = \"{}\",", description.escape_debug()));
        }
        output.text("ExportName = ");
        export.emit_csharp(&output, schema, class_type)?;
        output.text(",\n");
        output.line(format!("Value = {var_name} as string,"));

        Ok(())
    }
}

/// Escapes a string so it can be embedded in a regular C# `"..."` literal.
///
/// Unlike `str::escape_debug`, this only produces escape sequences that C#
/// understands (`escape_debug` writes `\u{..}` for some characters).
fn escape_csharp_string(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            '\0' => escaped.push_str("\\0"),
            c => escaped.push(c),
        }
    }
    escaped
}

#[cfg(test)]
mod tests;
