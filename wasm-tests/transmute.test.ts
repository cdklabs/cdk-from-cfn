import * as assert from  'node:assert/strict';
import * as fs from 'fs/promises';
import * as path from 'path';
import { describe, test } from 'node:test';
import * as cdk_from_cfn from 'cdk-from-cfn';

describe('with sqs template', async () => {
  // GIVEN
  const tpl = await loadTemplate('sqs-template.json');

  test('doing a simple transmute', async () => {
    // WHEN
    const output = cdk_from_cfn.transmute(tpl, 'typescript', 'SqsStack');

    // THEN - no exception
  });

  test('transmute with class_type=stack (default)', async () => {
    // WHEN
    const output = cdk_from_cfn.transmute(tpl, 'typescript', 'SqsStack', 'stack');

    // THEN - generates cdk.Stack based code
    assert.ok(output.includes('extends cdk.Stack'));
    assert.ok(output.includes('scope: cdk.App'));
    assert.ok(!output.includes("import { Construct } from 'constructs'"));
  });

  test('transmute with class_type=construct', async () => {
    // WHEN
    const output = cdk_from_cfn.transmute(tpl, 'typescript', 'SqsConstruct', 'construct');

    // THEN - generates Construct based code
    assert.ok(output.includes('extends Construct'));
    assert.ok(output.includes('scope: Construct'));
    assert.ok(output.includes("import { Construct } from 'constructs'"));
    assert.ok(!output.includes('extends cdk.Stack'));
  });

  test('exception, not panic: invalid class_type value', async () => {
    // WHEN
    assert.throws(() => {
      cdk_from_cfn.transmute(tpl, 'typescript', 'SqsStack', 'invalid');
    }, /Invalid class type/);
  });

  test('exception, not panic: unsupported language', async () => {
    // WHEN
    assert.throws(() =>  {
      cdk_from_cfn.transmute(tpl, 'rust', 'SqsStack');
    }, /not a supported language/);
  });
});

test('exception, not panic: cyclic references', async () => {
  // GIVEN
  const tpl = await loadTemplate('cyclic-references.json');

  // WHEN
  assert.throws(() =>  {
    cdk_from_cfn.transmute(tpl, 'typescript', 'SqsStack');
  }, /cyclic references/);
});

test('exception, not panic: invalid reference', async () => {
  // GIVEN
  const tpl = await loadTemplate('invalid-reference.json');

  // WHEN
  assert.throws(() =>  {
    cdk_from_cfn.transmute(tpl, 'typescript', 'SqsStack');
  }, /reference to an unknown logical id/);
});

describe('with a read-only property', async () => {
  // GIVEN
  const tpl = await loadTemplate('read-only-property.json');

  test('exception, not panic: read-only property', async () => {
    // WHEN
    assert.throws(() => {
      cdk_from_cfn.transmute(tpl, 'typescript', 'NatStack');
    }, /EniId is a read-only property of AWS::EC2::NatGateway/);
  });

  test('transmute with drop_read_only_properties=true', async (t) => {
    const warn = t.mock.method(console, 'warn', () => {});

    // WHEN
    const output = cdk_from_cfn.transmute(tpl, 'typescript', 'NatStack', 'stack', true);

    // THEN - the property is removed with a warning
    assert.ok(output.includes("subnetId: 'subnet-12345678'"));
    assert.ok(!output.includes('eni-12345678'));
    assert.equal(warn.mock.callCount(), 1);
    assert.match(warn.mock.calls[0].arguments[0], /removed read-only property EniId from resource Gateway/);
  });
});

async function loadTemplate(name: string) {
  return await fs.readFile(path.join(__dirname, name), 'utf-8');
}