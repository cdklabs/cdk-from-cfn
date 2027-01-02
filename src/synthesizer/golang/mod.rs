// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
#![allow(unused_variables)]

use crate::cdk::{ItemType, Primitive, Schema, TypeReference};
use crate::code::{CodeBuffer, IndentOptions};
use crate::ir::conditions::ConditionIr;
use crate::ir::constructor::ConstructorParameter;
use crate::ir::importer::ImportInstruction;
use crate::ir::mappings::OutputType;
use crate::ir::reference::{Origin, PseudoParameter, Reference};
use crate::ir::resources::{find_references, ResourceInstruction, ResourceIr, CFN_CUSTOM_RESOURCE};
use crate::ir::CloudformationProgramIr;
use crate::parser::lookup_table::MappingInnerValue;
use crate::Error;
use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::rc::Rc;
use voca_rs::case::{camel_case, pascal_case, snake_case};

use super::{ClassType, Synthesizer};

impl ClassType {
    fn base_struct_golang(&self) -> &'static str {
        match self {
            ClassType::Stack => "cdk.Stack",
            ClassType::Construct => "constructs.Construct",
        }
    }

    fn props_embed_golang(&self) -> &'static str {
        match self {
            ClassType::Stack => "cdk.StackProps",
            ClassType::Construct => "",
        }
    }

    fn add_transform_call_golang(&self, transform: &str) -> String {
        match self {
            ClassType::Stack => {
                format!("stack.AddTransform(jsii.String({}))", go_string(transform))
            }
            ClassType::Construct => {
                format!(
                    "cdk.Stack_Of(construct).AddTransform(jsii.String({}))",
                    go_string(transform)
                )
            }
        }
    }
}

const INDENT: Cow<'static, str> = Cow::Borrowed("\t");
const TERNARY: &str = "ifCondition";
const CFN_STRING: &str = "cfnString";

pub struct Golang<'a> {
    schema: &'a Schema,
}

impl<'a> Golang<'a> {
    pub fn new(schema: &'a Schema) -> Self {
        Self { schema }
    }
}

impl Default for Golang<'_> {
    fn default() -> Self {
        Self::new(Schema::builtin())
    }
}

impl Synthesizer for Golang<'_> {
    fn synthesize(
        &self,
        ir: CloudformationProgramIr,
        into: &mut dyn io::Write,
        class_name: &str,
        class_type: super::ClassType,
    ) -> Result<(), Error> {
        let code = CodeBuffer::default();

        code.line("package main");
        code.newline();

        let imports = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some("import (".into()),
            trailing: Some(")".into()),
            trailing_newline: true,
        });
        let stdlib_imports = imports.section(false);

        for import in &ir.imports {
            imports.line(import.to_golang()?);
        }
        // The usual imports of constructs library & jsii runtime
        imports.line("\"github.com/aws/constructs-go/constructs/v10\"");
        imports.line("\"github.com/aws/jsii-runtime-go\"");

        code.newline();

        let props = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("type {class_name}Props struct {{").into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });
        let props_embed = class_type.props_embed_golang();
        if !props_embed.is_empty() {
            props.line(props_embed); // Extends cdk.StackProps only in stack mode
        }
        for param in &ir.constructor.inputs {
            if let Some(description) = &param.description {
                props.indent("/// ".into()).line(description.to_owned());
            }
            props.line(param.to_golang_field());
        }
        code.newline();

        if let Some(description) = &ir.description {
            code.indent("/// ".into()).line(description.to_owned());
        }
        let class = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("type {class_name} struct {{").into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });
        class.line(class_type.base_struct_golang());
        for output in &ir.outputs {
            if let Some(description) = &output.description {
                class.indent("/// ".into()).line(description.to_owned());
            }
            class.line(format!(
                "{name} interface{{}} // TODO: fix to appropriate type",
                name = golang_identifier(&output.name, IdentifierKind::Exported)
            ));
        }
        code.newline();

        let ctor = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(
                format!(
                    "func New{class_name}(scope constructs.Construct, id string, props *{class_name}Props) *{class_name} {{"
                )
                .into(),
            ),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        let context = &mut {
            let fmt = stdlib_imports.section(false);
            let time = stdlib_imports.section(false);
            let blank = stdlib_imports.section(false);
            let ternary = code.section(false);
            GoContext::new(self.schema, fmt, time, blank, ternary, class_type)
        };
        for param in &ir.constructor.inputs {
            context
                .parameter_types
                .insert(param.logical_id.clone(), param.constructor_type.clone());
        }

        for mapping in &ir.mappings {
            let leaf_type = match mapping.output_type() {
                OutputType::Complex => "interface{}",
                OutputType::Consistent(inner) => match inner {
                    MappingInnerValue::Bool(_) => "*bool",
                    MappingInnerValue::Float(_) | MappingInnerValue::Number(_) => "*float64",
                    MappingInnerValue::String(_) => "*string",
                    MappingInnerValue::List(_) => "[]*string",
                },
            };
            context
                .mapping_types
                .insert(mapping.name.clone(), leaf_type);

            let used = ir.uses_map_table(&mapping.name);
            if !used {
                // Go is merciless about dead stores... so we comment out unused maps...
                ctor.line("/*");
            }
            let map = ctor.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some(
                    format!(
                        "{} := map[string]map[string]{leaf_type}{{",
                        golang_identifier(&mapping.name, IdentifierKind::Unexported)
                    )
                    .into(),
                ),
                trailing: Some("}".into()),
                trailing_newline: true,
            });
            for (key, inner) in &mapping.map {
                let inner_map = map.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(format!("{}: map[string]{leaf_type}{{", go_string(key)).into()),
                    trailing: Some("},".into()),
                    trailing_newline: true,
                });
                for (key, value) in inner {
                    inner_map.text(format!("{}: ", go_string(key)));
                    match value {
                        MappingInnerValue::Bool(bool) => {
                            inner_map.text(format!("jsii.Bool({bool})"))
                        }
                        MappingInnerValue::Number(num) => {
                            inner_map.text(format!("jsii.Number({num})"))
                        }
                        MappingInnerValue::Float(num) => {
                            inner_map.text(format!("jsii.Number({num})"))
                        }
                        MappingInnerValue::String(str) => {
                            inner_map.text(format!("jsii.String({})", go_string(str)))
                        }
                        MappingInnerValue::List(items) => {
                            let list = inner_map.indent_with_options(IndentOptions {
                                indent: INDENT,
                                leading: Some("[]*string{".into()),
                                trailing: Some("}".into()),
                                trailing_newline: false,
                            });
                            for item in items {
                                list.line(format!("jsii.String({}),", go_string(item)));
                            }
                        }
                    }
                    inner_map.line(",");
                }
            }
            if !used {
                ctor.line("*/");
            }
            ctor.newline();
        }
        match class_type {
            ClassType::Stack => {
                ctor.line("var sprops cdk.StackProps");
                let props_not_nil_block = ctor.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some("if props != nil {".into()),
                    trailing: Some("}".into()),
                    trailing_newline: true,
                });
                props_not_nil_block.line("sprops = props.StackProps");
                ctor.line("stack := cdk.NewStack(scope, &id, &sprops)");
            }
            ClassType::Construct => {
                ctor.line("construct := constructs.NewConstruct(scope, &id)");
            }
        }
        ctor.newline();

        for mapping in &ir.mappings {
            if !ir.has_deploy_time_lookup(&mapping.name, is_deploy_time_lookup) {
                continue;
            }
            let scope_var = match class_type {
                ClassType::Stack => "stack",
                ClassType::Construct => "construct",
            };
            let var = golang_identifier(&mapping.name, IdentifierKind::Unexported);
            ctor.line(format!(
                "{var}CfnMapping := cdk.NewCfnMapping({scope_var}, jsii.String({}), nil)",
                go_string(&mapping.name)
            ));
            let outer = ctor.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some(format!("for topLevelKey, values := range {var} {{").into()),
                trailing: Some("}".into()),
                trailing_newline: true,
            });
            outer
                .indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some("for secondLevelKey, value := range values {".into()),
                    trailing: Some("}".into()),
                    trailing_newline: true,
                })
                .line(format!(
                    "{var}CfnMapping.SetValue(jsii.String(topLevelKey), jsii.String(secondLevelKey), value)"
                ));
            ctor.newline();
        }

        if !ir.transforms.is_empty() {
            for transform in &ir.transforms {
                ctor.line(class_type.add_transform_call_golang(transform));
            }
            ctor.newline();
        }

        for condition in &ir.conditions {
            ctor.text(format!(
                "{name} := ",
                name = golang_identifier(&condition.name, IdentifierKind::Unexported)
            ));
            condition.value.emit_golang(context, &ctor, None)?;
            ctor.newline();
            ctor.newline();
        }

        for resource in &ir.resources {
            use crate::ir::resources::ResourceType;

            match &resource.resource_type {
                ResourceType::Custom(_) => {
                    emit_custom_resource(context, &ctor, resource, class_type)?;
                }
                _ => {
                    let ns = golang_identifier(
                        resource.resource_type.service(),
                        IdentifierKind::ModuleName,
                    );
                    let class = resource.resource_type.type_name();

                    let prefix = if ir.resources.iter().any(|other| {
                        other.name != resource.name && other.references.contains(&resource.name)
                    }) || ir
                        .outputs
                        .iter()
                        .any(|output| find_references(&output.value).contains(&resource.name))
                    {
                        format!(
                            "{varname} := ",
                            varname = golang_identifier(&resource.name, IdentifierKind::Unexported)
                        )
                    } else {
                        "".into()
                    };
                    let params = ctor.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(format!("{prefix}{ns}.NewCfn{class}(").into()),
                        trailing: Some(")".into()),
                        trailing_newline: true,
                    });
                    let scope_var = match class_type {
                        ClassType::Stack => "stack",
                        ClassType::Construct => "construct",
                    };
                    params.line(format!("{scope_var},"));
                    params.line(format!("jsii.String({}),", go_string(&resource.name)));
                    let props = params.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(format!("&{ns}.Cfn{class}Props{{").into()),
                        trailing: Some("},".into()),
                        trailing_newline: true,
                    });
                    for (name, value) in &resource.properties {
                        props.text(format!(
                            "{}: ",
                            golang_identifier(name, IdentifierKind::Exported)
                        ));
                        value.emit_golang(context, &props, None)?;
                        props.line(",");
                    }
                    ctor.newline();
                }
            }
        }

        for output in &ir.outputs {
            if let Some(export) = &output.export {
                let props = ctor.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(
                        format!(
                            "cdk.NewCfnOutput({}, jsii.String(\"CfnOutput{}\"), &cdk.CfnOutputProps{{",
                            match class_type {
                                ClassType::Stack => "stack",
                                ClassType::Construct => "construct",
                            },
                            output.name
                        )
                        .into(),
                    ),
                    trailing: Some("})".into()),
                    trailing_newline: true,
                });
                props.line(format!("Key: jsii.String({}),", go_string(&output.name)));
                if let Some(description) = &output.description {
                    props.line(format!(
                        "Description: jsii.String({}),",
                        go_string(description)
                    ));
                }
                props.text("ExportName: ");
                export.emit_golang(context, &props, Some(","))?;
                props.text("Value: ");
                output.value.emit_golang(context, &props, Some(","))?;
                ctor.newline();
            }
        }

        let fields = ctor.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("return &{class_name}{{").into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });
        let (base_field, scope_var) = match class_type {
            ClassType::Stack => ("Stack", "stack"),
            ClassType::Construct => ("Construct", "construct"),
        };
        fields.line(format!("{base_field}: {scope_var},"));
        for output in &ir.outputs {
            fields.text(format!(
                "{name}: ",
                name = golang_identifier(&output.name, IdentifierKind::Exported)
            ));
            output.value.emit_golang(context, &fields, None)?;
            fields.line(",");
        }
        code.newline();

        let main_block = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some("func main() {".into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        main_block.line("defer jsii.Close()");
        main_block.newline();
        main_block.line("app := cdk.NewApp(nil)");
        main_block.newline();
        let props = match class_type {
            ClassType::Stack => {
                let split_class_name: Vec<&str> = class_name.split("Stack").collect();
                main_block.line(format!(
                    "New{class_name}(app, \"{}\", &{class_name}Props{{",
                    split_class_name[0]
                ));
                main_block
                    .indent(INDENT)
                    .line("StackProps: cdk.StackProps{");
                main_block.indent(INDENT).indent(INDENT).line("Env: env(),");
                main_block.indent(INDENT).line("},");
                main_block.indent(INDENT)
            }
            ClassType::Construct => {
                // A construct's resources must be in a stack.
                main_block.line(format!(
                    "stack := cdk.NewStack(app, jsii.String(\"{class_name}Stack\"), &cdk.StackProps{{"
                ));
                main_block.indent(INDENT).line("Env: env(),");
                main_block.line("})");
                main_block.line(format!(
                    "New{class_name}(stack, \"{class_name}\", &{class_name}Props{{"
                ));
                main_block.indent(INDENT)
            }
        };
        for param in &ir.constructor.inputs {
            if let Some(default_value) = &param.default_value {
                let value = match param.constructor_type.as_str() {
                    "String" => format!("jsii.String({})", go_string(default_value)),
                    "Number" => match default_value.trim().parse::<f64>() {
                        // Go reads `1000` as an int constant, which overflows for large values,
                        // so only small whole numbers are written that way.
                        Ok(number)
                            if number.is_finite()
                                && number.fract() == 0.0
                                && number.abs() < 1e15 =>
                        {
                            format!("jsii.Number({number})")
                        }
                        Ok(number) if number.is_finite() => format!("jsii.Number({number:?})"),
                        _ => continue,
                    },
                    // Other parameter types are `interface{}` fields.
                    _ => go_string(default_value),
                };
                props.line(format!(
                    "{}: {value},",
                    golang_identifier(&param.name, IdentifierKind::Exported),
                ));
            }
        }
        main_block.line("})");
        main_block.newline();
        main_block.line("app.Synth(nil)");
        code.newline();

        code.line(
            "// env determines the AWS environment (account+region) in which our stack is to",
        );
        code.line("// be deployed. For more information see: https://docs.aws.amazon.com/cdk/latest/guide/environments.html");

        let env_block = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some("func env() *cdk.Environment {".into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        env_block.line("// If unspecified, this stack will be \"environment-agnostic\".");
        env_block
            .line("// Account/Region-dependent features and context lookups will not work, but a");
        env_block.line("// single synthesized template can be deployed anywhere.");
        env_block
            .line("//---------------------------------------------------------------------------");
        env_block.line("return nil");
        env_block.newline();
        env_block
            .line("// Uncomment if you know exactly what account and region you want to deploy");
        env_block.line("// the stack to. This is the recommendation for production stacks.");
        env_block
            .line("//---------------------------------------------------------------------------");
        env_block.line("// return &cdk.Environment{");
        env_block.line("//  Account: jsii.String(\"123456789012\"),");
        env_block.line("//  Region:  jsii.String(\"us-east-1\"),");
        env_block.line("// }");
        env_block.newline();
        env_block
            .line("// Uncomment to specialize this stack for the AWS Account and Region that are");
        env_block.line("// implied by the current CLI configuration. This is recommended for dev");
        env_block.line("// stacks.");
        env_block
            .line("//---------------------------------------------------------------------------");
        env_block.line("// return &cdk.Environment{");
        env_block.line("//  Account: jsii.String(os.Getenv(\"CDK_DEFAULT_ACCOUNT\")),");
        env_block.line("//  Region:  jsii.String(os.Getenv(\"CDK_DEFAULT_REGION\")),");
        env_block.line("// }");

        Ok(code.write(into)?)
    }
}

fn emit_custom_resource(
    context: &mut GoContext,
    output: &CodeBuffer,
    resource: &ResourceInstruction,
    class_type: ClassType,
) -> Result<(), Error> {
    use crate::ir::resources::ResourceType;

    let var_name = golang_identifier(&resource.name, IdentifierKind::Unexported);
    let resource_type_name = match &resource.resource_type {
        ResourceType::Custom(name) => name.clone(),
        _ => unreachable!("emit_custom_resource called with non-custom resource"),
    };

    // Extract ServiceToken property
    let service_token = resource.properties.get("ServiceToken");

    let scope_var = match class_type {
        ClassType::Stack => "stack",
        ClassType::Construct => "construct",
    };

    // Emit constructor
    let params = output.indent_with_options(IndentOptions {
        indent: INDENT,
        leading: Some(
            format!(
                "{var_name} := cdk.NewCfnCustomResource({scope_var}, jsii.String({}), &cdk.CfnCustomResourceProps{{",
                go_string(&resource.name)
            )
            .into(),
        ),
        trailing: Some("})".into()),
        trailing_newline: true,
    });

    if let Some(token) = service_token {
        params.text("ServiceToken: ");
        token.emit_golang(context, &params, Some(","))?;
    }

    // CfnCustomResource synthesizes as AWS::CloudFormation::CustomResource by default.
    // Override the type to match the original Custom::XXX type from the input template.
    // Skipped for AWS::CloudFormation::CustomResource since the type is already correct.
    if resource_type_name != CFN_CUSTOM_RESOURCE {
        let custom_type = format!("Custom::{resource_type_name}");
        output.line(format!(
            "{var_name}.AddOverride(jsii.String(\"Type\"), jsii.String({}))",
            go_string(&custom_type)
        ));
    }

    // Emit custom properties via AddPropertyOverride (excluding ServiceToken which is in constructor)
    for (name, value) in &resource.properties {
        if name != "ServiceToken" {
            output.text(format!(
                "{var_name}.AddPropertyOverride(jsii.String({}), ",
                go_string(name)
            ));
            value.emit_golang(context, output, None)?;
            output.line(")");
        }
    }

    // Handle DeletionPolicy
    if let Some(deletion_policy) = &resource.deletion_policy {
        output.line(format!(
            "{var_name}.CfnOptions().SetDeletionPolicy(cdk.CfnDeletionPolicy_{deletion_policy})"
        ));
    }

    if let Some(update_replace_policy) = &resource.update_replace_policy {
        output.line(format!(
            "{var_name}.CfnOptions().SetUpdateReplacePolicy(cdk.CfnDeletionPolicy_{update_replace_policy})"
        ));
    }

    // Handle Metadata
    if let Some(metadata) = &resource.metadata {
        output.text(format!("{var_name}.CfnOptions().SetMetadata("));
        metadata.emit_golang(context, output, None)?;
        output.line(")");
    }

    // Handle UpdatePolicy
    if let Some(update_policy) = &resource.update_policy {
        output.text(format!("{var_name}.CfnOptions().SetUpdatePolicy("));
        update_policy.emit_golang(context, output, None)?;
        output.line(")");
    }

    // Handle DependsOn
    if !resource.dependencies.is_empty() {
        for dependency in &resource.dependencies {
            output.line(format!(
                "{var_name}.AddDependency({})",
                golang_identifier(dependency, IdentifierKind::Unexported)
            ));
        }
    }

    output.newline();
    Ok(())
}

struct GoContext<'a> {
    schema: &'a Schema,
    fmt: Rc<CodeBuffer>,
    time: Rc<CodeBuffer>,
    blank: Rc<CodeBuffer>,
    /// Helper functions (`ifCondition`, `cfnString`), written after the class.
    ternary: Rc<CodeBuffer>,
    has_fmt: bool,
    has_time: bool,
    has_blank: bool,
    has_ternary: bool,
    has_cfn_string: bool,
    class_type: ClassType,
    /// The CloudFormation type of each parameter, by logical id.
    parameter_types: HashMap<String, String>,
    /// The Go type of the values in each mapping table, by mapping name.
    mapping_types: HashMap<String, &'static str>,
}
impl<'a> GoContext<'a> {
    fn new(
        schema: &'a Schema,
        fmt: Rc<CodeBuffer>,
        time: Rc<CodeBuffer>,
        blank: Rc<CodeBuffer>,
        ternary: Rc<CodeBuffer>,
        class_type: ClassType,
    ) -> Self {
        Self {
            schema,
            fmt,
            time,
            blank,
            ternary,
            has_fmt: false,
            has_time: false,
            has_blank: false,
            has_ternary: false,
            has_cfn_string: false,
            class_type,
            parameter_types: HashMap::new(),
            mapping_types: HashMap::new(),
        }
    }

    fn import_fmt(&mut self) {
        if self.has_fmt {
            return;
        }
        self.fmt.line("\"fmt\"");
        self.has_fmt = true;

        self.insert_blank();
    }

    fn import_time(&mut self) {
        if self.has_time {
            return;
        }
        self.time.line("\"time\"");
        self.has_time = true;

        self.insert_blank();
    }

    fn insert_blank(&mut self) {
        if self.has_blank {
            return;
        }
        self.blank.newline();
        self.has_blank = true;
    }

    fn insert_cfn_string(&mut self) {
        if self.has_cfn_string {
            return;
        }
        self.import_fmt();

        self.ternary.newline();
        let comment = self.ternary.indent("/// ".into());
        comment.line("cfnString returns a value as the string that CloudFormation compares");
        comment.line("in Fn::Equals and uses as a mapping key, such as \"42\" for 42.");
        let block = self.ternary.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(format!("func {CFN_STRING}(value interface{{}}) string {{").into()),
            trailing: Some("}".into()),
            trailing_newline: true,
        });
        block.line("switch v := value.(type) {");
        block.line("case *string:");
        block.indent(INDENT).line("return *v");
        block.line("case *bool:");
        block.indent(INDENT).line("return fmt.Sprint(*v)");
        block.line("case *float64:");
        block
            .indent(INDENT)
            .line(format!("return {CFN_STRING}(*v)"));
        block.line("case float64:");
        block
            .indent(INDENT)
            .indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some("if v == float64(int64(v)) {".into()),
                trailing: Some("}".into()),
                trailing_newline: true,
            })
            .line("return fmt.Sprint(int64(v)) // 1000000, not 1e+06");
        block.line("}");
        block.line("return fmt.Sprint(value)");

        self.has_cfn_string = true;
    }

    fn insert_ternary(&mut self) {
        if self.has_ternary {
            return;
        }

        self.ternary.newline();
        let comment = self.ternary.indent("/// ".into());
        comment.line("ifCondition is a helper function that replicates the ternary");
        comment.line("operator that can be found in other languages. It is conceptually");
        comment.line("equivalent to writing `cond ? whenTrue : whenFalse`, meaning it");
        comment.line("returns `whenTrue` if `cond` is `true`, and `whenFalse` otherwise.");
        let block = self.ternary.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(
                format!("func {TERNARY}[T any](cond bool, whenTrue T, whenFalse T) T {{").into(),
            ),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        block
            .indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some("if cond {".into()),
                trailing: Some("}".into()),
                trailing_newline: true,
            })
            .line("return whenTrue");
        block.line("return whenFalse");

        self.has_ternary = true;
    }
}

trait Inspectable {
    /// Whether the rendered code for this entity uses the named mapping table.
    fn uses_map_table(&self, name: &str) -> bool;
}

impl Inspectable for CloudformationProgramIr {
    fn uses_map_table(&self, name: &str) -> bool {
        self.conditions
            .iter()
            .any(|cond| cond.value.uses_map_table(name))
            || self.resources.iter().any(|res| res.uses_map_table(name))
            || self
                .outputs
                .iter()
                .any(|out| out.value.uses_map_table(name))
    }
}

impl Inspectable for ConditionIr {
    fn uses_map_table(&self, name: &str) -> bool {
        match self {
            ConditionIr::Equals(lhs, rhs) => lhs.uses_map_table(name) || rhs.uses_map_table(name),
            ConditionIr::Not(cond) => cond.uses_map_table(name),
            ConditionIr::And(list) | ConditionIr::Or(list) => {
                list.iter().any(|cond| cond.uses_map_table(name))
            }
            ConditionIr::Map(map_name, _, _) => map_name == name,
            ConditionIr::Condition(_) | ConditionIr::Str(_) | ConditionIr::Ref(_) => false,
            ConditionIr::Split(_, cond) => cond.uses_map_table(name),
            ConditionIr::Select(_, cond) => cond.uses_map_table(name),
        }
    }
}

impl Inspectable for ResourceInstruction {
    fn uses_map_table(&self, name: &str) -> bool {
        self.properties.values().any(|val| val.uses_map_table(name))
            || self
                .metadata
                .as_ref()
                .map(|val| val.uses_map_table(name))
                .unwrap_or(false)
            || self
                .update_policy
                .as_ref()
                .map(|val| val.uses_map_table(name))
                .unwrap_or(false)
    }
}

impl Inspectable for ResourceIr {
    fn uses_map_table(&self, name: &str) -> bool {
        match self {
            Self::Sub(list) => list.iter().any(|val| val.uses_map_table(name)),
            Self::Array(_, list) => list.iter().any(|val| val.uses_map_table(name)),
            Self::Object(_, props) => props.values().any(|val| val.uses_map_table(name)),
            Self::Cidr(range, count, mask) => {
                range.uses_map_table(name)
                    || count.uses_map_table(name)
                    || mask.uses_map_table(name)
            }
            Self::GetAZs(region) => region.uses_map_table(name),
            Self::If(_, when_true, when_false) => {
                when_true.uses_map_table(name) || when_false.uses_map_table(name)
            }
            Self::Join(_, parts) => parts.iter().any(|val| val.uses_map_table(name)),
            Self::Map(map_name, tlk, slk) => {
                map_name == name || tlk.uses_map_table(name) || slk.uses_map_table(name)
            }
            Self::Select(_, list) => list.uses_map_table(name),
            Self::Split(_, text) => text.uses_map_table(name),
            Self::Base64(value) => value.uses_map_table(name),
            Self::Null
            | Self::Bool(_)
            | Self::String(_)
            | Self::Number(_)
            | Self::Double(_)
            | Self::Ref(_)
            | Self::ImportValue(_) => false,
        }
    }
}

impl ImportInstruction {
    fn to_golang(&self) -> Result<String, Error> {
        let mut parts: Vec<String> = vec![
            "github.com".to_string(),
            "aws".to_string(),
            "aws-cdk-go".to_string(),
            "awscdk".to_string(),
            "v2".to_string(),
        ];
        match self.organization.as_str() {
            "AWS" => {
                if let Some(service) = &self.service {
                    parts.push(format!("aws{}", service.to_lowercase()));
                }
            }
            "Alexa" => parts.push(format!(
                "alexa{}",
                self.service.as_ref().unwrap().to_lowercase()
            )),
            org => {
                return Err(Error::ImportInstructionError {
                    message: format!("Expected organization to be AWS or Alexa. Found {org}"),
                })
            }
        }

        Ok(format!(
            "{} \"{}\"",
            self.service
                .as_ref()
                .unwrap_or(&"cdk".to_string())
                .to_lowercase(),
            parts.join("/")
        ))
    }
}

impl ConstructorParameter {
    fn to_golang_field(&self) -> String {
        format!(
            "{name} {type}",
            name = golang_identifier(&self.name, IdentifierKind::Exported),
            r#type = match self.constructor_type.as_ref() {
                "String" => "*string".into(),
                "Number" => "*float64".into(),
                other => format!("interface{{/* {other} */}}"),
            }
        )
    }
}

trait AsGolang {
    fn as_golang(&self, schema: &Schema) -> Cow<'static, str>;
}

trait GolangEmitter {
    fn emit_golang(
        &self,
        context: &mut GoContext,
        output: &CodeBuffer,
        trailer: Option<&str>,
    ) -> Result<(), Error>;
}

impl GolangEmitter for ConditionIr {
    fn emit_golang(
        &self,
        context: &mut GoContext,
        output: &CodeBuffer,
        trailer: Option<&str>,
    ) -> Result<(), Error> {
        match self {
            Self::Ref(reference) => reference.emit_golang(context, output, None)?,
            Self::Str(str) => output.text(format!("jsii.String({})", go_string(str))),
            Self::Condition(x) => output.text(golang_identifier(x, IdentifierKind::Unexported)),

            Self::And(list) => {
                output.text("(");
                for (idx, cond) in list.iter().enumerate() {
                    if idx > 0 {
                        output.text(" && ");
                    }
                    cond.emit_golang(context, output, None)?;
                }
                output.text(")");
            }
            Self::Or(list) => {
                output.text("(");
                for (idx, cond) in list.iter().enumerate() {
                    if idx > 0 {
                        output.text(" || ");
                    }
                    cond.emit_golang(context, output, None)?;
                }
                output.text(")");
            }

            Self::Not(cond) => {
                if let Self::Equals(..) = cond.as_ref() {
                    output.text("!(");
                    cond.emit_golang(context, output, None)?;
                    output.text(")");
                } else {
                    output.text("!");
                    cond.emit_golang(context, output, None)?;
                }
            }

            Self::Equals(lhs, rhs) => {
                lhs.emit_golang_value(context, output)?;
                output.text(" == ");
                rhs.emit_golang_value(context, output)?
            }

            Self::Map(map, tlk, slk) => {
                output.text(golang_identifier(map, IdentifierKind::Unexported));
                output.text("[");
                tlk.emit_golang_value(context, output)?;
                output.text("][");
                slk.emit_golang_value(context, output)?;
                output.text("]");
            }
            ConditionIr::Split(sep, str) => {
                output.text(format!("cdk.Fn_Split(jsii.String({}), ", go_string(sep)));
                str.emit_golang(context, output, None)?;
                output.text(")");
            }
            ConditionIr::Select(index, str) => {
                output.text(format!("cdk.Fn_Select(jsii.Number({index:?}), "));
                str.emit_golang(context, output, None)?;
                output.text(")");
            }
        }
        if let Some(trailer) = trailer {
            output.text(trailer.to_owned());
        }
        Ok(())
    }
}

impl ConditionIr {
    /// Emits this operand of `Fn::Equals`, or key of `Fn::FindInMap`, as a Go
    /// `string`, so that it is compared by value. Go compares pointers by
    /// address, so `jsii.String("a") == jsii.String("a")` is false.
    fn emit_golang_value(&self, context: &mut GoContext, output: &CodeBuffer) -> Result<(), Error> {
        match self {
            Self::Str(str) => output.text(go_string(str)),
            Self::Ref(reference) if reference.is_parameter() => {
                reference.emit_golang_value(context, output)?
            }
            Self::Map(map, ..) => match context.mapping_types.get(map).copied() {
                Some("*string") => {
                    output.text("*");
                    self.emit_golang(context, output, None)?;
                }
                Some("*bool" | "*float64" | "interface{}") => {
                    context.insert_cfn_string();
                    output.text(format!("{CFN_STRING}("));
                    self.emit_golang(context, output, None)?;
                    output.text(")");
                }
                // Lists can't be compared with a string.
                _ => self.emit_golang(context, output, None)?,
            },
            _ => {
                output.text("*");
                self.emit_golang(context, output, None)?;
            }
        }
        Ok(())
    }
}

impl ResourceIr {
    /// Emits a key of a synth-time `Fn::FindInMap` as a Go `string`. Only
    /// literal strings and parameters are looked up at synth time (see
    /// `is_deploy_time_lookup`).
    fn emit_golang_value(&self, context: &mut GoContext, output: &CodeBuffer) -> Result<(), Error> {
        match self {
            Self::String(text) => output.text(go_string(text)),
            Self::Ref(reference) if reference.is_parameter() => {
                reference.emit_golang_value(context, output)?
            }
            _ => {
                output.text("*");
                self.emit_golang(context, output, None)?;
            }
        }
        Ok(())
    }
}

impl ResourceIr {
    /// Emits a value passed to `fmt.Sprintf` for `Fn::Sub` or `Fn::Cidr` as
    /// the text CloudFormation would substitute. Values are pointers in Go,
    /// and `%v` would print the address.
    fn emit_golang_text(&self, context: &mut GoContext, output: &CodeBuffer) -> Result<(), Error> {
        match self {
            Self::Ref(reference) if reference.is_parameter() => {
                reference.emit_golang_value(context, output)?
            }
            Self::Map(table, tlk, slk) if !is_deploy_time_lookup(tlk, slk) => {
                match context.mapping_types.get(table).copied() {
                    Some("*bool" | "*float64" | "interface{}") => {
                        context.insert_cfn_string();
                        output.text(format!("{CFN_STRING}("));
                        self.emit_golang(context, output, None)?;
                        output.text(")");
                    }
                    Some("*string") => {
                        output.text("*");
                        self.emit_golang(context, output, None)?;
                    }
                    // A list can't be substituted into a string.
                    _ => self.emit_golang(context, output, None)?,
                }
            }
            _ => {
                output.text("*");
                self.emit_golang(context, output, None)?;
            }
        }
        Ok(())
    }
}

impl Reference {
    fn is_parameter(&self) -> bool {
        matches!(self.origin, Origin::Parameter | Origin::CfnParameter)
    }

    /// Emits a parameter's value as a Go `string`. String parameters are
    /// `*string` and Number parameters `*float64` in the props struct; other
    /// types are `interface{}`.
    fn emit_golang_value(&self, context: &mut GoContext, output: &CodeBuffer) -> Result<(), Error> {
        match context.parameter_types.get(&self.name).map(String::as_str) {
            Some("String") | None => {
                output.text("*");
                self.emit_golang(context, output, None)?;
            }
            Some(_) => {
                context.insert_cfn_string();
                output.text(format!("{CFN_STRING}("));
                self.emit_golang(context, output, None)?;
                output.text(")");
            }
        }
        Ok(())
    }
}

impl GolangEmitter for ResourceIr {
    fn emit_golang(
        &self,
        context: &mut GoContext,
        output: &CodeBuffer,
        trailer: Option<&str>,
    ) -> Result<(), Error> {
        match self {
            // Canonical nil
            Self::Null => output.text("nil"),

            // Literal values
            Self::Bool(bool) => output.text(format!("jsii.Bool({bool})")),
            Self::Double(double) => output.text(format!("jsii.Number({double})")),
            Self::Number(number) => output.text(format!("jsii.Number({number})")),
            Self::String(text) => output.text(format!("jsii.String({})", go_string(text))),

            // Composites
            Self::Array(structure, array) => {
                let value_type: Cow<str> = match structure {
                    TypeReference::Named(name) => match name.as_ref() {
                        "CfnTag" => "*cdk.CfnTag".into(),
                        name => "interface{}".into(),
                    },
                    TypeReference::Primitive(simple) => match simple {
                        Primitive::Boolean => "*bool".into(),
                        Primitive::Number => "*float64".into(),
                        Primitive::Json => "interface{}".into(),
                        Primitive::String => "*string".into(),
                        Primitive::Timestamp => {
                            context.import_time();
                            "time.Time".into()
                        }
                        Primitive::Unknown => "cdk.IResolvable".into(),
                    },
                    TypeReference::List(item_type) => {
                        format!("[]{}", item_type.as_golang(context.schema)).into()
                    }
                    TypeReference::Map(item_type) => {
                        format!("map[string]{}", item_type.as_golang(context.schema)).into()
                    }
                    TypeReference::Union(item_type) => "interface{}".into(),
                };

                let items = output.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(format!("&[]{value_type}{{").into()),
                    trailing: Some("}".into()),
                    trailing_newline: false,
                });
                for item in array {
                    item.emit_golang(context, &items, None)?;
                    items.line(",");
                }
            }
            Self::Object(structure, properties) => {
                let mut structure_is_simple_json = false;
                let mut structure_is_map = false;
                let props = output.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(match structure {
                        TypeReference::Named(name)
                        | TypeReference::List(ItemType::Static(TypeReference::Named(name))) => {
                            match name.as_ref() {
                                "CfnTag" => "&cdk.CfnTag{".into(),
                                name => {
                                    let name = &context.schema.type_named(name).unwrap().name.golang;
                                    format!("&{}.{}{{", name.package, name.name).into()
                                }
                            }
                        }
                        TypeReference::Primitive(cfn) => match cfn {
                            Primitive::Json => {
                                structure_is_simple_json = true;
                                "map[string]interface{} {".into()
                            }
                            _ => {
                                return Err(Error::PrimitiveError {
                                    message: format!(
                                        "Cannot emit ResourceIr::Object with non-json simple structure ({cfn:?})",
                                    )
                                })
                            }
                        },
                        TypeReference::List(item_type) => {
                            format!("[]{}", item_type.as_golang(context.schema)).into()
                        }
                        TypeReference::Map(_) => {
                            structure_is_map = true;
                            "map[string]interface{} {".into()
                        }
                        other => unimplemented!("{other:?}"),
                        // TypeReference::Map(item_type) => {
                        //     format!("map[string]{}", item_type.as_golang(context.schema)).into()
                        // }
                        // TypeReference::Union(item_type) => "interface{}".into(),
                    }),
                    trailing: Some("}".into()),
                    trailing_newline: false,
                });
                for (name, val) in properties {
                    if structure_is_simple_json {
                        props.text(format!(
                            "\"{name}\": ",
                            name = golang_identifier(name, IdentifierKind::Exported)
                        ));
                    } else if structure_is_map {
                        props.text(format!("{}: ", go_string(name)));
                    } else {
                        props.text(format!(
                            "{name}: ",
                            name = golang_identifier(name, IdentifierKind::Exported)
                        ));
                    }
                    val.emit_golang(context, &props, Some(","))?;
                }
            }

            // Intrinsic functions
            Self::Base64(value) => {
                output.text("cdk.Fn_Base64(");
                value.emit_golang(context, output, None)?;
                output.text(")");
            }
            Self::Cidr(cidr_block, count, mask) => {
                output.text("cdk.Fn_Cidr(");
                cidr_block.emit_golang(context, output, None)?;
                output.text(", ");
                count.emit_golang(context, output, None)?;
                output.text(", ");
                match mask.as_ref() {
                    ResourceIr::Number(mask) => {
                        output.text(format!("jsii.String(\"{mask}\")"));
                    }
                    ResourceIr::String(mask) => {
                        output.text(format!("jsii.String({})", go_string(mask)));
                    }
                    mask => {
                        context.import_fmt();
                        output.text("jsii.String(fmt.Sprintf(\"%v\", ");
                        mask.emit_golang_text(context, output)?;
                        output.text("))");
                    }
                }
                output.text(")");
            }
            Self::GetAZs(region) => {
                output.text("cdk.Fn_GetAzs(");
                region.emit_golang(context, output, None)?;
                output.text(")");
            }
            Self::If(cond, when_true, when_false) => {
                // Ensure the ternary function is there...
                context.insert_ternary();

                let call = output.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(format!("{TERNARY}(").into()),
                    trailing: Some(")".into()),
                    trailing_newline: false,
                });
                call.line(format!(
                    "{cond},",
                    cond = golang_identifier(cond, IdentifierKind::Unexported)
                ));
                when_true.emit_golang(context, &call, Some(","))?;
                when_false.emit_golang(context, &call, Some(","))?;
            }
            Self::ImportValue(import) => {
                output.text("cdk.Fn_ImportValue(");
                import.emit_golang(context, output, None)?;
                output.text(")");
            }
            Self::Join(sep, list) => {
                let items = output.indent_with_options(IndentOptions {
                    indent: INDENT,
                    leading: Some(
                        format!("cdk.Fn_Join(jsii.String({}), &[]*string{{", go_string(sep)).into(),
                    ),
                    trailing: Some("})".into()),
                    trailing_newline: false,
                });
                for item in list {
                    item.emit_golang(context, &items, Some(","))?;
                }
            }
            Self::Map(table, tlk, slk) if is_deploy_time_lookup(tlk, slk) => {
                output.text(format!(
                    "{}CfnMapping.FindInMap(",
                    golang_identifier(table, IdentifierKind::Unexported)
                ));
                tlk.emit_golang(context, output, None)?;
                output.text(", ");
                slk.emit_golang(context, output, None)?;
                output.text(", nil)");
            }
            Self::Map(table, tlk, slk) => {
                output.text(format!(
                    "{table}[",
                    table = golang_identifier(table, IdentifierKind::Unexported)
                ));
                tlk.emit_golang_value(context, output)?;
                output.text("][");
                slk.emit_golang_value(context, output)?;
                output.text("]");
            }
            Self::Select(idx, list) => match list.as_ref() {
                ResourceIr::Array(_, items) => {
                    items[*idx].emit_golang(context, output, None)?;
                }
                list => {
                    output.text(format!("cdk.Fn_Select(jsii.Number({idx}), "));
                    list.emit_golang(context, output, None)?;
                    output.text(")");
                }
            },
            Self::Split(sep, str) => {
                output.text(format!("cdk.Fn_Split(jsii.String({}), ", go_string(sep)));
                str.emit_golang(context, output, None)?;
                output.text(")");
            }
            Self::Sub(parts) => {
                let pattern = parts
                    .iter()
                    .map(|part| match part {
                        ResourceIr::Bool(val) => val.to_string(),
                        ResourceIr::Double(val) => val.to_string(),
                        ResourceIr::Number(val) => val.to_string(),
                        // A literal % would be read as a verb by Sprintf
                        ResourceIr::String(val) => val.replace('%', "%%"),
                        _ => "%v".into(),
                    })
                    .collect::<String>();
                context.import_fmt();
                output.text(format!("jsii.String(fmt.Sprintf({}", go_string(&pattern)));
                for part in parts {
                    match part {
                        ResourceIr::Bool(_)
                        | ResourceIr::Double(_)
                        | ResourceIr::Number(_)
                        | ResourceIr::String(_) => {}
                        part => {
                            output.text(", ");
                            part.emit_golang_text(context, output)?;
                        }
                    }
                }
                output.text("))");
            }

            // References
            Self::Ref(reference) => reference.emit_golang(context, output, None)?,
        }

        if let Some(trailer) = trailer {
            output.line(trailer.to_owned());
        }
        Ok(())
    }
}

impl AsGolang for TypeReference {
    fn as_golang(&self, schema: &Schema) -> Cow<'static, str> {
        match self {
            Self::Named(name) if name == "CfnTag" => "*cdk.CfnTag".into(),
            Self::Named(name) => {
                let spec = schema.type_named(name).unwrap();
                let name = &spec.name.golang;
                format!("*{}.{}", name.package, name.name).into()
            }
            Self::Primitive(primitive) => primitive.as_golang(schema),
            Self::List(items) => format!("*[]{}", items.as_golang(schema)).into(),
            Self::Map(items) => format!("*map[string]{}", items.as_golang(schema)).into(),
            Self::Union(_) => "interface{}{".into(),
        }
    }
}

impl AsGolang for Primitive {
    fn as_golang(&self, _schema: &Schema) -> Cow<'static, str> {
        match self {
            Self::Boolean => "*bool",
            Self::Number => "*float64",
            Self::String => "*string",
            Self::Timestamp => "*time.Time",
            Self::Json => "interface{}{",
            Self::Unknown => "cdk.IResolvable",
        }
        .into()
    }
}

impl GolangEmitter for Reference {
    fn emit_golang(
        &self,
        context: &mut GoContext,
        output: &CodeBuffer,
        trailer: Option<&str>,
    ) -> Result<(), Error> {
        match &self.origin {
            Origin::Condition => {
                output.text(golang_identifier(&self.name, IdentifierKind::Unexported))
            }
            Origin::GetAttribute {
                attribute,
                conditional,
                is_custom_resource,
            } => {
                if *is_custom_resource {
                    output.text(format!(
                        "{name}.GetAtt(jsii.String({attribute})).ToString()",
                        attribute = go_string(attribute),
                        name = golang_identifier(&self.name, IdentifierKind::Unexported),
                    ))
                } else {
                    output.text(format!(
                        "{name}.Attr{attribute}()",
                        name = golang_identifier(&self.name, IdentifierKind::Unexported),
                        attribute = golang_identifier(attribute, IdentifierKind::Exported),
                    ))
                }
            }
            Origin::LogicalId { conditional, .. } => output.text(format!(
                "{name}.Ref()",
                name = golang_identifier(&self.name, IdentifierKind::Unexported)
            )),
            Origin::CfnParameter | Origin::Parameter => output.text(format!(
                "props.{name}",
                name = golang_identifier(&self.name, IdentifierKind::Exported)
            )),
            Origin::PseudoParameter(pseudo) => {
                let prefix = match context.class_type {
                    ClassType::Stack => "stack",
                    ClassType::Construct => "cdk.Stack_Of(construct)",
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
                output.text(format!("{prefix}.{pseudo}()"));
            }
        }

        if let Some(trailer) = trailer {
            output.line(trailer.to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum IdentifierKind {
    /// The identifier is exported. It'll be named using PascalCase.
    Exported,
    /// The identifier is unexported. It'll be named using camelCase.
    Unexported,
    /// The identifier is a module symbol. It'll be named using snake_case.
    ModuleName,
}

/// Whether a `Fn::FindInMap` lookup with these keys can only be resolved at deploy time. The Go
/// synthesizer declares no `CfnParameter`s: every parameter is a prop holding a plain value, so
/// literal strings and all parameters are known when the CDK app runs.
fn is_deploy_time_lookup(top_level_key: &ResourceIr, second_level_key: &ResourceIr) -> bool {
    fn is_synth_time(key: &ResourceIr) -> bool {
        match key {
            ResourceIr::String(_) => true,
            ResourceIr::Ref(reference) => reference.is_parameter(),
            _ => false,
        }
    }
    !(is_synth_time(top_level_key) && is_synth_time(second_level_key))
}

/// Computes a go identifier name that is a suitable representation of the given
/// name.
fn golang_identifier(text: &str, kind: IdentifierKind) -> String {
    let text_string = text.replace('.', "");
    match kind {
        IdentifierKind::Exported => pascal_case(&text_string),
        IdentifierKind::ModuleName => snake_case(&text_string),
        IdentifierKind::Unexported => camel_case(&text_string),
    }
}

/// Writes `text` as a Go `"..."` string literal.
///
/// Unlike `{:?}`, this only produces escape sequences that Go understands
/// (`{:?}` writes `\u{..}` for some characters, which Go rejects).
fn go_string(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for c in text.chars() {
        match c {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            // Go rejects a BOM after the start of the file, and NUL and other
            // control characters are invisible in the source
            c if c.is_control() || c == '\u{feff}' => {
                literal.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => literal.push(c),
        }
    }
    literal.push('"');
    literal
}

#[cfg(test)]
mod tests;
