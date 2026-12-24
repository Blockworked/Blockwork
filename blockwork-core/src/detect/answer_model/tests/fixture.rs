//! Writes the tiny ONNX files the tests load. Every model is under 2 KB: a
//! constant answer, or a few steps that really look at the picture.

use prost::Message;
use tract_onnx::pb::{self, tensor_shape_proto::dimension::Value as Dim, type_proto};

pub struct Fixture {
    pub proto: pb::ModelProto,
}

fn typed(name: &str, elem_type: i32, dims: &[i64]) -> pb::ValueInfoProto {
    pb::ValueInfoProto {
        name: name.into(),
        r#type: Some(pb::TypeProto {
            value: Some(type_proto::Value::TensorType(type_proto::Tensor {
                elem_type,
                shape: Some(pb::TensorShapeProto {
                    dim: dims
                        .iter()
                        .map(|d| pb::tensor_shape_proto::Dimension {
                            // A negative size stands for one left open.
                            value: Some(if *d < 0 {
                                Dim::DimParam("n".into())
                            } else {
                                Dim::DimValue(*d)
                            }),
                            ..Default::default()
                        })
                        .collect(),
                }),
            })),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn floats(name: &str, dims: &[i64], data: &[f32]) -> pb::TensorProto {
    pb::TensorProto {
        name: name.into(),
        dims: dims.to_vec(),
        data_type: 1,
        float_data: data.to_vec(),
        ..Default::default()
    }
}

pub fn ints(name: &str, data: &[i64]) -> pb::TensorProto {
    pb::TensorProto {
        name: name.into(),
        dims: vec![data.len() as i64],
        data_type: 7,
        int64_data: data.to_vec(),
        ..Default::default()
    }
}

pub fn attribute(name: &str, values: &[i64]) -> pb::AttributeProto {
    pb::AttributeProto {
        name: name.into(),
        r#type: pb::attribute_proto::AttributeType::Ints as i32,
        ints: values.to_vec(),
        ..Default::default()
    }
}

impl Fixture {
    /// A model with one picture input and no steps yet.
    pub fn new(input: &[i64]) -> Fixture {
        Fixture {
            proto: pb::ModelProto {
                ir_version: 8,
                opset_import: vec![pb::OperatorSetIdProto {
                    domain: String::new(),
                    version: 17,
                }],
                graph: Some(pb::GraphProto {
                    name: "fixture".into(),
                    input: vec![typed("picture", 1, input)],
                    ..Default::default()
                }),
                ..Default::default()
            },
        }
    }

    pub fn graph(&mut self) -> &mut pb::GraphProto {
        self.proto.graph.as_mut().unwrap()
    }

    pub fn weight(mut self, tensor: pb::TensorProto) -> Self {
        self.graph().initializer.push(tensor);
        self
    }

    pub fn step(
        mut self,
        op: &str,
        inputs: &[&str],
        output: &str,
        attributes: Vec<pb::AttributeProto>,
    ) -> Self {
        self.graph().node.push(pb::NodeProto {
            input: inputs.iter().map(|i| i.to_string()).collect(),
            output: vec![output.into()],
            op_type: op.into(),
            attribute: attributes,
            ..Default::default()
        });
        self
    }

    pub fn output(mut self, name: &str, dims: &[i64]) -> Self {
        self.graph().output.push(typed(name, 1, dims));
        self
    }

    /// An output that is always `data`.
    pub fn constant(self, name: &str, dims: &[i64], data: &[f32]) -> Self {
        let weight = format!("{name} data");
        self.weight(floats(&weight, dims, data))
            .step("Identity", &[&weight], name, vec![])
            .output(name, dims)
    }

    pub fn metadata(mut self, key: &str, value: &str) -> Self {
        self.proto.metadata_props.push(pb::StringStringEntryProto {
            key: key.into(),
            value: value.into(),
        });
        self
    }

    pub fn described(self, outputs: serde_json::Value) -> Self {
        let text = serde_json::json!({
            "format": "blockwork.model.v1",
            "input": {"width": 8, "height": 8},
            "outputs": outputs,
        });
        self.metadata("blockwork.model", &text.to_string())
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.proto.encode_to_vec()
    }
}

/// Finds the brightest spot of an 8 by 8 picture on a 4 by 4 map: gray,
/// averaged over 2 by 2 pixels, times 40 so softmax settles on one place.
pub fn finds_bright_spot() -> Fixture {
    Fixture::new(&[1, 3, 8, 8])
        .weight(floats("weigh", &[1, 3, 2, 2], &[40.0 / 12.0; 12]))
        .step(
            "Conv",
            &["picture", "weigh"],
            "map",
            vec![attribute("strides", &[2, 2])],
        )
        .output("map", &[1, 1, 4, 4])
}
