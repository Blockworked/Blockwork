//! Tiny YOLO-shaped ONNX files for tests.
use prost::Message;
use tract_onnx::pb::{self, tensor_shape_proto::dimension::Value as Dim, type_proto};

/// A constant `[1, 4 + labels, 2]` output for a 32 px input. Anchor 0 scores
/// 0.9 for every label, anchor 1 scores 0.3.
pub(crate) fn yolo_onnx(labels: &[&str]) -> Vec<u8> {
    let channels = 4 + labels.len() as i64;
    let tensor = |dims: &[i64]| pb::TypeProto {
        value: Some(type_proto::Value::TensorType(type_proto::Tensor {
            elem_type: 1,
            shape: Some(pb::TensorShapeProto {
                dim: dims
                    .iter()
                    .map(|d| pb::tensor_shape_proto::Dimension {
                        value: Some(Dim::DimValue(*d)),
                        ..Default::default()
                    })
                    .collect(),
            }),
        })),
        ..Default::default()
    };
    let value = |name: &str, dims: &[i64]| pb::ValueInfoProto {
        name: name.into(),
        r#type: Some(tensor(dims)),
        ..Default::default()
    };
    // Channels first: cx, cy, w, h, then one score row per label, for two anchors.
    let mut data = vec![16.0, 4.0, 16.0, 12.0, 16.0, 4.0, 8.0, 4.0];
    for _ in labels {
        data.extend([0.9, 0.3]);
    }
    let names = labels
        .iter()
        .enumerate()
        .map(|(i, l)| format!("{i}: '{l}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let model = pb::ModelProto {
        ir_version: 8,
        opset_import: vec![pb::OperatorSetIdProto {
            domain: String::new(),
            version: 13,
        }],
        metadata_props: vec![pb::StringStringEntryProto {
            key: "names".into(),
            value: format!("{{{names}}}"),
        }],
        graph: Some(pb::GraphProto {
            name: "fixture".into(),
            node: vec![pb::NodeProto {
                input: vec!["boxes".into()],
                output: vec!["output0".into()],
                op_type: "Identity".into(),
                ..Default::default()
            }],
            initializer: vec![pb::TensorProto {
                name: "boxes".into(),
                dims: vec![1, channels, 2],
                data_type: 1,
                float_data: data,
                ..Default::default()
            }],
            input: vec![value("images", &[1, 3, 32, 32])],
            output: vec![value("output0", &[1, channels, 2])],
            ..Default::default()
        }),
        ..Default::default()
    };
    model.encode_to_vec()
}
