package main

import (
	cdk "github.com/aws/aws-cdk-go/awscdk/v2"
	s3 "github.com/aws/aws-cdk-go/awscdk/v2/awss3"
	sqs "github.com/aws/aws-cdk-go/awscdk/v2/awssqs"
	"github.com/aws/constructs-go/constructs/v10"
	"github.com/aws/jsii-runtime-go"
)

type SimpleConstructProps struct {
	/// The prefix for the bucket name
	BucketNamePrefix *string
	LogDestinationBucketName interface{/* AWS::SSM::Parameter::Value<String> */}
	/// A number parameter to test type generation
	NumberParam *float64
}

/// An example stack that uses many of the syntax elements permitted in a
/// CloudFormation template, but does not attempt to represent a realistic stack.
type SimpleConstruct struct {
	constructs.Construct
	/// The ARN of the bucket in this template!
	BucketArn interface{} // TODO: fix to appropriate type
	/// The ARN of the SQS Queue
	QueueArn interface{} // TODO: fix to appropriate type
	/// Whether this is a large region or not
	IsLarge interface{} // TODO: fix to appropriate type
}

func NewSimpleConstruct(scope constructs.Construct, id string, props *SimpleConstructProps) *SimpleConstruct {
	/*
	booleans := map[string]map[string]*bool{
		"True": map[string]*bool{
			"true": jsii.Bool(true),
		},
		"False": map[string]*bool{
			"false": jsii.Bool(false),
		},
	}
	*/

	/*
	lists := map[string]map[string][]*string{
		"Candidates": map[string][]*string{
			"Empty": []*string{
			},
			"Singleton": []*string{
				jsii.String("One"),
			},
			"Pair": []*string{
				jsii.String("One"),
				jsii.String("Two"),
			},
		},
	}
	*/

	/*
	numbers := map[string]map[string]*float64{
		"Prime": map[string]*float64{
			"Eleven": jsii.Number(11),
			"Thirteen": jsii.Number(13),
			"Seventeen": jsii.Number(17),
		},
	}
	*/

	strings := map[string]map[string]*string{
		"Foos": map[string]*string{
			"Foo1": jsii.String("Foo1"),
			"Foo2": jsii.String("Foo2"),
		},
		"Bars": map[string]*string{
			"Bar": jsii.String("Bar"),
		},
	}

	table := map[string]map[string]interface{}{
		"Values": map[string]interface{}{
			"Boolean": jsii.Bool(true),
			"Float": jsii.Number(3.14),
			"List": []*string{
				jsii.String("1"),
				jsii.String("2"),
				jsii.String("3"),
			},
			"Number": jsii.Number(42),
			"String": jsii.String("Baz"),
		},
	}

	construct := constructs.NewConstruct(scope, &id)

	isUs := *cdk.Fn_Select(jsii.Number(0), cdk.Fn_Split(jsii.String("-"), cdk.Stack_Of(construct).Region())) == "us"

	isUsEast1 := *cdk.Stack_Of(construct).Region() == "us-east-1"

	isLargeRegion := isUsEast1

	queue := sqs.NewCfnQueue(
		construct,
		jsii.String("Queue"),
		&sqs.CfnQueueProps{
			DelaySeconds: jsii.Number(42),
			SqsManagedSseEnabled: jsii.Bool(false),
			KmsMasterKeyId: cdk.Fn_ImportValue(jsii.String("Shared-KmsKeyArn")),
			QueueName: cdk.Fn_Join(jsii.String("-"), &[]*string{
				cdk.Stack_Of(construct).StackName(),
				strings["Bars"]["Bar"],
				cdk.Fn_Select(jsii.Number(1), cdk.Fn_GetAzs(cdk.Stack_Of(construct).Region())),
			}),
			RedrivePolicy: nil,
			VisibilityTimeout: jsii.Number(120),
		},
	)

	bucket := s3.NewCfnBucket(
		construct,
		jsii.String("Bucket"),
		&s3.CfnBucketProps{
			AccessControl: jsii.String("Private"),
			LoggingConfiguration: &s3.CfnBucket_LoggingConfigurationProperty{
				DestinationBucketName: props.LogDestinationBucketName,
			},
			WebsiteConfiguration: &s3.CfnBucket_WebsiteConfigurationProperty{
				RedirectAllRequestsTo: &s3.CfnBucket_RedirectAllRequestsToProperty{
					HostName: jsii.String("example.com"),
					Protocol: jsii.String("https"),
				},
			},
			Tags: &[]*cdk.CfnTag{
				&cdk.CfnTag{
					Key: jsii.String("FancyTag"),
					Value: ifCondition(
						isUsEast1,
						cdk.Fn_Base64(table["Values"]["String"]),
						cdk.Fn_Base64(jsii.String("8CiMvAo=")),
					),
				},
			},
		},
	)

	cdk.NewCfnOutput(construct, jsii.String("CfnOutputBucketArn"), &cdk.CfnOutputProps{
		Key: jsii.String("BucketArn"),
		Description: jsii.String("The ARN of the bucket in this template!"),
		ExportName: jsii.String("ExportName"),
		Value: bucket.AttrArn(),
	})

	return &SimpleConstruct{
		Construct: construct,
		BucketArn: bucket.AttrArn(),
		QueueArn: queue.Ref(),
		IsLarge: ifCondition(
			isLargeRegion,
			jsii.Bool(true),
			jsii.Bool(false),
		),
	}
}

/// ifCondition is a helper function that replicates the ternary
/// operator that can be found in other languages. It is conceptually
/// equivalent to writing `cond ? whenTrue : whenFalse`, meaning it
/// returns `whenTrue` if `cond` is `true`, and `whenFalse` otherwise.
func ifCondition[T any](cond bool, whenTrue T, whenFalse T) T {
	if cond {
		return whenTrue
	}
	return whenFalse
}

