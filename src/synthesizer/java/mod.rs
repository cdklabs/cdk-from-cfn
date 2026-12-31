// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use super::{ClassType, Synthesizer};
use crate::cdk::{ItemType, Schema, TypeReference};
use crate::code::{CodeBuffer, IndentOptions};
use crate::ir::conditions::ConditionIr;
use crate::ir::importer::ImportInstruction;
use crate::ir::reference::{Origin, PseudoParameter, Reference};
use crate::ir::resources::{ResourceInstruction, ResourceIr, CFN_CUSTOM_RESOURCE};
use crate::ir::CloudformationProgramIr;
use crate::parser::lookup_table::MappingInnerValue;
use crate::Error;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::{io, vec};
use voca_rs::case::{camel_case, pascal_case};

const INDENT: Cow<'static, str> = Cow::Borrowed("    ");
const DOUBLE_INDENT: Cow<'static, str> = Cow::Borrowed("        ");

thread_local! {
    /// Condition identifier map for the in-flight `synthesize` call.
    /// Thread-local so `emit_java` / `emit_reference` can resolve condition
    /// names without threading the map through every emitter.
    static CONDITION_IDENTS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// Sets `CONDITION_IDENTS` for the duration of a `synthesize` call.
struct ConditionIdentsGuard;

impl ConditionIdentsGuard {
    fn new(map: HashMap<String, String>) -> Self {
        CONDITION_IDENTS.with(|c| *c.borrow_mut() = map);
        Self
    }
}

impl Drop for ConditionIdentsGuard {
    fn drop(&mut self) {
        CONDITION_IDENTS.with(|c| c.borrow_mut().clear());
    }
}

/// Java identifier for a CloudFormation condition, falling back to camelCase
/// when no map is installed (unit tests that emit a fragment in isolation).
fn condition_ident(name: &str) -> String {
    CONDITION_IDENTS.with(|c| {
        c.borrow()
            .get(name)
            .cloned()
            .unwrap_or_else(|| camel_case(name))
    })
}

/// Choose a unique Java identifier for each condition.
///
/// Constructor parameters, mappings, resources and outputs are reserved so a
/// Parameter and a Condition that share a CloudFormation name (for example
/// `UseEncryption`) do not both become `useEncryption`. The condition is
/// renamed to `useEncryptionCondition` (then `useEncryptionCondition2`, …).
fn condition_idents_for(
    ir: &CloudformationProgramIr,
    props: &[JavaConstructorParameter],
) -> HashMap<String, String> {
    let mut taken: HashSet<String> = HashSet::new();
    for reserved in ["scope", "id", "props"] {
        taken.insert(reserved.to_string());
    }
    for prop in props {
        taken.insert(prop.name.clone());
    }
    for mapping in &ir.mappings {
        taken.insert(camel_case(&mapping.name));
    }
    for resource in &ir.resources {
        taken.insert(name(&resource.name));
    }
    for output in &ir.outputs {
        taken.insert(camel_case(&output.name));
    }

    let mut map = HashMap::new();
    for condition in &ir.conditions {
        let base = camel_case(&condition.name);
        let ident = if !taken.contains(&base) {
            base
        } else {
            let mut candidate = format!("{base}Condition");
            let mut n = 2u32;
            while taken.contains(&candidate) {
                candidate = format!("{base}Condition{n}");
                n += 1;
            }
            candidate
        };
        taken.insert(ident.clone());
        map.insert(condition.name.clone(), ident);
    }
    map
}

impl ClassType {
    fn base_class_java(&self) -> &'static str {
        match self {
            ClassType::Stack => "Stack",
            ClassType::Construct => "Construct",
        }
    }

    fn add_transform_call_java(&self, transform: &str) -> String {
        match self {
            ClassType::Stack => format!("this.addTransform(\"{transform}\");"),
            ClassType::Construct => format!("Stack.of(this).addTransform(\"{transform}\");"),
        }
    }
}

macro_rules! fill {
    ($code:ident; $leading:expr; $($lines:expr),* ; $trailing:expr) => {
        {
            let _class = $code.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some($leading.into()),
                trailing: Some($trailing.into()),
                trailing_newline: true,
            });

            $(_class.line(format!($lines));)*
        }
    };
}

pub struct Java<'a> {
    package_name: String,
    schema: &'a Schema,
}

impl<'a> Java<'a> {
    pub fn new(package_name: impl Into<String>, schema: &'a Schema) -> Self {
        Self {
            package_name: package_name.into(),
            schema,
        }
    }

    //noinspection ALL
    fn write_header(&self, code: &CodeBuffer) {
        code.line(format!("package {};", self.package_name));

        // base imports
        code.newline();
        code.line("import software.constructs.Construct;");
        code.newline();
        code.line("import java.util.*;");
        code.line("import software.amazon.awscdk.CfnMapping;");
        code.line("import software.amazon.awscdk.CfnTag;");
        code.line("import software.amazon.awscdk.Stack;");
        code.line("import software.amazon.awscdk.StackProps;");
        code.newline();
    }

    fn emit_mappings(mapping: &MappingInnerValue, output: &CodeBuffer) {
        match mapping {
            MappingInnerValue::Number(num) => output.text(format!("{num}")),
            MappingInnerValue::Bool(bool) => output.text(if *bool { "true" } else { "false" }),
            MappingInnerValue::String(str) => {
                output.text(format!("\"{}\"", escape_java_string(str)))
            }
            MappingInnerValue::List(items) => {
                let items: Vec<String> =
                    items.iter().map(|item| escape_java_string(item)).collect();
                output.text(format!("Arrays.asList(\"{}\")", items.join("\", \"")))
            }
            MappingInnerValue::Float(num) => output.text(format!("{num}")),
        };
    }

    fn write_mappings(ir: &CloudformationProgramIr, map: &CodeBuffer) {
        if ir.mappings.is_empty() {
            return;
        }
        map.line("// Mappings");
        for mapping in &ir.mappings {
            let name = camel_case(&mapping.name);
            let id = &mapping.name;
            map.line(format!(
                "final CfnMapping {name} = new CfnMapping(this, \"{id}\");"
            ));
            for (key1, inner_mapping) in &mapping.map {
                for (key2, value) in inner_mapping {
                    map.text(format!(
                        "{name}.setValue(\"{}\", \"{}\", ",
                        escape_java_string(key1),
                        escape_java_string(key2)
                    ));
                    Self::emit_mappings(value, map);
                    map.text(");\n");
                }
            }
            map.newline();
        }
    }

    fn emit_props(ir: &CloudformationProgramIr) -> Vec<JavaConstructorParameter> {
        let mut v = Vec::new();
        for input in &ir.constructor.inputs {
            let java_type = match input.constructor_type.as_str() {
                "List<Number>" => "List<Number>",
                t if t.contains("List") => "String[]",
                "Boolean" => "Boolean",
                "Number" => "Number",
                _ => "String",
            };

            v.push(JavaConstructorParameter {
                name: input.name.clone(),
                logical_id: input.logical_id.clone(),
                description: input.description.clone(),
                java_type: java_type.into(),
                constructor_type: if java_type == "Boolean" {
                    "Boolean".to_string()
                } else {
                    input.constructor_type.clone()
                },
                default_value: input.default_value.clone(),
                allowed_values: input.allowed_values.clone(),
                allowed_pattern: input.allowed_pattern.clone(),
                constraint_description: input.constraint_description.clone(),
                min_length: input.min_length.clone(),
                max_length: input.max_length.clone(),
                min_value: input.min_value.clone(),
                max_value: input.max_value.clone(),
                no_echo: input.no_echo.clone(),
            });
        }
        v
    }

    fn write_stack_definitions(
        props: &[JavaConstructorParameter],
        writer: &CodeBuffer,
        class_name: &str,
        class_type: ClassType,
    ) -> Rc<CodeBuffer> {
        match class_type {
            ClassType::Stack => {
                fill!(writer;
                    format!("public {}(final Construct scope, final String id) {{", class_name);
                    "super(scope, id, null);";
                    "}" );

                writer.newline();
                let definitions = writer.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(
                            format!(
                                "public {class_name}(final Construct scope, final String id, final StackProps props) {{",
                            )
                            .into(),
                        ),
                        trailing: Some("}".into()),
                        trailing_newline: true,
                    });

                if props.is_empty() {
                    definitions.line("super(scope, id, props);");
                    definitions
                } else {
                    definitions.line(format!(
                        "this(scope, id, props{});",
                        ", null".repeat(props.len())
                    ));

                    writer.newline();
                    let definitions_with_props = writer.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(format!("public {class_name}(final Construct scope, final String id, final StackProps props,").into()),
                        trailing: Some("}".into()),
                        trailing_newline: true,
                    });
                    let mut prop = props.iter().peekable();
                    while let Some(p) = prop.next() {
                        if prop.peek().is_none() {
                            definitions_with_props
                                .indent(INDENT)
                                .line(format!("{} {}) {{", p.java_type, p.name));
                        } else {
                            definitions_with_props
                                .indent(INDENT)
                                .line(format!("{} {},", p.java_type, p.name));
                        }
                    }
                    definitions_with_props.line("super(scope, id, props);");
                    definitions_with_props.newline();
                    definitions_with_props
                }
            }
            ClassType::Construct => {
                if props.is_empty() {
                    let definitions = writer.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(
                            format!(
                                "public {class_name}(final Construct scope, final String id) {{"
                            )
                            .into(),
                        ),
                        trailing: Some("}".into()),
                        trailing_newline: true,
                    });
                    definitions.line("super(scope, id);");
                    definitions.newline();
                    definitions
                } else {
                    let no_props_ctor = writer.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(
                            format!(
                                "public {}(final Construct scope, final String id) {{",
                                class_name
                            )
                            .into(),
                        ),
                        trailing: Some("}".into()),
                        trailing_newline: true,
                    });
                    no_props_ctor.line(format!("this(scope, id{});", ", null".repeat(props.len())));

                    writer.newline();

                    let definitions_with_props = writer.indent_with_options(IndentOptions {
                        indent: INDENT,
                        leading: Some(
                            format!("public {class_name}(final Construct scope, final String id,")
                                .into(),
                        ),
                        trailing: Some("}".into()),
                        trailing_newline: true,
                    });
                    let mut prop = props.iter().peekable();
                    while let Some(p) = prop.next() {
                        if prop.peek().is_none() {
                            definitions_with_props
                                .indent(INDENT)
                                .line(format!("{} {}) {{", p.java_type, p.name));
                        } else {
                            definitions_with_props
                                .indent(INDENT)
                                .line(format!("{} {},", p.java_type, p.name));
                        }
                    }
                    definitions_with_props.line("super(scope, id);");
                    definitions_with_props.newline();
                    definitions_with_props
                }
            }
        }
    }

    fn write_props(props: &[JavaConstructorParameter], writer: &CodeBuffer) {
        for prop in props {
            match &prop.default_value {
                None => writer.newline(),
                Some(v)
                    if prop.constructor_type.contains("AWS::")
                        || prop.no_echo.as_ref().is_some_and(|x| x == "true") =>
                {
                    let value_as = match &prop.constructor_type {
                        t if t.contains("List") => "getValueAsList",
                        _ => "getValueAsString",
                    };
                    let prop_options = writer.indent_with_options(IndentOptions {
                        indent: DOUBLE_INDENT,
                        leading: Some(
                            format!(
                                "{} = Optional.ofNullable({}).isPresent()",
                                prop.name, prop.name
                            )
                            .into(),
                        ),
                        trailing: None,
                        trailing_newline: true,
                    });
                    prop_options.line(format!("? {}", prop.name));
                    let prop_details = prop_options.indent_with_options(IndentOptions {
                        indent: DOUBLE_INDENT,
                        leading: Some(
                            format!(
                                ": CfnParameter.Builder.create(this, \"{}\")",
                                prop.logical_id
                            )
                            .into(),
                        ),
                        trailing: None,
                        trailing_newline: false,
                    });
                    prop_details.line(format!(".type(\"{}\")", prop.constructor_type));
                    prop_details.line(format!(".defaultValue(\"{}\")", escape_java_string(v)));
                    if let Some(v) = &prop.description {
                        prop_details.line(format!(".description(\"{}\")", escape_java_string(v)));
                    }
                    if let Some(values) = &prop.allowed_values {
                        let values: Vec<String> = values
                            .iter()
                            .map(|v| format!("\"{}\"", escape_java_string(v)))
                            .collect();
                        prop_details.line(format!(
                            ".allowedValues(Arrays.asList({}))",
                            values.join(", ")
                        ));
                    }
                    if let Some(v) = &prop.allowed_pattern {
                        prop_details
                            .line(format!(".allowedPattern(\"{}\")", escape_java_string(v)));
                    }
                    if let Some(v) = &prop.constraint_description {
                        prop_details.line(format!(
                            ".constraintDescription(\"{}\")",
                            escape_java_string(v)
                        ));
                    }
                    for (key, value) in [
                        ("minLength", &prop.min_length),
                        ("maxLength", &prop.max_length),
                        ("minValue", &prop.min_value),
                        ("maxValue", &prop.max_value),
                    ] {
                        if let Some(n) = value.as_deref().and_then(super::constraint_number) {
                            // Whole numbers outside the int range need a suffix to compile
                            let suffix = if n.fract() == 0.0 && n.abs() > f64::from(i32::MAX) {
                                "D"
                            } else {
                                ""
                            };
                            prop_details.line(format!(".{key}({n}{suffix})"));
                        }
                    }
                    if let Some(v) = &prop.no_echo {
                        prop_details.line(format!(".noEcho({v})"))
                    }
                    prop_details.line(".build()");
                    prop_details.line(format!(".{value_as}();"));
                }
                Some(v) if prop.constructor_type == ("Boolean") => writer.line(format!(
                    "{} = Optional.ofNullable({}).isPresent() ? {}\n{DOUBLE_INDENT}: {v};",
                    prop.name, prop.name, prop.name
                )),
                Some(v) if prop.constructor_type == ("Number") => writer.line(format!(
                    "{} = Optional.ofNullable({}).isPresent() ? {}\n{DOUBLE_INDENT}: {v};",
                    prop.name, prop.name, prop.name
                )),
                Some(v) => writer.line(format!(
                    "{} = Optional.ofNullable({}).isPresent() ? {}\n{DOUBLE_INDENT}: \"{}\";",
                    prop.name,
                    prop.name,
                    prop.name,
                    escape_java_string(v)
                )),
            }
        }
    }

    fn write_resource(
        resource: &ResourceInstruction,
        writer: &Rc<CodeBuffer>,
        schema: &Schema,
        class_type: ClassType,
    ) -> Result<bool, Error> {
        let class = resource.resource_type.type_name();
        let res_name = &resource.name;

        if let Some(cond) = &resource.condition {
            writer.line(format!("Optional<Cfn{class}> {} = {} ? Optional.of(Cfn{class}.Builder.create(this, \"{res_name}\")", name(res_name), condition_ident(cond)));
            let properties = writer.indent(DOUBLE_INDENT);
            for (name, prop) in &resource.properties {
                properties.text(format!(".{}(", camel_case(name)));
                emit_java(prop.clone(), &properties, Some(class), schema, class_type)?;
                properties.text(")\n");
            }
            properties.line(".build()) : Optional.empty();");
            Ok(true)
        } else {
            writer.line(format!(
                "Cfn{class} {} = Cfn{class}.Builder.create(this, \"{res_name}\")",
                name(res_name)
            ));
            let properties = writer.indent(DOUBLE_INDENT);
            for (name, prop) in &resource.properties {
                properties.text(format!(".{}(", camel_case(name)));
                emit_java(prop.clone(), &properties, Some(class), schema, class_type)?;
                properties.text(")\n");
            }
            properties.line(".build();");
            Ok(false)
        }
    }

    fn write_transforms(
        ir: &CloudformationProgramIr,
        writer: &Rc<CodeBuffer>,
        class_type: ClassType,
    ) {
        if !ir.transforms.is_empty() {
            writer.newline();
            for transform in &ir.transforms {
                writer.line(class_type.add_transform_call_java(transform));
            }
        }
    }

    fn write_resources(
        ir: &CloudformationProgramIr,
        writer: &Rc<CodeBuffer>,
        schema: &Schema,
        class_type: ClassType,
    ) -> Result<(), Error> {
        use crate::ir::resources::ResourceType;

        // Conditional resources are declared as `Optional<...>` and have to be unwrapped
        // before they can be passed to `addDependency`.
        let conditional_resources: HashSet<&str> = ir
            .resources
            .iter()
            .filter(|resource| resource.condition.is_some())
            .map(|resource| resource.name.as_str())
            .collect();

        for resource in &ir.resources {
            if matches!(resource.resource_type, ResourceType::Custom(_)) {
                emit_custom_resource(resource, writer, schema, class_type, &conditional_resources)?;
            } else {
                let maybe_undefined = Self::write_resource(resource, writer, schema, class_type)?;
                writer.newline();
                Self::write_resource_attributes(
                    resource,
                    writer,
                    maybe_undefined,
                    schema,
                    class_type,
                    &conditional_resources,
                )?;
            }
        }
        Ok(())
    }

    fn write_resource_attributes(
        resource: &ResourceInstruction,
        writer: &Rc<CodeBuffer>,
        maybe_undefined: bool,
        schema: &Schema,
        class_type: ClassType,
        conditional_resources: &HashSet<&str>,
    ) -> Result<(), Error> {
        let res_name = if maybe_undefined {
            format!(
                "{}.ifPresent(_{} -> _{}",
                camel_case(&resource.name),
                camel_case(&resource.name),
                camel_case(&resource.name)
            )
        } else {
            camel_case(&resource.name)
        };
        let trailer = if maybe_undefined { ");\n" } else { ";\n" };
        let mut extra_line = false;

        if let Some(metadata) = &resource.metadata {
            match metadata {
                ResourceIr::Object(_, entries) => {
                    for (name, value) in entries {
                        writer.text(format!(
                            "{res_name}.addMetadata(\"{}\", ",
                            escape_java_string(name)
                        ));
                        emit_java(value.clone(), writer, None, schema, class_type)?;
                        writer.text(format!("){trailer}"));
                    }
                }
                unsupported => {
                    writer.line(format!("/* {unsupported:?} */"));
                }
            }
            extra_line = true;
        }

        if !resource.dependencies.is_empty() {
            emit_dependencies(
                writer,
                &camel_case(&resource.name),
                maybe_undefined,
                &resource.dependencies,
                conditional_resources,
            );
            extra_line = true;
        }

        if let Some(deletion_policy) = &resource.deletion_policy {
            writer.text(format!(
                "{res_name}.getCfnOptions().setDeletionPolicy(CfnDeletionPolicy.{deletion_policy}){trailer}"
            ));
            extra_line = true;
        }

        if let Some(update_replace_policy) = &resource.update_replace_policy {
            writer.text(format!(
                "{res_name}.getCfnOptions().setUpdateReplacePolicy(CfnDeletionPolicy.{update_replace_policy}){trailer}"
            ));
            extra_line = true;
        }

        // setUpdatePolicy takes a CfnUpdatePolicy, not a Map, so write the
        // policy through to the template with addOverride.
        if let Some(update_policy) = &resource.update_policy {
            writer.text(format!("{res_name}.addOverride(\"UpdatePolicy\", "));
            emit_java(update_policy.clone(), writer, None, schema, class_type)?;
            writer.text(format!("){trailer}"));
            extra_line = true;
        }
        if extra_line {
            writer.newline();
        }

        Ok(())
    }

    fn write_conditions(
        ir: &CloudformationProgramIr,
        writer: &Rc<CodeBuffer>,
        class_type: ClassType,
    ) {
        for condition in &ir.conditions {
            let name = &*condition.name;
            let val = &condition.value;
            writer.line(format!(
                "Boolean {} = {};",
                condition_ident(name),
                emit_conditions(val.clone(), class_type)
            ));
        }
        writer.newline();
    }

    fn match_field_type(condition: Option<String>) -> String {
        String::from(match condition {
            None => "Object",
            Some(_) => "Optional<Object>",
        })
    }

    fn write_output_fields(ir: &CloudformationProgramIr, writer: &Rc<CodeBuffer>) {
        for output in &ir.outputs {
            writer.line(format!(
                "private {} {};\n",
                Self::match_field_type(output.condition.clone()),
                camel_case(&output.name)
            ))
        }

        for output in &ir.outputs {
            let indented = writer.indent_with_options(IndentOptions {
                indent: INDENT,
                leading: Some(
                    format!(
                        "public {} get{}() {{",
                        Self::match_field_type(output.condition.clone()),
                        pascal_case(&output.name)
                    )
                    .into(),
                ),
                trailing: Some("}\n".into()),
                trailing_newline: true,
            });
            indented.line(format!("return this.{};", camel_case(&output.name)));
        }
    }

    fn write_outputs(
        ir: &CloudformationProgramIr,
        writer: &Rc<CodeBuffer>,
        schema: &Schema,
        class_type: ClassType,
    ) -> Result<(), Error> {
        for output in &ir.outputs {
            let var_name = camel_case(&output.name);
            let output_writer = match &output.condition {
                None => {
                    writer.text(format!("this.{var_name} = "));
                    emit_java(output.value.clone(), writer, None, schema, class_type)?;
                    writer.text(";\n");
                    let output_writer = writer.indent_with_options(IndentOptions {
                        indent: DOUBLE_INDENT,
                        leading: Some(
                            format!(
                                "CfnOutput.Builder.create(this, \"CfnOutput{}\")",
                                output.name
                            )
                            .into(),
                        ),
                        trailing: Some(format!("{DOUBLE_INDENT}.build();").into()),
                        trailing_newline: true,
                    });
                    output_writer.line(format!(".key(\"{}\")", output.name));
                    output_writer.line(format!(".value(this.{var_name}.toString())"));
                    output_writer
                }
                Some(cond) => {
                    writer.text(format!(
                        "this.{} = {} ? ",
                        camel_case(&output.name),
                        condition_ident(cond)
                    ));
                    emit_java(output.value.clone(), writer, None, schema, class_type)?;
                    writer.text(" : Optional.empty();\n");
                    let output_writer = writer.indent_with_options(IndentOptions {
                        indent: DOUBLE_INDENT,
                        leading: Some(
                            format!(
                                "this.{var_name}.ifPresent(_{var_name} -> CfnOutput.Builder.create(this, \"CfnOutput{}\")",
                                output.name
                            )
                            .into(),
                        ),
                        trailing: Some(format!("{DOUBLE_INDENT}.build());").into()),
                        trailing_newline: true,
                    });
                    output_writer.line(format!(".key(\"{}\")", output.name));
                    output_writer.line(format!(".value(_{var_name}.toString())"));
                    output_writer
                }
            };
            if let Some(description) = &output.description {
                output_writer.line(format!(
                    ".description(\"{}\")",
                    escape_java_string(description)
                ))
            }
            if output.export.is_some() {
                output_writer.text(".exportName(");
                emit_java(
                    output.export.clone().unwrap(),
                    &output_writer,
                    None,
                    schema,
                    class_type,
                )?;
                output_writer.text(")\n");
            }
            writer.newline();
        }
        Ok(())
    }
}

impl Default for Java<'_> {
    fn default() -> Self {
        Self::new("com.myorg", Schema::builtin())
    }
}

impl Synthesizer for Java<'_> {
    fn synthesize(
        &self,
        ir: CloudformationProgramIr,
        into: &mut dyn io::Write,
        class_name: &str,
        class_type: super::ClassType,
    ) -> Result<(), Error> {
        let code = CodeBuffer::default();

        self.write_header(&code);

        for import in &ir.imports {
            code.line(import.to_java_import()?);
        }
        code.newline();

        let class = code.indent_with_options(IndentOptions {
            indent: INDENT,
            leading: Some(
                format!(
                    "class {class_name} extends {} {{",
                    class_type.base_class_java()
                )
                .into(),
            ),
            trailing: Some("}".into()),
            trailing_newline: true,
        });

        let props = Self::emit_props(&ir);
        let _condition_idents = ConditionIdentsGuard::new(condition_idents_for(&ir, &props));
        Self::write_output_fields(&ir, &class);

        let definitions = Self::write_stack_definitions(&props, &class, class_name, class_type);
        Self::write_props(&props, &definitions);
        Self::write_transforms(&ir, &definitions, class_type);

        Self::write_mappings(&ir, &definitions);
        Self::write_conditions(&ir, &definitions, class_type);
        Self::write_resources(&ir, &definitions, self.schema, class_type)?;
        Self::write_outputs(&ir, &definitions, self.schema, class_type)?;

        Ok(code.write(into)?)
    }
}

impl ImportInstruction {
    fn to_java_import(&self) -> Result<String, Error> {
        let mut parts: Vec<String> = vec![
            "software".to_string(),
            "amazon".to_string(),
            "awscdk".to_string(),
        ];
        match self.organization.as_str() {
            "AWS" => {
                if let Some(service) = &self.service {
                    parts.push("services".to_string());
                    parts.push(service.to_lowercase());
                };
            }
            "Alexa" => {
                parts.push("alexa".to_string());
                parts.push(self.service.as_ref().unwrap().to_lowercase());
            }
            org => {
                return Err(Error::ImportInstructionError {
                    message: format!("Expected organization to be AWS or Alexa. Found {org}"),
                })
            }
        }
        Ok(format!("import {}.*;", parts.join(".")))
    }
}

fn emit_conditions(condition: ConditionIr, class_type: ClassType) -> String {
    match condition {
        ConditionIr::Ref(reference) => emit_reference(reference, class_type),
        ConditionIr::Str(str) => format!("{str:?}"),
        ConditionIr::Condition(x) => condition_ident(&x),
        ConditionIr::And(list) => {
            let and = get_condition(list, " && ", class_type);
            format!("({and})")
        }
        ConditionIr::Or(list) => {
            let or = get_condition(list, " || ", class_type);
            format!("({or})")
        }
        ConditionIr::Not(cond) => {
            if cond.is_simple() {
                format!("!{}", emit_conditions(*cond, class_type))
            } else {
                format!("!({})", emit_conditions(*cond, class_type))
            }
        }
        ConditionIr::Equals(lhs, rhs) => {
            format!(
                "{}.equals({})",
                emit_conditions(*lhs, class_type),
                emit_conditions(*rhs, class_type)
            )
        }
        ConditionIr::Map(_, tlk, slk) => {
            format!(
                "Fn.map({}, {})",
                emit_conditions(*tlk, class_type),
                emit_conditions(*slk, class_type)
            )
        }
        ConditionIr::Split(sep, l1) => {
            let str = emit_conditions(l1.as_ref().clone(), class_type);
            format!(
                "Arrays.asList({str}.split(\"{}\"))",
                escape_java_string(&sep)
            )
        }
        ConditionIr::Select(index, str) => {
            format!(
                "Fn.select({index:?}, {})",
                emit_conditions(*str, class_type)
            )
        }
    }
}

fn emit_reference(reference: Reference, class_type: ClassType) -> String {
    let origin = reference.origin;
    let name = reference.name;
    match origin {
        Origin::LogicalId { conditional, .. } => {
            if conditional {
                format!(
                    "Optional.of({}.isPresent() ? {}.get().getRef()\n{DOUBLE_INDENT}: Optional.empty())",
                    camel_case(&name),
                    camel_case(&name)
                )
            } else {
                format!("{}.getRef()", camel_case(&name))
            }
        }
        Origin::GetAttribute {
            conditional,
            attribute,
            is_custom_resource,
        } => {
            if is_custom_resource && conditional {
                format!(
                    "Optional.of({}.isPresent() ? {}.get().getAtt(\"{}\").toString()\n{DOUBLE_INDENT}: Optional.empty())",
                    camel_case(&name),
                    camel_case(&name),
                    escape_java_string(&attribute),
                )
            } else if is_custom_resource {
                format!(
                    "{}.getAtt(\"{}\").toString()",
                    camel_case(&name),
                    escape_java_string(&attribute)
                )
            } else if conditional {
                format!(
                    "Optional.of({}.isPresent() ? {}.get().getAttr{}()\n{DOUBLE_INDENT}: Optional.empty())",
                    camel_case(&name),
                    camel_case(&name),
                    pascal_case(&attribute.replace('.', ""))
                )
            } else {
                format!(
                    "{}.getAttr{}()",
                    camel_case(&name),
                    pascal_case(&attribute.replace('.', ""))
                )
            }
        }
        Origin::PseudoParameter(param) => get_pseudo_param(param, class_type),
        Origin::CfnParameter | Origin::Parameter => camel_case(&name),
        Origin::Condition => condition_ident(&name),
    }
}

fn get_pseudo_param(param: PseudoParameter, class_type: ClassType) -> String {
    let prefix = match class_type {
        ClassType::Stack => "this",
        ClassType::Construct => "Stack.of(this)",
    };
    match param {
        PseudoParameter::Partition => format!("{prefix}.getPartition()"),
        PseudoParameter::Region => format!("{prefix}.getRegion()"),
        PseudoParameter::StackId => format!("{prefix}.getStackId()"),
        PseudoParameter::StackName => format!("{prefix}.getStackName()"),
        PseudoParameter::URLSuffix => format!("{prefix}.getUrlSuffix()"),
        PseudoParameter::AccountId => format!("{prefix}.getAccount()"),
        PseudoParameter::NotificationArns => format!("{prefix}.getNotificationArns()"),
    }
}

fn get_condition(list: Vec<ConditionIr>, sep: &str, class_type: ClassType) -> String {
    list.into_iter()
        .map(|c| emit_conditions(c, class_type))
        .collect::<Vec<_>>()
        .join(sep)
}

fn emit_tag_value(
    this: ResourceIr,
    output: &CodeBuffer,
    class: Option<&str>,
    schema: &Schema,
    class_type: ClassType,
) -> Result<(), Error> {
    match this {
        ResourceIr::Bool(bool) => Ok(output.text(format!("String.valueOf({bool})"))),
        ResourceIr::Double(number) => Ok(output.text(format!("String.valueOf({number})"))),
        ResourceIr::Number(number) => Ok(output.text(format!("String.valueOf({number})"))),
        other => Ok(emit_java(other, output, class, schema, class_type)?),
    }
}

/// Emits one `addDependency` call per `DependsOn` entry of a resource.
///
/// Conditional resources are `Optional<...>` variables, so when either side of the
/// dependency is conditional it is unwrapped with `ifPresent` first.
fn emit_dependencies(
    writer: &Rc<CodeBuffer>,
    resource_var: &str,
    resource_is_conditional: bool,
    dependencies: &[String],
    conditional_resources: &HashSet<&str>,
) {
    for dependency in dependencies {
        let dependency_var = camel_case(dependency);
        let mut prefix = String::new();
        let mut suffix = String::new();

        let source = if resource_is_conditional {
            prefix.push_str(&format!("{resource_var}.ifPresent(_{resource_var} -> "));
            suffix.push(')');
            format!("_{resource_var}")
        } else {
            resource_var.to_string()
        };
        let target = if conditional_resources.contains(dependency.as_str()) {
            prefix.push_str(&format!("{dependency_var}.ifPresent(_{dependency_var} -> "));
            suffix.push(')');
            format!("_{dependency_var}")
        } else {
            dependency_var
        };

        writer.text(format!(
            "{prefix}{source}.addDependency({target}){suffix};\n"
        ));
    }
}

fn emit_custom_resource(
    resource: &ResourceInstruction,
    writer: &Rc<CodeBuffer>,
    schema: &Schema,
    class_type: ClassType,
    conditional_resources: &HashSet<&str>,
) -> Result<(), Error> {
    use crate::ir::resources::ResourceType;

    let var_name = name(&resource.name);
    let resource_type_name = match &resource.resource_type {
        ResourceType::Custom(n) => n.clone(),
        _ => unreachable!("emit_custom_resource called with non-custom resource"),
    };

    // Extract ServiceToken property
    let service_token = resource.properties.get("ServiceToken");

    // Emit constructor using CfnCustomResource.Builder
    let maybe_undefined = if let Some(cond) = &resource.condition {
        writer.line(format!(
            "Optional<CfnCustomResource> {var_name} = {} ? Optional.of(CfnCustomResource.Builder.create(this, \"{}\")",
            condition_ident(cond),
            resource.name
        ));
        let properties = writer.indent(DOUBLE_INDENT);
        if let Some(token) = service_token {
            properties.text(".serviceToken(");
            emit_java(token.clone(), &properties, None, schema, class_type)?;
            properties.text(")\n");
        }
        properties.line(".build()) : Optional.empty();");
        true
    } else {
        writer.line(format!(
            "CfnCustomResource {var_name} = CfnCustomResource.Builder.create(this, \"{}\")",
            resource.name
        ));
        let properties = writer.indent(DOUBLE_INDENT);
        if let Some(token) = service_token {
            properties.text(".serviceToken(");
            emit_java(token.clone(), &properties, None, schema, class_type)?;
            properties.text(")\n");
        }
        properties.line(".build();");
        false
    };
    writer.newline();

    // Build the variable access prefix (handles Optional wrapping for conditional resources)
    let (res_name, trailer) = if maybe_undefined {
        (
            format!("{var_name}.ifPresent(_{var_name} -> _{var_name}",),
            ");\n",
        )
    } else {
        (var_name.clone(), ";\n")
    };

    // CfnCustomResource synthesizes as AWS::CloudFormation::CustomResource by default.
    // Override the type to match the original Custom::XXX type from the input template.
    // Skipped for AWS::CloudFormation::CustomResource since the type is already correct.
    if resource_type_name != CFN_CUSTOM_RESOURCE {
        let custom_type = format!("Custom::{resource_type_name}");
        writer.text(format!(
            "{res_name}.addOverride(\"Type\", \"{custom_type}\"){trailer}"
        ));
    }

    // Emit custom properties via addPropertyOverride (excluding ServiceToken which is in constructor)
    for (prop_name, value) in &resource.properties {
        if prop_name != "ServiceToken" {
            writer.text(format!(
                "{res_name}.addPropertyOverride(\"{}\", ",
                escape_java_string(prop_name)
            ));
            emit_java(value.clone(), writer, None, schema, class_type)?;
            writer.text(format!("){trailer}"));
        }
    }

    // Handle Metadata
    if let Some(metadata) = &resource.metadata {
        match metadata {
            ResourceIr::Object(_, entries) => {
                for (meta_name, value) in entries {
                    writer.text(format!(
                        "{res_name}.addMetadata(\"{}\", ",
                        escape_java_string(meta_name)
                    ));
                    emit_java(value.clone(), writer, None, schema, class_type)?;
                    writer.text(format!("){trailer}"));
                }
            }
            unsupported => {
                writer.line(format!("/* {unsupported:?} */"));
            }
        }
    }

    // Handle DependsOn
    emit_dependencies(
        writer,
        &var_name,
        maybe_undefined,
        &resource.dependencies,
        conditional_resources,
    );

    // Handle DeletionPolicy
    if let Some(deletion_policy) = &resource.deletion_policy {
        writer.text(format!(
            "{res_name}.getCfnOptions().setDeletionPolicy(CfnDeletionPolicy.{deletion_policy}){trailer}"
        ));
    }

    // Handle UpdateReplacePolicy
    if let Some(update_replace_policy) = &resource.update_replace_policy {
        writer.text(format!(
            "{res_name}.getCfnOptions().setUpdateReplacePolicy(CfnDeletionPolicy.{update_replace_policy}){trailer}"
        ));
    }

    // Handle UpdatePolicy. setUpdatePolicy takes a CfnUpdatePolicy, not a Map,
    // so write the policy through to the template with addOverride.
    if let Some(update_policy) = &resource.update_policy {
        writer.text(format!("{res_name}.addOverride(\"UpdatePolicy\", "));
        emit_java(update_policy.clone(), writer, None, schema, class_type)?;
        writer.text(format!("){trailer}"));
    }

    writer.newline();
    Ok(())
}

fn emit_java(
    this: ResourceIr,
    output: &CodeBuffer,
    class: Option<&str>,
    schema: &Schema,
    class_type: ClassType,
) -> Result<(), Error> {
    match this {
        // Literal values
        ResourceIr::Null => {
            output.text("null");
            Ok(())
        }
        ResourceIr::Bool(bool) => {
            output.text(bool.to_string());
            Ok(())
        }
        ResourceIr::Double(number) => Ok(output.text(format!("{number}"))),
        ResourceIr::Number(number) => Ok(output.text(format!("{number}"))),
        ResourceIr::String(text) => {
            if text.lines().count() > 1 {
                output.text(format!("\"\"\"\n{text}\"\"\""))
            } else {
                output.text(format!("\"{}\"", escape_java_string(&text)))
            }
            Ok(())
        }

        // Collection values
        ResourceIr::Array(_, array) => {
            let arr_writer = output.indent_with_options(IndentOptions {
                indent: DOUBLE_INDENT,
                leading: Some("Arrays.asList(".into()),
                trailing: None,
                trailing_newline: false,
            });
            let mut arr = array.iter().peekable();
            while let Some(resource) = arr.next() {
                if arr.peek().is_none() {
                    emit_java(resource.clone(), &arr_writer, class, schema, class_type)?;
                    arr_writer.text(")");
                } else {
                    emit_java(resource.clone(), &arr_writer, class, schema, class_type)?;
                    arr_writer.text(",\n");
                }
            }
            Ok(())
        }
        ResourceIr::Object(structure, entries) => match &structure {
            TypeReference::Named(property)
            | TypeReference::List(ItemType::Static(TypeReference::Named(property))) => {
                match property.as_ref() {
                    "CfnTag" => {
                        let obj = output.indent_with_options(IndentOptions {
                            indent: DOUBLE_INDENT,
                            leading: Some("CfnTag.builder()".into()),
                            trailing: Some(format!("{DOUBLE_INDENT}.build()").into()),
                            trailing_newline: false,
                        });
                        for (key, value) in &entries {
                            if key.eq_ignore_ascii_case("Key") {
                                obj.text(".key(");
                                emit_java(value.clone(), &obj, class, schema, class_type)?;
                                obj.text(")\n");
                            }
                            if key.eq_ignore_ascii_case("Value") {
                                obj.text(".value(");
                                emit_tag_value(value.clone(), &obj, class, schema, class_type)?;
                                obj.text(")\n")
                            }
                        }
                        Ok(())
                    }
                    name => {
                        let name = &schema.type_named(name).unwrap().name.java.name;
                        let obj = output.indent_with_options(IndentOptions {
                            indent: DOUBLE_INDENT,
                            leading: Some(format!("{name}.builder()").into()),
                            trailing: Some(format!("{DOUBLE_INDENT}.build()").into()),
                            trailing_newline: false,
                        });
                        for (key, value) in &entries {
                            obj.text(format!(".{}(", camel_case(key)));
                            emit_java(value.clone(), &obj, class, schema, class_type)?;
                            obj.text(")\n");
                        }
                        Ok(())
                    }
                }
            }
            TypeReference::Primitive(_) | TypeReference::Map(_) => {
                output.text("Map.of(");
                let mut map = entries.iter().peekable();
                while let Some((key, value)) = map.next() {
                    output.text(format!("\"{}\", ", escape_java_string(key)));
                    emit_java(value.clone(), output, class, schema, class_type)?;
                    if map.peek().is_some() {
                        output.text(",\n");
                    } else {
                        output.text(")");
                    }
                }
                Ok(())
            }
            other => Err(Error::TypeReferenceError {
                message: format!(
                    "Type reference {other:#?} not implemented for ResourceIr::Object"
                ),
            }),
        },

        // Intrinsics
        ResourceIr::Base64(base64) => match base64.as_ref() {
            ResourceIr::String(b64) => {
                output.text(format!(
                    "new String(Base64.getDecoder().decode(\"{}\"))",
                    b64.escape_debug()
                ));
                Ok(())
            }
            other => {
                output.text("Fn.base64(");
                emit_java(other.clone(), output, class, schema, class_type)?;
                output.text(")");
                Ok(())
            }
        },
        ResourceIr::Cidr(cidr_block, count, mask) => {
            output.text("Fn.cidr(");
            emit_java(*cidr_block, output, class, schema, class_type)?;
            output.text(", ");
            emit_java(*count, output, class, schema, class_type)?;
            output.text(", ");
            match mask.as_ref() {
                ResourceIr::Number(mask) => {
                    output.text(format!("\"{mask}\""));
                }
                ResourceIr::String(mask) => {
                    output.text(format!("{mask:?}"));
                }
                mask => output.text(format!("String.valueOf({mask:?})")),
            }
            output.text(")");
            Ok(())
        }
        ResourceIr::GetAZs(region) => {
            output.text("Fn.getAzs(");
            emit_java(*region, output, None, schema, class_type)?;
            output.text(")");
            Ok(())
        }
        ResourceIr::If(cond_name, if_true, if_false) => {
            output.text(format!("{} ? ", condition_ident(&cond_name)));
            emit_java(*if_true, output, class, schema, class_type)?;
            output.text(format!("\n{DOUBLE_INDENT}: "));
            emit_java(*if_false, output, class, schema, class_type)?;
            Ok(())
        }
        ResourceIr::ImportValue(import) => {
            output.text("Fn.importValue(");
            emit_java(*import, output, None, schema, class_type)?;
            output.text(")");
            Ok(())
        }
        ResourceIr::Join(sep, list) => {
            let items = output.indent_with_options(IndentOptions {
                indent: DOUBLE_INDENT,
                leading: Some(format!("String.join(\"{}\",", escape_java_string(&sep)).into()),
                trailing: Some(")".into()),
                trailing_newline: false,
            });
            let mut l = list.iter().peekable();
            while let Some(item) = l.next() {
                emit_java(item.clone(), &items, class, schema, class_type)?;
                if l.peek().is_some() {
                    items.text(",\n");
                }
            }
            Ok(())
        }
        ResourceIr::Map(name, tlk, slk) => {
            output.text(format!("{}.findInMap(", camel_case(&name)));
            emit_java(*tlk, output, class, schema, class_type)?;
            output.text(", ");
            emit_java(*slk, output, class, schema, class_type)?;
            output.text(")");
            Ok(())
        }
        ResourceIr::Select(idx, list) => match list.as_ref() {
            ResourceIr::Array(_, array) => {
                if idx <= array.len() {
                    emit_java(array[idx].clone(), output, class, schema, class_type)?;
                } else {
                    output.text("null");
                }
                Ok(())
            }
            list => {
                output.text(format!("Fn.select({idx}, "));
                emit_java(list.clone(), output, class, schema, class_type)?;
                output.text(")");
                Ok(())
            }
        },
        ResourceIr::Split(separator, resource) => {
            output.text(format!("Fn.split(\"{}\", ", escape_java_string(&separator)));
            emit_java(*resource, output, class, schema, class_type)?;
            output.text(")");
            Ok(())
        }
        ResourceIr::Sub(parts) => {
            let mut part = parts.iter().peekable();
            while let Some(p) = part.next() {
                match p {
                    ResourceIr::String(lit) => {
                        output.text(format!("\"{}\"", escape_java_string(lit)))
                    }
                    other => emit_java(other.clone(), output, class, schema, class_type)?,
                }
                if part.peek().is_some() {
                    output.text(" + ");
                }
            }
            Ok(())
        }
        ResourceIr::Ref(reference) => {
            output.text(emit_reference(reference, class_type));
            Ok(())
        }
    }
}

fn name(key: &str) -> String {
    camel_case(key)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Escapes a string so it can be embedded in a single-line Java `"..."` literal.
///
/// Unlike `str::escape_debug`, this leaves single quotes untouched, since
/// they need no escaping inside a double-quoted Java string.
fn escape_java_string(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

pub struct JavaConstructorParameter {
    pub name: String,
    pub logical_id: String,
    pub description: Option<String>,
    pub constructor_type: String,
    pub java_type: String,
    pub default_value: Option<String>,
    pub allowed_values: Option<Vec<String>>,
    pub allowed_pattern: Option<String>,
    pub constraint_description: Option<String>,
    pub min_length: Option<String>,
    pub max_length: Option<String>,
    pub min_value: Option<String>,
    pub max_value: Option<String>,
    pub no_echo: Option<String>,
}

pub struct JavaResourceInstruction {}

#[cfg(test)]
mod tests;
