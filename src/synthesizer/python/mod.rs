// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use crate::cdk::TypeReference;
use crate::code::{CodeBuffer, IndentOptions};
use crate::ir::conditions::ConditionIr;
use crate::ir::constructor::ConstructorParameter;
use crate::ir::importer::ImportInstruction;
use crate::ir::mappings::MappingInstruction;
use crate::ir::outputs::OutputInstruction;
use crate::ir::reference::{Origin, PseudoParameter, Reference};
use crate::ir::resources::{ResourceInstruction, ResourceIr, ResourceType, CFN_CUSTOM_RESOURCE};
use crate::ir::CloudformationProgramIr;
use crate::parser::lookup_table::MappingInnerValue;
use crate::Error;
use indexmap::IndexMap;
use std::borrow::Cow;
use std::collections::HashSet;
use std::io;
use std::rc::Rc;
use voca_rs::case::{camel_case, pascal_case, snake_case};
use voca_rs::Voca;

use super::{ClassType, Synthesizer};

impl ClassType {
    fn base_class_py(&self) -> &'static str {
        match self {
            ClassType::Stack => "Stack",
            ClassType::Construct => "Construct",
        }
    }

    fn super_call_py(&self) -> &'static str {
        match self {
            ClassType::Stack => "super().__init__(scope, construct_id, **kwargs)",
            ClassType::Construct => "super().__init__(scope, construct_id)",
        }
    }

    fn add_transform_call_py(&self, transform: &str) -> String {
        match self {
            ClassType::Stack => format!("Stack.add_transform(self, '{transform}')"),
            ClassType::Construct => format!("Stack.of(self).add_transform('{transform}')"),
        }
    }
}

const INDENT: Cow<'static, str> = Cow::Borrowed("  ");

// reserved python keywords as of 3.13 (https://docs.python.org/3/reference/lexical_analysis.html#keywords)
// if we happen to name a module with one of these keywords, we need to prepend 'aws_' to avoid a name conflict
const KEYWORDS: &[&str] = &[
    "False", "await", "else", "import", "pass", "None", "break", "except", "in", "raise", "True",
    "class", "finally", "is", "return", "and", "continue", "for", "lambda", "try", "as", "def",
    "from", "nonlocal", "while", "assert", "del", "global", "not", "with", "async", "elif", "if",
    "or", "yield",
];

pub struct Python {}

impl Synthesizer for Python {
    fn synthesize(
        &self,
        ir: CloudformationProgramIr,
        output: &mut dyn io::Write,
        class_name: &str,
        class_type: super::ClassType,
    ) -> Result<(), Error> {
        let code = CodeBuffer::default();

        let imports = code.section(true);
        imports.line("from aws_cdk import Stack");
        for import in &ir.imports {
            imports.line(import.to_python()?);
        }
        imports.line("from constructs import Construct");

        let no_echo_parameters = ir
            .constructor
            .inputs
            .iter()
            .filter(|p| p.is_no_echo())
            .map(|p| p.logical_id.clone())
            .collect();
        let context = &mut PythonContext::with_imports(imports, class_type, no_echo_parameters);

        if let Some(description) = &ir.description {
            let comment = code.pydoc();
            comment.line(escape_docstring(description));
        }
        let class = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("class {class_name}({}):", class_type.base_class_py()).into()),
            trailing: Some("".into()),
            trailing_newline: true,
        });

        let ctor = class.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(
                "def __init__(self, scope: Construct, construct_id: str, **kwargs) -> None:"
                    .to_string()
                    .into(),
            ),
            trailing: Some("".into()),
            trailing_newline: true,
        });
        ctor.line(class_type.super_call_py());

        let have_default_or_special_type_params = &ir
            .constructor
            .inputs
            .iter()
            .filter(|p| p.constructor_type.contains("AWS::") || p.default_value.is_some())
            .collect::<Vec<&ConstructorParameter>>();
        if !have_default_or_special_type_params.is_empty() {
            ctor.newline();
            // props are handled weirdly in python. Python doesn't have interfaces so we try and retrieve
            // the props from kwargs, and default to None or a default value if one is given.
            ctor.line("# Applying default props");
            let obj = ctor.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some("props = {".into()),
                trailing: Some("}".into()),
                trailing_newline: true,
            });
            for param in have_default_or_special_type_params {
                let name = &param.name;
                if param.is_cfn_parameter() {
                    // References to NoEcho parameters already add `.value_as_string`,
                    // so only the other CfnParameters are unwrapped here.
                    let trailing = if param.is_no_echo() {
                        "),"
                    } else if param.constructor_type.contains("List") {
                        ").value_as_list,"
                    } else {
                        ").value_as_string,"
                    };
                    let cfn_param = obj.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(
                            format!("'{name}': cdk.CfnParameter(self, '{}', ", param.logical_id)
                                .into(),
                        ),
                        trailing: Some(trailing.into()),
                        trailing_newline: true,
                    });
                    cfn_param.line(format!("type = '{}',", param.constructor_type));
                    if let Some(v) = &param.default_value {
                        cfn_param.line(format!(
                            "default = str(kwargs.get('{name}', '{}')),",
                            escape_str(v)
                        ));
                    } else {
                        cfn_param.line(format!("default = str(kwargs.get('{name}')),"));
                    };
                    if let Some(v) = &param.description {
                        cfn_param.line(format!("description = '{}',", escape_str(v)));
                    };
                    if let Some(values) = &param.allowed_values {
                        let values: Vec<String> = values
                            .iter()
                            .map(|v| format!("'{}'", escape_str(v)))
                            .collect();
                        cfn_param.line(format!("allowed_values = [{}],", values.join(", ")));
                    }
                    if let Some(v) = &param.allowed_pattern {
                        cfn_param.line(format!("allowed_pattern = '{}',", escape_str(v)));
                    }
                    if let Some(v) = &param.constraint_description {
                        cfn_param.line(format!("constraint_description = '{}',", escape_str(v)));
                    }
                    for (key, value) in [
                        ("min_length", &param.min_length),
                        ("max_length", &param.max_length),
                        ("min_value", &param.min_value),
                        ("max_value", &param.max_value),
                    ] {
                        if let Some(n) = value.as_deref().and_then(super::constraint_number) {
                            cfn_param.line(format!("{key} = {n},"));
                        }
                    }
                    if let Some(v) = &param.no_echo {
                        cfn_param.line(format!("no_echo = {},", v._pascal_case()));
                    };
                } else {
                    let value = match &param.default_value {
                        None => "".to_owned(),
                        Some(value) => {
                            let value = match param.constructor_type.as_str() {
                                "String" => format!("'{}'", escape_str(value)),
                                "List<Number>" => format!("[{value}]"),
                                "CommaDelimitedList" => format!(
                                    "[{}]",
                                    value
                                        .split(',')
                                        .map(|v| format!("'{}'", escape_str(v)))
                                        .collect::<Vec<String>>()
                                        .join(",")
                                ),
                                "Boolean" => pascal_case(value),
                                _ => value.clone(),
                            };
                            value
                        }
                    };

                    obj.line(format!("'{name}': kwargs.get('{name}', {value}),"));
                };
            }
        }

        if !ir.transforms.is_empty() {
            ctor.newline();
            ctor.line("# Transforms");

            for transform in &ir.transforms {
                ctor.line(class_type.add_transform_call_py(transform))
            }
        }

        emit_mappings(&ctor, &ir);

        if !ir.conditions.is_empty() {
            ctor.newline();
            ctor.line("# Conditions");

            for cond in &ir.conditions {
                let synthed = synthesize_condition_recursive(&cond.value, class_type);
                ctor.line(format!("{} = {}", snake_case(&cond.name), synthed));
            }
        }

        ctor.newline();
        ctor.line("# Resources");

        let mut is_first_resource = true;
        for reference in &ir.resources {
            if is_first_resource {
                is_first_resource = false;
            } else {
                ctor.newline();
            }
            if matches!(reference.resource_type, ResourceType::Custom(_)) {
                emit_custom_resource(context, &ctor, reference);
            } else {
                emit_resource(context, &ctor, reference);
            }
        }

        if !ir.outputs.is_empty() {
            ctor.newline();
            ctor.line("# Outputs");

            for op in &ir.outputs {
                let var_name = snake_case(&op.name);
                let cond = op.condition.as_ref().map(|s| snake_case(s));
                if let Some(description) = &op.description {
                    let comment = ctor.pydoc();
                    comment.line(escape_docstring(description));
                }
                if let Some(cond) = &cond {
                    ctor.text(format!("self.{var_name} = "));
                    emit_resource_ir(context, &ctor, &op.value, Some(""));
                    ctor.line(format!(" if {cond} else None"));
                } else {
                    ctor.text(format!("self.{var_name} = "));
                    emit_resource_ir(context, &ctor, &op.value, Some("\n"));
                }

                if let Some(cond) = cond {
                    let indented = ctor.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(format!("if ({cond}):").into()),
                        trailing: Some("".into()),
                        trailing_newline: true,
                    });
                    emit_cfn_output(context, &indented, op, &var_name);
                } else {
                    emit_cfn_output(context, &ctor, op, &var_name);
                }
                ctor.newline();
            }
        }

        Ok(code.write(output)?)
    }
}

fn emit_cfn_output(
    context: &mut PythonContext,
    output: &CodeBuffer,
    op: &OutputInstruction,
    var_name: &str,
) {
    let output = output.indent_with_options(IndentOptions {
        indent: INDENT,
        leading: Some(format!("cdk.CfnOutput(self, 'CfnOutput{}', ", op.name).into()),
        trailing: Some(")".into()),
        trailing_newline: true,
    });

    output.line(format!("key = '{}',", op.name));
    if let Some(description) = &op.description {
        output.line(format!("description = '{}',", escape_str(description)));
    }
    if let Some(export) = &op.export {
        output.text("export_name = ");
        emit_resource_ir(context, &output, export, Some(",\n"));
    }
    // str() spells booleans `True` and `False`, but CloudFormation and the TypeScript output use
    // `true` and `false`. Other values can be tokens, which must not be lowercased.
    if is_boolean(&op.value) {
        output.line(format!("value = str(self.{var_name}).lower(),"));
    } else {
        output.line(format!("value = str(self.{var_name}),"));
    }
}

fn is_boolean(value: &ResourceIr) -> bool {
    match value {
        ResourceIr::Bool(_) => true,
        ResourceIr::If(_, if_true, if_false) => is_boolean(if_true) && is_boolean(if_false),
        _ => false,
    }
}

impl ImportInstruction {
    fn to_python(&self) -> Result<String, Error> {
        let import = match self.organization.as_str() {
            "AWS" => match &self.service {
                Some(service) => {
                    let s = service.to_lowercase();
                    if KEYWORDS.contains(&s.as_str()) {
                        format!("import aws_cdk.aws_{s} as aws_{s}").to_string()
                    } else {
                        format!("import aws_cdk.aws_{s} as {s}").to_string()
                    }
                }
                None => "import aws_cdk as cdk".to_string(),
            },
            "Alexa" => {
                let s = self.service.as_ref().unwrap().to_lowercase();
                format!("import alexa_{s} as ask from {s}").to_string()
            }
            org => {
                return Err(Error::ImportInstructionError {
                    message: format!("Expected organization to be AWS or Alexa. Found {org}"),
                })
            }
        };
        Ok(import)
    }
}

struct PythonContext {
    imports: Rc<CodeBuffer>,
    imports_base64: bool,
    class_type: ClassType,
    /// Logical ids of the `NoEcho` parameters, whose props hold the `CfnParameter` itself.
    no_echo_parameters: HashSet<String>,
}

impl PythonContext {
    fn with_imports(
        imports: Rc<CodeBuffer>,
        class_type: ClassType,
        no_echo_parameters: HashSet<String>,
    ) -> Self {
        Self {
            imports,
            imports_base64: false,
            class_type,
            no_echo_parameters,
        }
    }

    fn import_base64(&mut self) {
        if self.imports_base64 {
            return;
        }
        self.imports.line("import base64");
        self.imports_base64 = true;
    }
}

trait PythonCodeBuffer {
    fn pydoc(&self) -> Rc<CodeBuffer>;
}

impl PythonCodeBuffer for CodeBuffer {
    #[inline]
    fn pydoc(&self) -> Rc<CodeBuffer> {
        self.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some("\"\"\"".into()),
            trailing: Some("\"\"\"".into()),
            trailing_newline: true,
        })
    }
}

fn emit_mappings(output: &CodeBuffer, ir: &CloudformationProgramIr) {
    if ir.mappings.is_empty() {
        return;
    }

    output.newline();
    output.line("# Mappings");

    for mapping in &ir.mappings {
        let table = output.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("{var} = {{", var = camel_case(&mapping.name)).into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        emit_mapping_instruction(table, mapping);

        if ir.has_deploy_time_lookup(&mapping.name, ResourceIr::is_deploy_time_lookup) {
            output.line(format!(
                "{var}CfnMapping = cdk.CfnMapping(self, '{name}', mapping={var})",
                name = escape_str(&mapping.name),
                var = camel_case(&mapping.name)
            ));
        }
    }
}

fn emit_mapping_instruction(output: Rc<CodeBuffer>, mapping_instruction: &MappingInstruction) {
    for (name, inner_mapping) in &mapping_instruction.map {
        let output = output.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("'{}': {{", escape_str(name)).into()),
            trailing: Some("},".into()),
            trailing_newline: true,
        });
        emit_inner_mapping(output, inner_mapping);
    }
}

fn emit_inner_mapping(output: Rc<CodeBuffer>, inner_mapping: &IndexMap<String, MappingInnerValue>) {
    for (name, value) in inner_mapping {
        match value {
            MappingInnerValue::Bool(_) => output.line(format!(
                "'{key}': {value},",
                key = escape_str(name),
                value = capitalize(&value.to_string())
            )),
            MappingInnerValue::String(s) => output.line(format!(
                "'{key}': '{value}',",
                key = escape_str(name),
                value = escape_str(s)
            )),
            MappingInnerValue::List(items) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|item| format!("'{}'", escape_str(item)))
                    .collect();
                output.line(format!(
                    "'{key}': [{items}],",
                    key = escape_str(name),
                    items = items.join(",")
                ))
            }
            _ => output.line(format!("'{key}': {value},", key = escape_str(name))),
        }
    }
}

fn synthesize_condition_recursive(val: &ConditionIr, class_type: ClassType) -> String {
    match val {
        ConditionIr::And(x) => {
            let a: Vec<String> = x
                .iter()
                .map(|v| synthesize_condition_recursive(v, class_type))
                .collect();

            let inner = a.join(" and ");
            format!("({inner})")
        }
        ConditionIr::Equals(a, b) => {
            format!(
                "{} == {}",
                synthesize_condition_recursive(a.as_ref(), class_type),
                synthesize_condition_recursive(b.as_ref(), class_type)
            )
        }
        ConditionIr::Not(x) => {
            if x.is_simple() {
                format!(
                    "not {}",
                    synthesize_condition_recursive(x.as_ref(), class_type)
                )
            } else {
                format!(
                    "not ({})",
                    synthesize_condition_recursive(x.as_ref(), class_type)
                )
            }
        }
        ConditionIr::Or(x) => {
            let a: Vec<String> = x
                .iter()
                .map(|v| synthesize_condition_recursive(v, class_type))
                .collect();

            let inner = a.join(" or ");
            format!("({inner})")
        }
        ConditionIr::Str(x) => {
            format!("'{}'", escape_str(x))
        }
        ConditionIr::Condition(x) => snake_case(x),
        ConditionIr::Ref(x) => match x.origin {
            // references to other conditions are plain python variables
            Origin::Condition => snake_case(&x.to_python(class_type)),
            _ => x.to_python(class_type).into(),
        },
        ConditionIr::Map(named_resource, l1, l2) => {
            format!(
                "{}[{}][{}]",
                snake_case(named_resource),
                synthesize_condition_recursive(l1.as_ref(), class_type),
                synthesize_condition_recursive(l2.as_ref(), class_type)
            )
        }
        ConditionIr::Split(sep, l1) => {
            let str = synthesize_condition_recursive(l1.as_ref(), class_type);
            // `str` is already generated Python, so only the separator is escaped.
            format!("{str}.split('{sep}')", sep = escape_str(sep))
        }
        ConditionIr::Select(index, l1) => {
            let str = synthesize_condition_recursive(l1.as_ref(), class_type);
            format!("cdk.Fn.select({index}, {str})")
        }
    }
}

impl Reference {
    fn to_python(&self, class_type: ClassType) -> Cow<'static, str> {
        match &self.origin {
            Origin::CfnParameter | Origin::Parameter => {
                format!("props['{}']", camel_case(&self.name)).into()
            }
            Origin::LogicalId { .. } => {
                format!("{var}{chain}ref", var = camel_case(&self.name), chain = ".").into()
            }
            Origin::Condition => camel_case(&self.name).into(),
            Origin::PseudoParameter(x) => {
                let prefix = if class_type == ClassType::Construct {
                    "Stack.of(self)."
                } else {
                    "self."
                };
                match x {
                    PseudoParameter::Partition => format!("{}partition", prefix).into(),
                    PseudoParameter::Region => format!("{}region", prefix).into(),
                    PseudoParameter::StackId => format!("{}stack_id", prefix).into(),
                    PseudoParameter::StackName => format!("{}stack_name", prefix).into(),
                    PseudoParameter::URLSuffix => format!("{}url_suffix", prefix).into(),
                    PseudoParameter::AccountId => format!("{}account", prefix).into(),
                    PseudoParameter::NotificationArns => {
                        format!("{}notification_arns", prefix).into()
                    }
                }
            }
            Origin::GetAttribute {
                conditional: _,
                attribute,
                is_custom_resource,
            } => {
                if *is_custom_resource {
                    format!(
                        "{var_name}{chain}get_att('{attribute}').to_string()",
                        var_name = camel_case(&self.name),
                        chain = ".",
                    )
                } else {
                    format!(
                        "{var_name}{chain}attr_{name}",
                        var_name = camel_case(&self.name),
                        chain = ".",
                        name = snake_case(attribute)
                    )
                }
            }
            .into(),
        }
    }
}

fn emit_custom_resource(
    context: &mut PythonContext,
    output: &CodeBuffer,
    reference: &ResourceInstruction,
) {
    let var_name = camel_case(&reference.name);
    let resource_type_name = match &reference.resource_type {
        ResourceType::Custom(name) => name.clone(),
        _ => unreachable!("emit_custom_resource called with non-custom resource"),
    };

    // Extract ServiceToken property
    let service_token = reference.properties.get("ServiceToken");

    let maybe_undefined = if let Some(cond) = &reference.condition {
        output.line(format!(
            "{var_name} = cdk.CfnCustomResource(self, '{}',",
            escape_str(&reference.name)
        ));

        let props_output = output.indent(INDENT);
        if let Some(token) = service_token {
            props_output.text("service_token = ");
            emit_resource_ir(context, &props_output, token, Some(",\n"));
        }

        props_output.line(format!(") if {} else None", snake_case(cond)));

        true
    } else {
        output.line(format!(
            "{var_name} = cdk.CfnCustomResource(self, '{}',",
            escape_str(&reference.name)
        ));

        let props_output = output.indent(INDENT);
        if let Some(token) = service_token {
            props_output.text("service_token = ");
            emit_resource_ir(context, &props_output, token, Some(",\n"));
        }

        props_output.line(")");

        false
    };

    // CfnCustomResource synthesizes as AWS::CloudFormation::CustomResource by default.
    // Override the type to match the original Custom::XXX type from the input template.
    // Skipped for AWS::CloudFormation::CustomResource since the type is already correct.
    // For conditional resources, all post-construction calls must be inside the None guard.
    if maybe_undefined
        && (resource_type_name != CFN_CUSTOM_RESOURCE
            || reference
                .properties
                .keys()
                .any(|name| name != "ServiceToken")
            || has_resource_attributes(reference))
    {
        output.line(format!("if ({var_name} is not None):"));
        let indented = output.indent(INDENT);
        if resource_type_name != CFN_CUSTOM_RESOURCE {
            indented.line(format!(
                "{var_name}.add_override('Type', 'Custom::{resource_type_name}')"
            ));
        }
        for (name, value) in &reference.properties {
            if name != "ServiceToken" {
                indented.text(format!(
                    "{var_name}.add_property_override('{}', ",
                    escape_str(name)
                ));
                emit_resource_ir(context, &indented, value, Some(")\n"));
            }
        }
        emit_resource_attributes(context, &indented, reference, &var_name);
    } else {
        if resource_type_name != CFN_CUSTOM_RESOURCE {
            output.line(format!(
                "{var_name}.add_override('Type', 'Custom::{resource_type_name}')"
            ));
        }
        for (name, value) in &reference.properties {
            if name != "ServiceToken" {
                output.text(format!(
                    "{var_name}.add_property_override('{}', ",
                    escape_str(name)
                ));
                emit_resource_ir(context, output, value, Some(")\n"));
            }
        }
        emit_resource_attributes(context, output, reference, &var_name);
    }
}

fn emit_resource(
    context: &mut PythonContext,
    output: &CodeBuffer,
    reference: &ResourceInstruction,
) {
    let var_name = camel_case(&reference.name);
    // lambda is a reserved keyword in python. If we encounter it or another keyword, we prepend 'aws_'
    let mut service: String = reference.resource_type.service().to_lowercase();
    if KEYWORDS.contains(&service.as_str()) {
        service = format!("aws_{}", reference.resource_type.service().to_lowercase());
    }
    let maybe_undefined = if let Some(cond) = &reference.condition {
        output.line(format!(
            "{var_name} = {service}.Cfn{rtype}(self, '{}',",
            escape_str(&reference.name),
            rtype = reference.resource_type.type_name()
        ));

        let output = output.indent(INDENT);

        let mid_output = output.indent(INDENT);
        emit_resource_props(context, mid_output.indent(INDENT), &reference.properties);
        mid_output.line(format!(") if {} else None", snake_case(cond)));

        true
    } else {
        output.line(format!(
            "{var_name} = {service}.Cfn{rtype}(self, '{}',",
            escape_str(&reference.name),
            rtype = reference.resource_type.type_name()
        ));

        let output = output.indent(INDENT);

        let mid_output = output.indent(INDENT);
        emit_resource_props(context, mid_output.indent(INDENT), &reference.properties);
        mid_output.line(")");

        false
    };

    if maybe_undefined && has_resource_attributes(reference) {
        output.line(format!("if ({var_name} is not None):"));
        let indented = output.indent(INDENT);
        emit_resource_attributes(context, &indented, reference, &var_name);
    } else {
        emit_resource_attributes(context, output, reference, &var_name);
    }
}

fn has_resource_attributes(reference: &ResourceInstruction) -> bool {
    reference.metadata.is_some()
        || reference.update_policy.is_some()
        || reference.deletion_policy.is_some()
        || reference.update_replace_policy.is_some()
        || !reference.dependencies.is_empty()
}

fn emit_resource_attributes(
    context: &mut PythonContext,
    output: &CodeBuffer,
    reference: &ResourceInstruction,
    var_name: &str,
) {
    if let Some(metadata) = &reference.metadata {
        let md = output.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("{var_name}.cfn_options.metadata = {{").into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });
        emit_resource_metadata(context, md, metadata);
    }

    if let Some(update_policy) = &reference.update_policy {
        output.text(format!("{var_name}.cfn_options.update_policy = "));
        emit_resource_ir(context, output, update_policy, Some(""));
    }

    if let Some(deletion_policy) = &reference.deletion_policy {
        output.line(format!(
            "{var_name}.cfn_options.deletion_policy = cdk.CfnDeletionPolicy.{deletion_policy}"
        ));
    }

    if let Some(update_replace_policy) = &reference.update_replace_policy {
        output.line(format!(
            "{var_name}.cfn_options.update_replace_policy = cdk.CfnDeletionPolicy.{update_replace_policy}"
        ));
    }

    if !reference.dependencies.is_empty() {
        for dependency in &reference.dependencies {
            output.line(format!(
                "{var_name}.add_dependency({})",
                camel_case(dependency)
            ));
        }
    }
}

fn emit_resource_metadata(
    context: &mut PythonContext,
    output: Rc<CodeBuffer>,
    metadata: &ResourceIr,
) {
    match metadata {
        ResourceIr::Object(_, entries) => {
            for (name, value) in entries {
                output.text(format!("'{name}': "));
                emit_resource_ir(context, &output, value, Some(",\n"));
            }
        }
        unsupported => output.line(format!("\"\"\" {unsupported:?} \"\"\"")),
    }
}

fn emit_resource_props<S>(
    context: &mut PythonContext,
    output: Rc<CodeBuffer>,
    props: &IndexMap<String, ResourceIr, S>,
) {
    for (name, prop) in props {
        output.text(format!("{} = ", snake_case(name)));
        emit_resource_ir(context, &output, prop, Some(",\n"));
    }
}

fn emit_resource_ir(
    context: &mut PythonContext,
    output: &CodeBuffer,
    value: &ResourceIr,
    trailer: Option<&str>,
) {
    match value {
        // Literal values
        ResourceIr::Null => output.text("None"),
        ResourceIr::Bool(bool) => output.text(capitalize(&bool.to_string())),
        ResourceIr::Double(float) => output.text(format!("{float}")),
        ResourceIr::Number(int) => output.text(int.to_string()),
        ResourceIr::String(str) => output.text(format!("'{}'", escape_str(str))),

        // Collection values
        ResourceIr::Array(_, array) => {
            let arr = output.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some("[".into()),
                trailing: Some("]".into()),
                trailing_newline: false,
            });
            for item in array {
                emit_resource_ir(context, &arr, item, Some(",\n"));
            }
        }
        ResourceIr::Object(structure, entries) => {
            let obj = output.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some("{".into()),
                trailing: Some("}".into()),
                trailing_newline: false,
            });
            for (name, value) in entries {
                match structure {
                    TypeReference::Primitive(_) | TypeReference::Map(_) => {
                        obj.text(format!("'{name}': "));
                    }
                    _ => {
                        obj.text(format!("'{key}': ", key = camel_case(name)));
                    }
                }
                emit_resource_ir(context, &obj, value, Some(",\n"));
            }
        }

        // Intrinsics
        ResourceIr::Base64(base64) => match base64.as_ref() {
            ResourceIr::String(b64) => {
                context.import_base64();
                output.text(format!("base64.b64decode('{}')", escape_str(b64)))
            }
            other => {
                output.text("cdk.Fn.base64(");
                emit_resource_ir(context, output, other, None);
                output.text(")")
            }
        },
        ResourceIr::Cidr(ip_range, count, mask) => {
            output.text("cdk.Fn.cidr(");
            emit_resource_ir(context, output, ip_range, None);
            output.text(", ");
            emit_resource_ir(context, output, count, None);
            output.text(", str(");
            emit_resource_ir(context, output, mask, None);
            output.text("))")
        }
        ResourceIr::GetAZs(region) => {
            output.text("cdk.Fn.get_azs(");
            emit_resource_ir(context, output, region, None);
            output.text(")")
        }
        ResourceIr::If(cond_name, if_true, if_false) => {
            emit_resource_ir(context, output, if_true, None);
            output.text(format!(" if {} else ", snake_case(cond_name)));
            emit_resource_ir(context, output, if_false, None)
        }
        ResourceIr::ImportValue(import) => {
            output.text("cdk.Fn.import_value(");
            emit_resource_ir(context, output, import, None);
            output.text(")");
        }
        ResourceIr::Join(sep, list) => {
            let items = output.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some(format!("'{sep}'.join([", sep = escape_str(sep)).into()),
                trailing: Some("])".into()),
                trailing_newline: false,
            });
            for item in list {
                emit_resource_ir(context, &items, item, Some(",\n"));
            }
        }
        ResourceIr::Map(name, tlk, slk) if ResourceIr::is_deploy_time_lookup(tlk, slk) => {
            output.text(format!("{}CfnMapping.find_in_map(", camel_case(name)));
            emit_resource_ir(context, output, tlk, None);
            output.text(", ");
            emit_resource_ir(context, output, slk, None);
            output.text(")")
        }
        ResourceIr::Map(name, tlk, slk) => {
            output.text(format!("{}[", camel_case(name)));
            emit_resource_ir(context, output, tlk, None);
            output.text("][");
            emit_resource_ir(context, output, slk, None);
            output.text("]")
        }
        ResourceIr::Select(idx, list) => match list.as_ref() {
            ResourceIr::Array(_, array) => {
                if *idx <= array.len() {
                    emit_resource_ir(context, output, &array[*idx], None)
                } else {
                    output.text("None")
                }
            }
            other => {
                output.text("cdk.Fn.select(");
                output.text(idx.to_string());
                output.text(", ");
                emit_resource_ir(context, output, other, None);
                output.text(")")
            }
        },
        ResourceIr::Split(sep, str) => match str.as_ref() {
            ResourceIr::String(str) => {
                output.text(format!("'{str}'", str = escape_str(str)));
                output.text(format!(".split('{sep}')", sep = escape_str(sep)))
            }
            other => {
                output.text(format!("cdk.Fn.split('{sep}', ", sep = escape_str(sep)));
                emit_resource_ir(context, output, other, None);
                output.text(")")
            }
        },
        ResourceIr::Sub(parts) => {
            // Everything inside the literal is written raw, so the surrounding
            // indentation doesn't end up in the string.
            output.text("f\"\"\"");
            for part in parts {
                match part {
                    ResourceIr::String(lit) => output.raw_text(escape_f_string_literal(lit)),
                    other => {
                        output.raw_text("{");
                        emit_resource_ir(context, output, other, None);
                        output.raw_text("}");
                    }
                }
            }
            output.raw_text("\"\"\"")
        }

        // References
        ResourceIr::Ref(reference) => {
            output.text(reference.to_python(context.class_type));
            if reference.origin == Origin::CfnParameter
                && context.no_echo_parameters.contains(&reference.name)
            {
                output.text(".value_as_string");
            }
        }
    }
    if let Some(trailer) = trailer {
        output.text(trailer.to_owned())
    }
}

/// Escapes text for the inside of a single-quoted Python string literal.
///
/// Rust's `escape_debug` emits `\u{XXXX}` for non-printable characters, which is
/// not valid Python, so those are rewritten as `\xXX`, `\uXXXX` or `\UXXXXXXXX`.
fn escape_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let escaped = c.escape_debug().to_string();
        if c == '\0' {
            // `\0` followed by a digit would be parsed as an octal escape.
            out.push_str("\\x00");
        } else if escaped.starts_with("\\u{") {
            match c as u32 {
                n if n <= 0xff => out.push_str(&format!("\\x{n:02x}")),
                n if n <= 0xffff => out.push_str(&format!("\\u{n:04x}")),
                n => out.push_str(&format!("\\U{n:08x}")),
            }
        } else {
            out.push_str(&escaped);
        }
    }
    out
}

/// Escapes text for the inside of a triple-quoted docstring. Every `"` is escaped
/// so a description can neither end the docstring early nor leave a stray quote
/// next to the closing delimiter.
fn escape_docstring(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Escapes text for the inside of a triple-quoted Python f-string. Every `"` is
/// escaped so a literal can never end the string early.
fn escape_f_string_literal(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('{', "{{")
        .replace('}', "}}")
        .replace('\r', "\\r")
}

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

#[cfg(test)]
mod tests;
