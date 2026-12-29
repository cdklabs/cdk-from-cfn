// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT

use crate::cdk::Schema;
use crate::ir::CloudformationProgramIr;
#[cfg(test)]
use crate::ir_synthesizer_test;
use crate::synthesizer::ClassType;
use crate::CloudformationParseTree;
use cdk_from_cfn_macros::generate_ir_tests;
#[cfg(test)]
use cdk_from_cfn_testing::{ClassTestCase, Stack};

mod class;
mod test;
use class::IrClass;

generate_ir_tests!();

#[test]
fn test_constraint_number() {
    assert_eq!(super::constraint_number("010"), Some(10.0));
    assert_eq!(super::constraint_number("65535.5"), Some(65535.5));
    assert_eq!(super::constraint_number("abc"), None);
    assert_eq!(super::constraint_number("inf"), None);
}

const BOOLEAN_CONDITIONS_TEMPLATE: &str = r#"
Parameters:
  UseCache: { Type: String, AllowedValues: ["true", "false"], Default: "true" }
  Verbose: { Type: String, AllowedValues: ["False", "True"] }
  Debug: { Type: String, AllowedValues: [True, False] }
  Stage: { Type: String }
Conditions:
  CacheOn: !Equals [!Ref UseCache, "true"]
  CacheOff: !Equals ["false", !Ref UseCache]
  VerboseOn: !Equals [!Ref Verbose, "True"]
  DebugOn: !Equals [!Ref Debug, True]
  Never: !Equals [!Ref UseCache, "True"]
  Nested: !Or
    - !Not [!Equals [!Ref UseCache, "true"]]
    - !And [!Equals ["True", !Ref Verbose], !Equals [!Ref Stage, "true"]]
Resources:
  Queue:
    Type: AWS::SQS::Queue
"#;

#[test]
fn test_boolean_parameters_are_compared_with_booleans() {
    for (lang, expected) in [
        #[cfg(feature = "typescript")]
        (
            "typescript",
            [
                "const cacheOn = props.useCache! === true;",
                "const cacheOff = false === props.useCache!;",
                "const verboseOn = props.verbose! === true;",
                "const debugOn = props.debug! === true;",
                "const never = false;",
                "const nested = (!(props.useCache! === true) || (true === props.verbose! && props.stage! === 'true'));",
            ],
        ),
        #[cfg(feature = "python")]
        (
            "python",
            [
                "cache_on = props['useCache'] == True",
                "cache_off = False == props['useCache']",
                "verbose_on = props['verbose'] == True",
                "debug_on = props['debug'] == True",
                "never = False",
                "nested = (not (props['useCache'] == True) or (True == props['verbose'] and props['stage'] == 'true'))",
            ],
        ),
        #[cfg(feature = "java")]
        (
            "java",
            [
                "Boolean cacheOn = useCache.equals(Boolean.TRUE);",
                "Boolean cacheOff = Boolean.FALSE.equals(useCache);",
                "Boolean verboseOn = verbose.equals(Boolean.TRUE);",
                "Boolean debugOn = debug.equals(Boolean.TRUE);",
                "Boolean never = Boolean.FALSE;",
                "Boolean nested = (!(useCache.equals(Boolean.TRUE)) || (Boolean.TRUE.equals(verbose) && stage.equals(\"true\")));",
            ],
        ),
        #[cfg(feature = "csharp")]
        (
            "csharp",
            [
                "bool cacheOn = props.UseCache == true;",
                "bool cacheOff = false == props.UseCache;",
                "bool verboseOn = props.Verbose == true;",
                "bool debugOn = props.Debug == true;",
                "bool never = false;",
                "bool nested = !(props.UseCache == true) || true == props.Verbose && props.Stage == \"true\";",
            ],
        ),
        #[cfg(feature = "golang")]
        (
            "go",
            [
                "cacheOn := cfnString(props.UseCache) == \"true\"",
                "cacheOff := \"false\" == cfnString(props.UseCache)",
                "verboseOn := cfnString(props.Verbose) == \"true\"",
                "debugOn := cfnString(props.Debug) == \"true\"",
                "never := false",
                "nested := (!(cfnString(props.UseCache) == \"true\") || (\"true\" == cfnString(props.Verbose) && *props.Stage == \"true\"))",
            ],
        ),
    ] {
        let cfn: CloudformationParseTree =
            serde_yaml::from_str(BOOLEAN_CONDITIONS_TEMPLATE).unwrap();
        let ir = CloudformationProgramIr::from(cfn, Schema::builtin()).unwrap();

        let mut output = Vec::new();
        ir.synthesize(lang, &mut output, "TestStack", ClassType::Stack)
            .unwrap();
        let code = String::from_utf8(output).unwrap();

        for expected in expected {
            assert!(code.contains(expected), "missing {expected:?} in:\n{code}");
        }
    }
}
