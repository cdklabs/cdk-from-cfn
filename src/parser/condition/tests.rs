// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 OR MIT
use super::*;

#[test]
fn function_and() {
    let expected = Box::new(ConditionFunction::And(vec![
        ConditionValue::String("true".into()),
        ConditionValue::String("false".into()),
    ]));

    assert_eq!(
        expected,
        serde_yaml::from_str("!And [true, 'false']").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::And: [true, 'false']").unwrap(),
    );
}

#[test]
fn function_or() {
    let expected = Box::new(ConditionFunction::Or(vec![
        ConditionValue::String("true".into()),
        ConditionValue::String("false".into()),
    ]));

    assert_eq!(
        expected,
        serde_yaml::from_str("!Or [true, 'false']").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::Or: [true, 'false']").unwrap(),
    );
}

#[test]
fn function_equals() {
    let expected = Box::new(ConditionFunction::Equals(
        ConditionValue::String("true".into()),
        ConditionValue::String("false".into()),
    ));

    assert_eq!(
        expected,
        serde_yaml::from_str("!Equals [true, 'false']").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::Equals: [true, 'false']").unwrap(),
    );
}

#[test]
fn function_if() {
    let expected = Box::new(ConditionFunction::If {
        condition_name: "condition".into(),
        if_true: ConditionValue::String("true".into()),
        if_false: ConditionValue::String("false".into()),
    });

    assert_eq!(
        expected,
        serde_yaml::from_str("!If [condition, true, 'false']").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::If: [condition, true, 'false']").unwrap(),
    );
}

#[test]
fn function_not() {
    let expected = Box::new(ConditionFunction::Not(ConditionValue::String(
        "true".into(),
    )));

    assert_eq!(expected, serde_yaml::from_str("!Not [true]").unwrap());
    assert_eq!(expected, serde_yaml::from_str("Fn::Not: [true]").unwrap());

    assert_eq!(expected, serde_yaml::from_str("!Not true").unwrap());
    assert_eq!(expected, serde_yaml::from_str("Fn::Not: true").unwrap());
}

#[test]
fn function_not_nested_shorthand() {
    // Regression: a shorthand-tagged intrinsic nested under `!Not` previously
    // failed to deserialize with "untagged and internally tagged enums do not
    // support enum input", because the `Not` operand was an untagged enum.
    let expected = Box::new(ConditionFunction::Not(ConditionValue::Function(Box::new(
        ConditionFunction::Equals(
            ConditionValue::Ref("Foo".into()),
            ConditionValue::String("bar".into()),
        ),
    ))));

    assert_eq!(
        expected,
        serde_yaml::from_str("!Not [!Equals [!Ref Foo, bar]]").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::Not: [{Fn::Equals: [{Ref: Foo}, bar]}]").unwrap(),
    );
}

#[test]
fn function_not_bare_operand_delegates_to_condition_value() {
    // A bare (non-list) `Fn::Not` operand is handled by delegating to
    // ConditionValue, which covers the scalar / map / enum visitor arms.
    let not = |v| Box::new(ConditionFunction::Not(v));

    // scalars -> ConditionValue::String
    assert_eq!(
        not(ConditionValue::String("foo".into())),
        serde_yaml::from_str("!Not foo").unwrap(),
    );
    assert_eq!(
        not(ConditionValue::String("-5".into())),
        serde_yaml::from_str("!Not -5").unwrap(),
    );
    assert_eq!(
        not(ConditionValue::String("5".into())),
        serde_yaml::from_str("!Not 5").unwrap(),
    );
    assert_eq!(
        not(ConditionValue::String("1.5".into())),
        serde_yaml::from_str("!Not 1.5").unwrap(),
    );

    // map form (visit_map) and shorthand-tag form (visit_enum)
    let equals = ConditionValue::Function(Box::new(ConditionFunction::Equals(
        ConditionValue::String("a".into()),
        ConditionValue::String("b".into()),
    )));
    assert_eq!(
        not(equals.clone()),
        serde_yaml::from_str(r#"Fn::Not: {Fn::Equals: ["a", "b"]}"#).unwrap(),
    );
    assert_eq!(
        not(equals),
        serde_yaml::from_str(r#"Fn::Not: !Equals ["a", "b"]"#).unwrap(),
    );
}

#[test]
fn function_not_rejects_malformed_operand_lists() {
    // `Fn::Not` takes exactly one operand: neither zero nor more than one.
    serde_yaml::from_str::<Box<ConditionFunction>>("!Not []").unwrap_err();
    serde_yaml::from_str::<Box<ConditionFunction>>("!Not [true, false]").unwrap_err();
}

#[test]
fn condition_function_and() {
    let expected = ConditionValue::Function(Box::new(ConditionFunction::And(vec![
        ConditionValue::String("true".into()),
        ConditionValue::String("false".into()),
    ])));

    assert_eq!(
        expected,
        serde_yaml::from_str("!And [true, 'false']").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::And: [true, 'false']").unwrap(),
    );
}

#[test]
fn condition_function_or() {
    let expected = ConditionValue::Function(Box::new(ConditionFunction::Or(vec![
        ConditionValue::String("true".into()),
        ConditionValue::String("false".into()),
    ])));

    assert_eq!(
        expected,
        serde_yaml::from_str("!Or [true, 'false']").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::Or: [true, 'false']").unwrap(),
    );
}

#[test]
fn condition_function_equals() {
    let expected = ConditionValue::Function(Box::new(ConditionFunction::Equals(
        ConditionValue::String("true".into()),
        ConditionValue::String("false".into()),
    )));

    assert_eq!(
        expected,
        serde_yaml::from_str("!Equals [true, 'false']").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::Equals: [true, 'false']").unwrap(),
    );
}

#[test]
fn condition_function_if() {
    let expected = ConditionValue::Function(Box::new(ConditionFunction::If {
        condition_name: "condition".into(),
        if_true: ConditionValue::String("true".into()),
        if_false: ConditionValue::String("false".into()),
    }));

    assert_eq!(
        expected,
        serde_yaml::from_str("!If [condition, true, 'false']").unwrap(),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::If: [condition, true, 'false']").unwrap(),
    );
}

#[test]
fn condition_function_not() {
    let expected = ConditionValue::Function(Box::new(ConditionFunction::Not(
        ConditionValue::String("true".into()),
    )));

    assert_eq!(expected, serde_yaml::from_str("!Not [true]").unwrap());
    assert_eq!(expected, serde_yaml::from_str("Fn::Not: [true]").unwrap());

    assert_eq!(expected, serde_yaml::from_str("!Not true").unwrap());
    assert_eq!(expected, serde_yaml::from_str("Fn::Not: true").unwrap());
}

#[test]
fn condition_find_in_map() {
    let expected = ConditionValue::FindInMap(
        "Map".into(),
        Box::new(ConditionValue::String("TLK".into())),
        Box::new(ConditionValue::String("SLK".into())),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("!FindInMap [Map, TLK, SLK]").unwrap()
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::FindInMap: [Map, TLK, SLK]").unwrap()
    );
}

#[test]
fn condition_split() {
    let expected = ConditionValue::Split(
        ",".into(),
        Box::new(ConditionValue::String("hello,world".into())),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("!Split [\",\", \"hello,world\"]").unwrap()
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::Split: [\",\", \"hello,world\"]").unwrap()
    );
}

#[test]
fn condition_join() {
    let expected = ConditionValue::Join(
        "".into(),
        Box::new(ConditionValue::Ref("CustomAZsToUse".into())),
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("!Join ['', !Ref CustomAZsToUse]").unwrap()
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Fn::Join: ['', {Ref: CustomAZsToUse}]").unwrap()
    );
}

#[test]
fn function_equals_with_join_operand() {
    let expected = Box::new(ConditionFunction::Equals(
        ConditionValue::Join(
            "".into(),
            Box::new(ConditionValue::Ref("CustomAZsToUse".into())),
        ),
        ConditionValue::String("".into()),
    ));
    assert_eq!(
        expected,
        serde_yaml::from_str("!Equals [!Join ['', !Ref CustomAZsToUse], '']").unwrap()
    );
    assert_eq!(
        expected,
        serde_json::from_str(
            r#"{"Fn::Equals": [{"Fn::Join": ["", {"Ref": "CustomAZsToUse"}]}, ""]}"#
        )
        .unwrap()
    );
}

#[test]
fn condition_str_bool() {
    let expected = ConditionValue::String("true".into());
    assert_eq!(expected, serde_yaml::from_str("true").unwrap());
}
#[test]
fn condition_str_float() {
    let expected = ConditionValue::String("3.1415".into());
    assert_eq!(expected, serde_yaml::from_str("3.1415").unwrap());
}
#[test]
fn condition_str_ilong() {
    let expected = ConditionValue::String("-184467440737095516150".into());
    assert_eq!(
        expected,
        serde_yaml::from_str("-184467440737095516150").unwrap()
    );
}
#[test]
fn condition_str_int() {
    let expected = ConditionValue::String("-1337".into());
    assert_eq!(expected, serde_yaml::from_str("-1337").unwrap());
}
#[test]
fn condition_str_uint() {
    let expected = ConditionValue::String("1337".into());
    assert_eq!(expected, serde_yaml::from_str("1337").unwrap());
}
#[test]
fn condition_str_ulong() {
    let expected = ConditionValue::String("184467440737095516150".into());
    assert_eq!(
        expected,
        serde_yaml::from_str("184467440737095516150").unwrap()
    );
}

#[test]
fn condition_str_string() {
    let expected = ConditionValue::String("Hello, world!".into());
    assert_eq!(expected, serde_yaml::from_str("'Hello, world!'").unwrap());
}

#[test]
fn condition_ref() {
    let expected = ConditionValue::Ref("LogicalID".into());
    assert_eq!(expected, serde_yaml::from_str("!Ref LogicalID").unwrap());
    assert_eq!(expected, serde_yaml::from_str("Ref: LogicalID").unwrap());
}

// Functions are boolean operators and Conditions top level must end in a boolean, so this tests
// confirm failures for using intrinsics incorrectly.
#[test]
fn condition_function_failure() {
    let x: serde_yaml::Result<ConditionFunction> = serde_yaml::from_str("!Ref LogicalID");
    let y: serde_yaml::Result<ConditionFunction> =
        serde_yaml::from_str("Fn::Cidr: [\"192.168.0.0/24\", 6, 5]");
    let x = x.err().unwrap().to_string();
    let y = y.err().unwrap().to_string();

    assert!(x.contains("unknown variant"));
    assert!(y.contains("unknown variant"));
}

#[test]
fn condition_condition() {
    let expected = ConditionValue::Condition("LogicalID".into());
    assert_eq!(
        expected,
        serde_yaml::from_str("!Condition LogicalID").unwrap()
    );
    assert_eq!(
        expected,
        serde_yaml::from_str("Condition: LogicalID").unwrap()
    );
}
