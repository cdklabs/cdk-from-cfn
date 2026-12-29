package main

import (
	"fmt"

	cdk "github.com/aws/aws-cdk-go/awscdk/v2"
	ec2 "github.com/aws/aws-cdk-go/awscdk/v2/awsec2"
	"github.com/aws/constructs-go/constructs/v10"
	"github.com/aws/jsii-runtime-go"
)

type Ec2EncryptionConstructProps struct {
	Environment *string
	DatabaseType *string
	UseEncryption interface{/* Boolean */}
	EncryptedAmi *string
	UnencryptedAmi *string
	SubnetType *string
	EnableMonitoringParameter interface{/* Boolean */}
}

type Ec2EncryptionConstruct struct {
	constructs.Construct
}

func NewEc2EncryptionConstruct(scope constructs.Construct, id string, props *Ec2EncryptionConstructProps) *Ec2EncryptionConstruct {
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

	construct := constructs.NewConstruct(scope, &id)

	regionToAmiCfnMapping := cdk.NewCfnMapping(construct, jsii.String("RegionToAMI"), nil)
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
		construct,
		jsii.String("PrivateSecurityGroup"),
		&ec2.CfnSecurityGroupProps{
			GroupDescription: jsii.String("Private security group"),
		},
	)

	publicSecurityGroup := ec2.NewCfnSecurityGroup(
		construct,
		jsii.String("PublicSecurityGroup"),
		&ec2.CfnSecurityGroupProps{
			GroupDescription: jsii.String("Public security group"),
		},
	)

	ec2.NewCfnInstance(
		construct,
		jsii.String("MyApp"),
		&ec2.CfnInstanceProps{
			ImageId: regionToAmiCfnMapping.FindInMap(cdk.Stack_Of(construct).Region(), jsii.String("AMI"), nil),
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

	return &Ec2EncryptionConstruct{
		Construct: construct,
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

