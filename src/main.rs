// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use cdk_from_cfn::cdk::Schema;
use cdk_from_cfn::ir::resources::drop_read_only_properties;
use cdk_from_cfn::ir::CloudformationProgramIr;
use cdk_from_cfn::synthesizer::ClassType;
use cdk_from_cfn::CloudformationParseTree;
use cdk_from_cfn::Error;
use clap::{Arg, ArgAction, Command};
use std::borrow::Cow;
use std::{fs, io};

// Ensure at least one target language is enabled...
#[cfg(not(any(
    feature = "typescript",
    feature = "golang",
    feature = "java",
    feature = "python",
    feature = "csharp",
)))]
compile_error!("At least one language target feature must be enabled!");

fn main() -> Result<(), Error> {
    let targets = [
        #[cfg(feature = "typescript")]
        "typescript",
        #[cfg(feature = "golang")]
        "go",
        #[cfg(feature = "python")]
        "python",
        #[cfg(feature = "java")]
        "java",
        #[cfg(feature = "csharp")]
        "csharp",
    ];

    let matches = Command::new(env!("CARGO_BIN_NAME"))
        .about(clap::crate_description!())
        .version(clap::crate_version!())
        .arg(
            Arg::new("INPUT")
                .help("Sets the input file to use (use - to read from STDIN)")
                .default_value("-")
                .index(1)
                .action(ArgAction::Set),
        )
        .arg(
            Arg::new("OUTPUT")
                .help("Sets the output file to use (use - to write to STDOUT)")
                .default_value("-")
                .required(false)
                .index(2)
                .action(ArgAction::Set),
        )
        .arg(
            Arg::new("language")
                .long("language")
                .short('l')
                .help("Sets the output language to use")
                .required(false)
                .default_value(targets[0])
                .value_parser(targets)
                .action(ArgAction::Set),
        )
        .arg(
            Arg::new("name")
                .help("Sets the name of the generated stack or construct class")
                .required(false)
                .long("name")
                .short('s')
                .action(ArgAction::Set),
        )
        .arg(
            Arg::new("stack-name")
                .help("Deprecated: use --name instead")
                .required(false)
                .long("stack-name")
                .hide(true)
                .conflicts_with("name")
                .action(ArgAction::Set),
        )
        .arg(
            Arg::new("as")
                .help("Sets the output type: 'stack' or 'construct'")
                .long("as")
                .default_value("stack")
                .value_parser(["stack", "construct"])
                .action(ArgAction::Set),
        )
        .arg(
            Arg::new("drop-read-only-properties")
                .help("Removes read-only properties from the template, with a warning for each one, instead of failing")
                .long("drop-read-only-properties")
                .action(ArgAction::SetTrue),
        )
        .get_matches();

    let mut cfn_tree: CloudformationParseTree = {
        let reader: Box<dyn std::io::Read> =
            match matches.get_one::<String>("INPUT").map(String::as_str) {
                None | Some("-") => Box::new(io::stdin()),
                Some(file) => Box::new(fs::File::open(file)?),
            };

        serde_yaml::from_reader(reader)?
    };

    let schema = Cow::Borrowed(Schema::builtin());

    if matches.get_flag("drop-read-only-properties") {
        for warning in drop_read_only_properties(&mut cfn_tree, &schema) {
            eprintln!("warning: {warning}");
        }
    }

    let ir = CloudformationProgramIr::from(cfn_tree, &schema)?;

    let mut output: Box<dyn io::Write> = match matches
        .get_one::<String>("OUTPUT")
        .map(String::as_str)
        .unwrap_or("-")
    {
        "-" => Box::new(io::stdout()),
        output_file => Box::new(fs::File::create(output_file)?),
    };

    let language = matches
        .get_one::<String>("language")
        .map(String::as_str)
        .unwrap_or(targets[0]);

    if matches.contains_id("stack-name") {
        eprintln!("warning: --stack-name is deprecated and will be removed in a future release; use --name instead");
    }

    let class_name = matches
        .get_one::<String>("name")
        .or_else(|| matches.get_one::<String>("stack-name"))
        .map(String::as_str)
        .unwrap_or("NoctStack");

    let class_type: ClassType = matches
        .get_one::<String>("as")
        .map(|s| s.parse().unwrap())
        .unwrap_or_default();

    ir.synthesize(language, &mut output, class_name, class_type)?;

    Ok(())
}
