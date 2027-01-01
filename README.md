# cdk-from-cfn

`cdk-from-cfn` is a command-line tool that converts AWS CloudFormation templates into AWS CDK code. It supports multiple programming languages including TypeScript, Python, Java, Go, and C#.

## Installation

```console
cargo install cdk-from-cfn
```

## Usage

```console
cdk-from-cfn [INPUT] [OUTPUT] --language <LANGUAGE> --name <NAME> [--as <stack|construct>] [--drop-read-only-properties]
```

- `INPUT` is the input file path (STDIN by default).
- `OUTPUT` is the output file path; if not specified, output will be printed on your command line (STDOUT by default).
- `--name` (optional, `-s` for short) sets the name of the generated stack or construct class (`NoctStack` by default). `--stack-name` is a deprecated alias of `--name` and prints a warning.
- `--as` (optional) specifies the output type: `stack` (default) or `construct`. Use `construct` to generate a reusable CDK construct instead of a standalone stack.
- `--drop-read-only-properties` (optional) removes read-only properties from the template and prints a warning for each one. See [Read-only properties](#read-only-properties).

### Class Type Option

By default, cdk-from-cfn generates code that extends `Stack`. You can use the `--as` flag to generate a reusable `Construct` instead:

```console
# Generate a Stack (default)
cdk-from-cfn template.json --language typescript --as stack

# Generate a Construct
cdk-from-cfn template.json --language typescript --as construct
```

When using `construct` mode:
- The generated class extends `Construct` instead of `Stack`
- Props interface does not extend `StackProps`
- Pseudo-parameters like `AWS::StackName` use `Stack.of(this)` to access the parent stack

### Read-only properties

Some properties can only be read from a deployed resource, for example `EniId` of `AWS::EC2::NatGateway`. They can't be set in a template, so cdk-from-cfn fails when it finds one. Use `--drop-read-only-properties` to remove them instead:

```console
cdk-from-cfn template.json --language typescript --drop-read-only-properties
```

## Node.js Module Usage

cdk-from-cfn leverages WebAssembly (WASM) bindings to provide a cross-platform [npm](https://www.npmjs.com/package/cdk-from-cfn) module, which exposes apis to be used in Node.js projects. Simply take a dependency on `cdk-from-cfn` in your package.json and utilize it as you would a normal module. i.e.

```typescript
import * as cdk_from_cfn from 'cdk-from-cfn';

// get supported languages
cdk_from_cfn.supported_languages();

// transmute cfn template into cdk app (generates a Stack by default)
cdk_from_cfn.transmute(template, language, stackName);

// transmute cfn template into a reusable Construct
cdk_from_cfn.transmute(template, language, stackName, 'construct');

// remove read-only properties from the template instead of failing
cdk_from_cfn.transmute(template, language, stackName, 'stack', true);
```

The `transmute` function accepts an optional fourth parameter `classType`:
- `'stack'` (default): generates code extending `Stack`
- `'construct'`: generates code extending `Construct`

The optional fifth parameter `dropReadOnlyProperties` (`false` by default) removes [read-only properties](#read-only-properties) from the template and logs a warning to the console for each one.

## Language and Feature support

| Name         | Enabled by default | Description                           |
| ------------ | :----------------: | ------------------------------------- |
| `typescript` | :heavy_check_mark: | Enables support for TypeScript output |
| `golang`     | :heavy_check_mark: | Enables support for Go output         |
| `java`       | :heavy_check_mark: | Enables support for Java output       |
| `Python`     | :heavy_check_mark: | Enables support for Python output     |
| `csharp`     | :heavy_check_mark: | Enables support for C# output         |

You can enable experimental languages (not enabled by default) by enabling the relevant feature:

```console
$ cargo build --release --features=<feature-name>
Finished release [optimized] target(s) in 0.17s
```

If you want to disable on-by-default languages, you can pass `--no-default-features`:

```console
$ cargo build --release --no-default-features --features=golang
Finished release [optimized] target(s) in 0.17s
```

### Implemented

- [x] Fn::FindInMap
- [x] Fn::Join
- [x] Fn::Sub
- [x] Ref
- [x] Fn::And
- [x] Fn::Equals
- [x] Fn::If
- [x] Fn::Not
- [x] Fn::Or
- [x] Fn::GetAtt
- [x] Fn::Base64 support
- [x] Fn::ImportValue support
- [x] Fn::Select support
- [x] Resource ordering based on dependencies
- [x] Conditions are emitted in ts but not attached to resource conditions
- [x] Metadata emission for updates to asgs / lambda functions.
- [x] Emission of outputs / exports
- [x] Fn::GetAZs support
- [x] Adding depends-on, and ordering based on it too.
- [x] Deletion policy
- [x] Fn::Cidr support

### Remaining

There are known unsupported features. Working on them in priority order:

- [ ] Create policy
- [ ] ssm metadata references
- [ ] secretsmanager references
