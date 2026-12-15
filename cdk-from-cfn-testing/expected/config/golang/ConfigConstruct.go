package main

import (
	"fmt"

	cdk "github.com/aws/aws-cdk-go/awscdk/v2"
	config "github.com/aws/aws-cdk-go/awscdk/v2/awsconfig"
	ec2 "github.com/aws/aws-cdk-go/awscdk/v2/awsec2"
	iam "github.com/aws/aws-cdk-go/awscdk/v2/awsiam"
	lambda "github.com/aws/aws-cdk-go/awscdk/v2/awslambda"
	s3 "github.com/aws/aws-cdk-go/awscdk/v2/awss3"
	sns "github.com/aws/aws-cdk-go/awscdk/v2/awssns"
	"github.com/aws/constructs-go/constructs/v10"
	"github.com/aws/jsii-runtime-go"
)

type ConfigConstructProps struct {
	Ec2VolumeAutoEnableIo interface{/* Boolean */}
	Ec2VolumeTagKey *string
}

/// AWS CloudFormation Sample Template Config: This template demonstrates the usage of AWS Config resources.  **WARNING** You will be billed for the AWS resources used if you create a stack from this template.
type ConfigConstruct struct {
	constructs.Construct
	ConfigRuleForVolumeTagsArn interface{} // TODO: fix to appropriate type
	ConfigRuleForVolumeTagsConfigRuleId interface{} // TODO: fix to appropriate type
	ConfigRuleForVolumeAutoEnableIoComplianceType interface{} // TODO: fix to appropriate type
}

func NewConfigConstruct(scope constructs.Construct, id string, props *ConfigConstructProps) *ConfigConstruct {
	construct := constructs.NewConstruct(scope, &id)

	configBucket := s3.NewCfnBucket(
		construct,
		jsii.String("ConfigBucket"),
		&s3.CfnBucketProps{
			BucketName: jsii.String(fmt.Sprintf("cdk-from-cfn-e2e-test-config-bucket-%v-%v", *cdk.Stack_Of(construct).Account(), *cdk.Stack_Of(construct).Region())),
		},
	)

	configTopic := sns.NewCfnTopic(
		construct,
		jsii.String("ConfigTopic"),
		&sns.CfnTopicProps{
		},
	)

	ec2Volume := ec2.NewCfnVolume(
		construct,
		jsii.String("Ec2Volume"),
		&ec2.CfnVolumeProps{
			AutoEnableIo: props.Ec2VolumeAutoEnableIo,
			Size: jsii.Number(5),
			AvailabilityZone: cdk.Fn_Select(jsii.Number(0), cdk.Fn_GetAzs(jsii.String(""))),
			Tags: &[]*cdk.CfnTag{
				&cdk.CfnTag{
					Key: props.Ec2VolumeTagKey,
					Value: jsii.String("Ec2VolumeTagValue"),
				},
			},
		},
	)

	lambdaExecutionRole := iam.NewCfnRole(
		construct,
		jsii.String("LambdaExecutionRole"),
		&iam.CfnRoleProps{
			AssumeRolePolicyDocument: map[string]interface{} {
				"Version": jsii.String("2012-10-17"),
				"Statement": &[]interface{}{
					map[string]interface{} {
						"Effect": jsii.String("Allow"),
						"Principal": map[string]interface{} {
							"Service": &[]interface{}{
								jsii.String("lambda.amazonaws.com"),
							},
						},
						"Action": &[]interface{}{
							jsii.String("sts:AssumeRole"),
						},
					},
				},
			},
			Policies: &[]interface{}{
				&iam.CfnRole_PolicyProperty{
					PolicyName: jsii.String("root"),
					PolicyDocument: map[string]interface{} {
						"Version": jsii.String("2012-10-17"),
						"Statement": &[]interface{}{
							map[string]interface{} {
								"Effect": jsii.String("Allow"),
								"Action": &[]interface{}{
									jsii.String("logs:*"),
									jsii.String("config:PutEvaluations"),
									jsii.String("ec2:DescribeVolumeAttribute"),
								},
								"Resource": jsii.String("*"),
							},
						},
					},
				},
			},
		},
	)

	configRole := iam.NewCfnRole(
		construct,
		jsii.String("ConfigRole"),
		&iam.CfnRoleProps{
			AssumeRolePolicyDocument: map[string]interface{} {
				"Version": jsii.String("2012-10-17"),
				"Statement": &[]interface{}{
					map[string]interface{} {
						"Effect": jsii.String("Allow"),
						"Principal": map[string]interface{} {
							"Service": &[]interface{}{
								jsii.String("config.amazonaws.com"),
							},
						},
						"Action": &[]interface{}{
							jsii.String("sts:AssumeRole"),
						},
					},
				},
			},
			ManagedPolicyArns: &[]*string{
				jsii.String("arn:aws:iam::aws:policy/service-role/AWS_ConfigRole"),
			},
			Policies: &[]interface{}{
				&iam.CfnRole_PolicyProperty{
					PolicyName: jsii.String("root"),
					PolicyDocument: map[string]interface{} {
						"Version": jsii.String("2012-10-17"),
						"Statement": &[]interface{}{
							map[string]interface{} {
								"Effect": jsii.String("Allow"),
								"Action": jsii.String("s3:GetBucketAcl"),
								"Resource": cdk.Fn_Join(jsii.String(""), &[]*string{
									jsii.String("arn:aws:s3:::"),
									configBucket.Ref(),
								}),
							},
							map[string]interface{} {
								"Effect": jsii.String("Allow"),
								"Action": jsii.String("s3:PutObject"),
								"Resource": cdk.Fn_Join(jsii.String(""), &[]*string{
									jsii.String("arn:aws:s3:::"),
									configBucket.Ref(),
									jsii.String("/AWSLogs/"),
									cdk.Stack_Of(construct).Account(),
									jsii.String("/*"),
								}),
								"Condition": map[string]interface{} {
									"StringEquals": map[string]interface{} {
										"S3XAmzAcl": jsii.String("bucket-owner-full-control"),
									},
								},
							},
							map[string]interface{} {
								"Effect": jsii.String("Allow"),
								"Action": jsii.String("config:Put*"),
								"Resource": jsii.String("*"),
							},
						},
					},
				},
			},
		},
	)

	sns.NewCfnTopicPolicy(
		construct,
		jsii.String("ConfigTopicPolicy"),
		&sns.CfnTopicPolicyProps{
			PolicyDocument: map[string]interface{} {
				"Id": jsii.String("ConfigTopicPolicy"),
				"Version": jsii.String("2012-10-17"),
				"Statement": &[]interface{}{
					map[string]interface{} {
						"Effect": jsii.String("Allow"),
						"Principal": map[string]interface{} {
							"Service": jsii.String("config.amazonaws.com"),
						},
						"Action": jsii.String("SNS:Publish"),
						"Resource": jsii.String("*"),
					},
				},
			},
			Topics: &[]*string{
				configTopic.Ref(),
			},
		},
	)

	config.NewCfnDeliveryChannel(
		construct,
		jsii.String("DeliveryChannel"),
		&config.CfnDeliveryChannelProps{
			ConfigSnapshotDeliveryProperties: &config.CfnDeliveryChannel_ConfigSnapshotDeliveryPropertiesProperty{
				DeliveryFrequency: jsii.String("Six_Hours"),
			},
			S3BucketName: configBucket.Ref(),
			SnsTopicArn: configTopic.Ref(),
		},
	)

	volumeAutoEnableIoComplianceCheck := lambda.NewCfnFunction(
		construct,
		jsii.String("VolumeAutoEnableIOComplianceCheck"),
		&lambda.CfnFunctionProps{
			Code: &lambda.CfnFunction_CodeProperty{
				ZipFile: cdk.Fn_Join(jsii.String("\n"), &[]*string{
					jsii.String("var aws  = require('aws-sdk');"),
					jsii.String("var config = new aws.ConfigService();"),
					jsii.String("var ec2 = new aws.EC2();"),
					jsii.String("exports.handler = function(event, context) {"),
					jsii.String("    compliance = evaluateCompliance(event, function(compliance, event) {"),
					jsii.String("        var configurationItem = JSON.parse(event.invokingEvent).configurationItem;"),
					jsii.String("        var putEvaluationsRequest = {"),
					jsii.String("            Evaluations: [{"),
					jsii.String("                ComplianceResourceType: configurationItem.resourceType,"),
					jsii.String("                ComplianceResourceId: configurationItem.resourceId,"),
					jsii.String("                ComplianceType: compliance,"),
					jsii.String("                OrderingTimestamp: configurationItem.configurationItemCaptureTime"),
					jsii.String("            }],"),
					jsii.String("            ResultToken: event.resultToken"),
					jsii.String("        };"),
					jsii.String("        config.putEvaluations(putEvaluationsRequest, function(err, data) {"),
					jsii.String("            if (err) context.fail(err);"),
					jsii.String("            else context.succeed(data);"),
					jsii.String("        });"),
					jsii.String("    });"),
					jsii.String("};"),
					jsii.String("function evaluateCompliance(event, doReturn) {"),
					jsii.String("    var configurationItem = JSON.parse(event.invokingEvent).configurationItem;"),
					jsii.String("    var status = configurationItem.configurationItemStatus;"),
					jsii.String("    if (configurationItem.resourceType !== 'AWS::EC2::Volume' || event.eventLeftScope || (status !== 'OK' && status !== 'ResourceDiscovered'))"),
					jsii.String("        doReturn('NOT_APPLICABLE', event);"),
					jsii.String("    else ec2.describeVolumeAttribute({VolumeId: configurationItem.resourceId, Attribute: 'autoEnableIO'}, function(err, data) {"),
					jsii.String("        if (err) context.fail(err);"),
					jsii.String("        else if (data.AutoEnableIO.Value) doReturn('COMPLIANT', event);"),
					jsii.String("        else doReturn('NON_COMPLIANT', event);"),
					jsii.String("    });"),
					jsii.String("}"),
				}),
			},
			Handler: jsii.String("index.handler"),
			Runtime: jsii.String("nodejs18.x"),
			Timeout: jsii.Number(30),
			Role: lambdaExecutionRole.AttrArn(),
		},
	)

	configPermissionToCallLambda := lambda.NewCfnPermission(
		construct,
		jsii.String("ConfigPermissionToCallLambda"),
		&lambda.CfnPermissionProps{
			FunctionName: volumeAutoEnableIoComplianceCheck.AttrArn(),
			Action: jsii.String("lambda:InvokeFunction"),
			Principal: jsii.String("config.amazonaws.com"),
		},
	)

	configRecorder := config.NewCfnConfigurationRecorder(
		construct,
		jsii.String("ConfigRecorder"),
		&config.CfnConfigurationRecorderProps{
			Name: jsii.String("default"),
			RecordingGroup: &config.CfnConfigurationRecorder_RecordingGroupProperty{
				ResourceTypes: &[]*string{
					jsii.String("AWS::EC2::Volume"),
				},
			},
			RoleArn: configRole.AttrArn(),
		},
	)

	configRuleForVolumeAutoEnableIo := config.NewCfnConfigRule(
		construct,
		jsii.String("ConfigRuleForVolumeAutoEnableIO"),
		&config.CfnConfigRuleProps{
			ConfigRuleName: jsii.String("ConfigRuleForVolumeAutoEnableIO"),
			Scope: &config.CfnConfigRule_ScopeProperty{
				ComplianceResourceId: ec2Volume.Ref(),
				ComplianceResourceTypes: &[]*string{
					jsii.String("AWS::EC2::Volume"),
				},
			},
			Source: &config.CfnConfigRule_SourceProperty{
				Owner: jsii.String("CUSTOM_LAMBDA"),
				SourceDetails: &[]interface{}{
					&config.CfnConfigRule_SourceDetailProperty{
						EventSource: jsii.String("aws.config"),
						MessageType: jsii.String("ConfigurationItemChangeNotification"),
					},
				},
				SourceIdentifier: volumeAutoEnableIoComplianceCheck.AttrArn(),
			},
		},
	)

	configRuleForVolumeTags := config.NewCfnConfigRule(
		construct,
		jsii.String("ConfigRuleForVolumeTags"),
		&config.CfnConfigRuleProps{
			InputParameters: map[string]interface{} {
				"Tag1Key": jsii.String("CostCenter"),
			},
			Scope: &config.CfnConfigRule_ScopeProperty{
				ComplianceResourceTypes: &[]*string{
					jsii.String("AWS::EC2::Volume"),
				},
			},
			Source: &config.CfnConfigRule_SourceProperty{
				Owner: jsii.String("AWS"),
				SourceIdentifier: jsii.String("REQUIRED_TAGS"),
			},
		},
	)

	return &ConfigConstruct{
		Construct: construct,
		ConfigRuleForVolumeTagsArn: configRuleForVolumeTags.AttrArn(),
		ConfigRuleForVolumeTagsConfigRuleId: configRuleForVolumeTags.AttrConfigRuleId(),
		ConfigRuleForVolumeAutoEnableIoComplianceType: configRuleForVolumeAutoEnableIo.AttrComplianceType(),
	}
}

