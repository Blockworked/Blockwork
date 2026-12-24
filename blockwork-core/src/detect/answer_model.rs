//! Runs models that carry a description (see `answers`), with the same
//! runtime as the box detectors. The file is treated as untrusted: it's
//! checked before it runs, and nothing outside it is read.

use super::answers::{Description, METADATA_KEY};
use super::onnx::{Device, Plan, prepare};
use super::{Detection, Detector, Seen};
use crate::screen::Image;
use std::collections::HashMap;
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tract_onnx::pb;
use tract_onnx::prelude::*;
use tract_onnx::tract_hir::infer::Factoid;

pub(super) const NOT_BOXES: &str =
    "this model gives named answers, not boxes: use it in an Observe window block";

const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_NODES: usize = 50_000;
/// The most memory one value inside the model may take.
const MAX_VALUE_BYTES: usize = 512 * 1024 * 1024;
const TOO_BIG: &str = "the model needs over 512 MB for one step: export a smaller one";
/// These can run forever, and picture models don't need them.
const REFUSED_OPS: [&str; 3] = ["Loop", "Scan", "If"];

#[derive(Clone)]
pub struct AnswerModel {
    plan: Arc<Plan>,
    description: Arc<Description>,
    /// The model's output names, in order.
    outputs: Arc<Vec<String>>,
}

/// Loaded models by path; `None` for a model without a description.
static LOADED: Mutex<Option<HashMap<PathBuf, Option<AnswerModel>>>> = Mutex::new(None);

impl AnswerModel {
    /// The model at `path`, or `None` if it carries no description.
    pub fn load(path: &Path) -> Result<Option<AnswerModel>, String> {
        let mut cache = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        let cache = cache.get_or_insert_with(HashMap::new);
        if let Some(model) = cache.get(path) {
            return Ok(model.clone());
        }
        let model = Self::open(path, Device::Auto)?;
        cache.insert(path.to_path_buf(), model.clone());
        Ok(model)
    }

    /// Loads without the cache, on a chosen device.
    pub fn open(path: &Path, device: Device) -> Result<Option<AnswerModel>, String> {
        guarded(|| {
            let Some((proto, description)) = read_described(path)? else {
                return Ok(None);
            };
            build(&proto, description, device).map(Some)
        })
        .map_err(|e| format!("couldn't load the model {}: {e}", path.display()))
    }

    pub(super) fn forget(path: &Path) {
        let mut cache = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cache) = cache.as_mut() {
            cache.remove(path);
        }
    }

    pub fn description(&self) -> &Description {
        &self.description
    }

    fn run(&self, image: &Image) -> Result<super::answers::Answers, String> {
        let input = self.description.input.prepare(image)?;
        let outputs = guarded(|| run(&*self.plan, &self.description, &input))?;
        self.description.read(|name| {
            let at = self.outputs.iter().position(|output| output == name)?;
            outputs.get(at).map(Vec::as_slice)
        })
    }
}

impl Detector for AnswerModel {
    fn detect(&self, _: &Image) -> Result<Vec<Detection>, String> {
        Err(NOT_BOXES.into())
    }

    fn look(&self, image: &Image, _: Instant) -> Result<Seen, String> {
        Ok(Seen {
            detections: Vec::new(),
            answers: Some(self.run(image)?),
        })
    }
}

/// The description of the model at `path`, if it has one, without loading
/// the model.
pub fn describe(path: &Path) -> Result<Option<Description>, String> {
    guarded(|| Ok(read_described(path)?.map(|(_, description)| description)))
}

/// Runs `f`, turning a panic on a malformed model into an error.
fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        Err(
            "the model file is broken or uses something Blockwork can't run: export it again"
                .into(),
        )
    })
}

fn read_described(path: &Path) -> Result<Option<(pb::ModelProto, Description)>, String> {
    let read = |e: std::io::Error| format!("the file can't be read ({e}): check its permissions");
    let file = std::fs::File::open(path).map_err(read)?;
    // Whatever isn't a readable model is left to the box detector's errors.
    if !file.metadata().map_err(read)?.is_file() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(read)?;
    let too_big = bytes.len() as u64 > MAX_FILE_BYTES;
    let Ok(proto) = tract_onnx::onnx().proto_model_for_read(&mut bytes.as_slice()) else {
        return Ok(None);
    };
    let mut texts = proto
        .metadata_props
        .iter()
        .filter(|p| p.key == METADATA_KEY);
    let Some(text) = texts.next() else {
        return Ok(None);
    };
    if texts.next().is_some() {
        return Err("the model has two descriptions: keep one".into());
    }
    if too_big {
        return Err(format!(
            "the model is over {} MB: export a smaller one",
            MAX_FILE_BYTES / (1024 * 1024)
        ));
    }
    let description = Description::parse(&text.value)?;
    check_graph(&proto, &description)?;
    Ok(Some((proto, description)))
}

/// Refuses what a described model may not do, before anything runs.
fn check_graph(proto: &pb::ModelProto, description: &Description) -> Result<(), String> {
    let graph = proto
        .graph
        .as_ref()
        .ok_or("the model is empty: export it again")?;
    if graph.node.len() > MAX_NODES {
        return Err(format!(
            "the model has over {MAX_NODES} steps: export a smaller one"
        ));
    }
    for node in &graph.node {
        let nested = node
            .attribute
            .iter()
            .any(|a| a.g.is_some() || !a.graphs.is_empty());
        if nested || REFUSED_OPS.contains(&node.op_type.as_str()) {
            return Err(format!(
                "the model uses {:?}, which can run forever: export it without loops or branches",
                node.op_type.chars().take(40).collect::<String>()
            ));
        }
    }
    let inside = graph
        .node
        .iter()
        .flat_map(|n| &n.attribute)
        .flat_map(|a| a.t.iter().chain(&a.tensors));
    if graph.initializer.iter().chain(inside).any(|t| {
        t.data_location == Some(pb::tensor_proto::DataLocation::External as i32)
            || !t.external_data.is_empty()
    }) {
        return Err(
            "the model keeps its weights in another file: export it as one .onnx file".into(),
        );
    }
    let weights: std::collections::HashSet<&str> =
        graph.initializer.iter().map(|t| t.name.as_str()).collect();
    let mut inputs = graph
        .input
        .iter()
        .filter(|i| !weights.contains(i.name.as_str()));
    let (Some(input), None) = (inputs.next(), inputs.next()) else {
        return Err("the model doesn't take exactly one picture: export it with one input".into());
    };
    check_input(input, description)
}

fn check_input(input: &pb::ValueInfoProto, description: &Description) -> Result<(), String> {
    use pb::tensor_shape_proto::dimension::Value::DimValue;
    let Some(pb::type_proto::Value::TensorType(tensor)) =
        input.r#type.as_ref().and_then(|t| t.value.as_ref())
    else {
        return Ok(());
    };
    if tensor.elem_type != pb::tensor_proto::DataType::Float as i32 {
        return Err("the model's input isn't float32: export it with a float32 input".into());
    }
    let Some(shape) = &tensor.shape else {
        return Ok(());
    };
    let wanted = input_shape(description);
    let fits = shape.dim.len() == wanted.len()
        && shape.dim.iter().zip(wanted).all(|(dim, side)| {
            // A named or missing size takes whatever the description says.
            !matches!(dim.value, Some(DimValue(n)) if n != side as i64)
        });
    if !fits {
        return Err(format!(
            "the model's input doesn't have the shape {wanted:?} its description gives: correct \
             the input's width, height or colors"
        ));
    }
    Ok(())
}

fn input_shape(description: &Description) -> [usize; 4] {
    let input = &description.input;
    [1, input.colors.channels(), input.height, input.width]
}

fn build(
    proto: &pb::ModelProto,
    description: Description,
    device: Device,
) -> Result<AnswerModel, String> {
    let outputs: Vec<String> = proto
        .graph
        .iter()
        .flat_map(|g| &g.output)
        .map(|o| o.name.clone())
        .collect();
    let unusable =
        |e: TractError| format!("Blockwork can't run it ({e:#}): export it for ONNX opset 17");
    let mut model = tract_onnx::onnx()
        // No model folder, so a file can't point at another one.
        .model_for_proto_model(proto)
        .and_then(|m| m.with_input_fact(0, f32::fact(input_shape(&description)).into()))
        // Unused steps would otherwise be worked out too.
        .and_then(InferenceModel::into_compact)
        .map_err(unusable)?;
    if !steps_fit(&mut model).map_err(unusable)? {
        return Err(TOO_BIG.into());
    }
    let model = model
        .into_typed()
        .and_then(TypedModel::into_decluttered)
        .map_err(unusable)?;
    let fits = |fact: &TypedFact| {
        fact.shape
            .as_concrete()
            .is_none_or(|shape| bytes(fact.datum_type, shape).is_some())
    };
    if !model
        .nodes()
        .iter()
        .flat_map(|n| &n.outputs)
        .all(|o| fits(&o.fact))
    {
        return Err(TOO_BIG.into());
    }
    description.check_shapes(|name| {
        let at = outputs.iter().position(|output| output == name)?;
        let fact = model.output_fact(at).ok()?;
        fact.datum_type
            .is_float()
            .then(|| fact.shape.as_concrete().map(<[usize]>::to_vec))?
    })?;
    let plan: Arc<Plan> = prepare(model, device).map_err(unusable)?.into();
    // The first run sets the device up; do it before a macro needs an answer.
    run(&*plan, &description, &vec![0.0; description.input.len()])?;
    Ok(AnswerModel {
        plan,
        description: Arc::new(description),
        outputs: Arc::new(outputs),
    })
}

/// A value's size, or `None` when it's over the limit.
fn bytes(kind: DatumType, shape: &[usize]) -> Option<usize> {
    shape
        .iter()
        .try_fold(kind.size_of(), |all, &side| all.checked_mul(side))
        .filter(|&bytes| bytes <= MAX_VALUE_BYTES)
}

/// Whether every step stays within the memory limit. tract works out constant
/// steps while it loads, so this looks at each step's size before its turn.
fn steps_fit(model: &mut InferenceModel) -> TractResult<bool> {
    let mut constants = 0;
    for id in model.eval_order()? {
        let node = model.node(id);
        let mut op = node.op.clone();
        let around = op.observe_outlets(model, node)?;
        let known = |outlets: &[OutletId]| -> TractResult<TVec<InferenceFact>> {
            outlets
                .iter()
                .map(|o| model.outlet_fact(*o).cloned())
                .collect()
        };
        let (inputs, around) = (known(&node.inputs)?, known(&around)?);
        let outputs: TVec<InferenceFact> = node.outputs.iter().map(|o| o.fact.clone()).collect();
        let sizes = op
            .infer_facts(
                inputs.iter().collect(),
                outputs.iter().collect(),
                around.iter().collect(),
            )?
            .1;
        let constant = !inputs.is_empty() && inputs.iter().all(|i| i.value.is_concrete());
        for fact in &sizes {
            let kind = fact.datum_type.concretize();
            let shape = fact.shape.as_concrete_finite()?;
            if let (Some(kind), Some(shape)) = (kind, shape) {
                let Some(size) = bytes(kind, &shape) else {
                    return Ok(false);
                };
                constants += if constant { size } else { 0 };
            }
        }
        if constants > MAX_VALUE_BYTES {
            return Ok(false);
        }
        let found = op
            .infer(
                inputs.iter().collect(),
                outputs.iter().collect(),
                around.iter().collect(),
            )?
            .1;
        for (slot, (fact, old)) in found.iter().zip(&outputs).enumerate() {
            model.set_outlet_fact(OutletId::new(id, slot), fact.unify(old)?)?;
        }
    }
    Ok(true)
}

/// The model's outputs for one prepared picture, as plain numbers.
fn run(plan: &Plan, description: &Description, input: &[f32]) -> Result<Vec<Vec<f32>>, String> {
    let outputs = (|| {
        let tensor = Tensor::from_shape(&input_shape(description), input)?;
        plan.run(tvec!(tensor.into_tvalue()))?
            .iter()
            .map(|output| {
                if !output.datum_type().is_float() {
                    return Ok(Vec::new());
                }
                let output = output.cast_to::<f32>()?;
                Ok(output
                    .to_plain_array_view::<f32>()?
                    .iter()
                    .copied()
                    .collect())
            })
            .collect::<TractResult<Vec<_>>>()
    })();
    outputs.map_err(|e| format!("the model failed ({e:#}): export it again or try another model"))
}

#[cfg(test)]
pub(in crate::detect) mod tests;
