package main

import (
	"fmt"

	cdk "github.com/aws/aws-cdk-go/awscdk/v2"
	ec2 "github.com/aws/aws-cdk-go/awscdk/v2/awsec2"
	"github.com/aws/constructs-go/constructs/v10"
	"github.com/aws/jsii-runtime-go"
)

type Ec2EncryptionStackProps struct {
	cdk.StackProps
	Environment *string
	DatabaseType *string
	UseEncryption interface{/* Boolean */}
	EncryptedAmi *string
	UnencryptedAmi *string
	SubnetType *string
	EnableMonitoringParameter interface{/* Boolean */}
}

type Ec2EncryptionStack struct {
	cdk.Stack
}

func NewEc2EncryptionStack(scope constructs.Construct, id string, props *Ec2EncryptionStackProps) *Ec2EncryptionStack {
	regionToAmi := map[string]map[string]*string{
		"us-east-1": map[string]*string{
			"AMI": jsii.String("ami-0c02fb55956c7d316"),
		},
		"us-west-2": map[string]*string{
			"AMI": jsii.String("ami-008fe2fc65df48dac"),
		},
		"eu-west-1": map[string]*string{
			"AMI": jsii.String("ami-0c9c942bd7bf113a2"),
		},
		"ap-southeast-1": map[string]*string{
			"AMI": jsii.String("ami-0c802847a7dd848c0"),
		},
		"us-east-2": map[string]*string{
			"AMI": jsii.String("ami-0900fe555666598a2"),
		},
	}

	var sprops cdk.StackProps
	if props != nil {
		sprops = props.StackProps
	}
	stack := cdk.NewStack(scope, &id, &sprops)

	regionToAmiCfnMapping := cdk.NewCfnMapping(stack, jsii.String("RegionToAMI"), nil)
	for topLevelKey, values := range regionToAmi {
		for secondLevelKey, value := range values {
			regionToAmiCfnMapping.SetValue(jsii.String(topLevelKey), jsii.String(secondLevelKey), value)
		}
	}

	hasDatabase := *props.DatabaseType == "mysql"

	isProduction := *props.Environment == "prod"

	monitoringDisabled := !("true" == cfnString(props.EnableMonitoringParameter))

	monitoringEnabled := cfnString(props.EnableMonitoringParameter) == "true"

	usePrivateSecurityGroup := (*props.SubnetType == "Private1" || *props.SubnetType == "Private2")

	keyPairProd := !isProduction

	useEncryption := (isProduction && hasDatabase)

	privateSecurityGroup := ec2.NewCfnSecurityGroup(
		stack,
		jsii.String("PrivateSecurityGroup"),
		&ec2.CfnSecurityGroupProps{
			GroupDescription: jsii.String("Private security group"),
		},
	)

	publicSecurityGroup := ec2.NewCfnSecurityGroup(
		stack,
		jsii.String("PublicSecurityGroup"),
		&ec2.CfnSecurityGroupProps{
			GroupDescription: jsii.String("Public security group"),
		},
	)

	ec2.NewCfnInstance(
		stack,
		jsii.String("MyApp"),
		&ec2.CfnInstanceProps{
			ImageId: regionToAmiCfnMapping.FindInMap(stack.Region(), jsii.String("AMI"), nil),
			InstanceType: jsii.String("t3.micro"),
			Tags: &[]*cdk.CfnTag{
				&cdk.CfnTag{
					Key: jsii.String("Name"),
					Value: cdk.Fn_Select(jsii.Number(1), cdk.Fn_Split(jsii.String("-"), jsii.String("My-EC2-Instance"))),
				},
			},
			SecurityGroups: &[]*string{
				ifCondition(
					usePrivateSecurityGroup,
					privateSecurityGroup.Ref(),
					publicSecurityGroup.Ref(),
				),
			},
		},
	)

	return &Ec2EncryptionStack{
		Stack: stack,
	}
}

/// cfnString returns a value as the string that CloudFormation compares
/// in Fn::Equals and uses as a mapping key, such as "42" for 42.
func cfnString(value interface{}) string {
	switch v := value.(type) {
	case *string:
		return *v
	case *bool:
		return fmt.Sprint(*v)
	case *float64:
		return cfnString(*v)
	case float64:
		if v == float64(int64(v)) {
			return fmt.Sprint(int64(v)) // 1000000, not 1e+06
		}
	}
	return fmt.Sprint(value)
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

