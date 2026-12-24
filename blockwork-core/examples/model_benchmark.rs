//! Times a network of about 20 million parameters through Blockwork's model
//! runner, from a 1280 by 720 picture to named answers. Its weights are
//! random and written on the spot, so nothing is downloaded.
//!
//! cargo run --release -p blockwork-core --example model_benchmark -- \
//!     <vit|conv> <width> <height> <cpu|gpu> [seconds] [threads]

use blockwork_core::detect::Detector;
use blockwork_core::detect::answer_model::AnswerModel;
use blockwork_core::detect::onnx::Device;
use blockwork_core::screen::Image;
use fixture::{Fixture, attribute, ints};
use std::time::{Duration, Instant};
use tract_linalg::multithread::{Executor, set_default_executor};
use tract_onnx::pb;

#[allow(dead_code)]
#[path = "../src/detect/answer_model/tests/fixture.rs"]
mod fixture;

/// Runs timed at most.
const MOST_RUNS: usize = 2000;

/// Builds a network step by step, naming values as it goes.
struct Net {
    model: Fixture,
    names: usize,
    parameters: usize,
    seed: u64,
}

impl Net {
    fn name(&mut self) -> String {
        self.names += 1;
        format!("v{}", self.names)
    }

    /// Random weights around zero, stored as raw bytes.
    fn random(&mut self, dims: &[i64], spread: f32) -> String {
        let len = dims.iter().product::<i64>() as usize;
        self.parameters += len;
        let mut raw = Vec::with_capacity(len * 4);
        for _ in 0..len {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            let unit = (self.seed >> 40) as f32 / (1u32 << 24) as f32;
            raw.extend(((unit - 0.5) * 2.0 * spread).to_le_bytes());
        }
        let name = self.name();
        self.model.graph().initializer.push(pb::TensorProto {
            name: name.clone(),
            dims: dims.to_vec(),
            data_type: 1,
            raw_data: raw,
            ..Default::default()
        });
        name
    }

    fn number(&mut self, value: f32) -> String {
        let name = self.name();
        let tensor = fixture::floats(&name, &[], &[value]);
        self.model.graph().initializer.push(tensor);
        name
    }

    fn sizes(&mut self, values: &[i64]) -> String {
        let name = self.name();
        self.model.graph().initializer.push(ints(&name, values));
        name
    }

    fn step(&mut self, op: &str, inputs: &[&str], attributes: Vec<pb::AttributeProto>) -> String {
        let name = self.name();
        self.model.graph().node.push(pb::NodeProto {
            input: inputs.iter().map(|i| i.to_string()).collect(),
            output: vec![name.clone()],
            op_type: op.into(),
            attribute: attributes,
            ..Default::default()
        });
        name
    }

    fn linear(&mut self, x: &str, from: i64, to: i64) -> String {
        let weight = self.random(&[from, to], (3.0 / from as f32).sqrt());
        let bias = self.random(&[to], 0.01);
        let x = self.step("MatMul", &[x, &weight], vec![]);
        self.step("Add", &[&x, &bias], vec![])
    }

    fn norm(&mut self, x: &str, size: i64) -> String {
        let scale = self.random(&[size], 1.0);
        let bias = self.random(&[size], 0.01);
        self.step(
            "LayerNormalization",
            &[x, &scale, &bias],
            vec![int("axis", -1)],
        )
    }

    fn conv(&mut self, x: &str, from: i64, to: i64, side: i64, stride: i64) -> String {
        let weight = self.random(
            &[to, from, side, side],
            (3.0 / (from * side * side) as f32).sqrt(),
        );
        let bias = self.random(&[to], 0.01);
        let pad = side / 2;
        let attributes = vec![
            attribute("strides", &[stride, stride]),
            attribute("pads", &[pad, pad, pad, pad]),
        ];
        self.step("Conv", &[x, &weight, &bias], attributes)
    }
}

fn int(name: &str, value: i64) -> pb::AttributeProto {
    pb::AttributeProto {
        name: name.into(),
        r#type: pb::attribute_proto::AttributeType::Int as i32,
        i: value,
        ..Default::default()
    }
}

/// ViT-S/16: 12 layers of 384 with 6 heads, pooled by averaging.
fn vit(net: &mut Net, width: i64, height: i64) -> (String, i64) {
    const SIZE: i64 = 384;
    const HEADS: i64 = 6;
    let patches = (width / 16) * (height / 16);
    let weight = net.random(&[SIZE, 3, 16, 16], 0.02);
    let strides = vec![attribute("strides", &[16, 16])];
    let x = net.step("Conv", &["picture", &weight], strides);
    let shape = net.sizes(&[1, SIZE, patches]);
    let x = net.step("Reshape", &[&x, &shape], vec![]);
    let x = net.step("Transpose", &[&x], vec![attribute("perm", &[0, 2, 1])]);
    let place = net.random(&[1, patches, SIZE], 0.02);
    let mut x = net.step("Add", &[&x, &place], vec![]);
    let split = net.sizes(&[1, patches, HEADS, SIZE / HEADS]);
    let join = net.sizes(&[1, patches, SIZE]);
    let shrink = net.number(1.0 / ((SIZE / HEADS) as f32).sqrt());
    let (root, one, half) = (net.number(2f32.sqrt()), net.number(1.0), net.number(0.5));
    for _ in 0..12 {
        let y = net.norm(&x, SIZE);
        let mut parts = Vec::new();
        for order in [[0, 2, 1, 3], [0, 2, 3, 1], [0, 2, 1, 3]] {
            let part = net.linear(&y, SIZE, SIZE);
            let part = net.step("Reshape", &[&part, &split], vec![]);
            parts.push(net.step("Transpose", &[&part], vec![attribute("perm", &order)]));
        }
        let y = net.step("MatMul", &[&parts[0], &parts[1]], vec![]);
        let y = net.step("Mul", &[&y, &shrink], vec![]);
        let y = net.step("Softmax", &[&y], vec![int("axis", -1)]);
        let y = net.step("MatMul", &[&y, &parts[2]], vec![]);
        let y = net.step("Transpose", &[&y], vec![attribute("perm", &[0, 2, 1, 3])]);
        let y = net.step("Reshape", &[&y, &join], vec![]);
        let y = net.linear(&y, SIZE, SIZE);
        x = net.step("Add", &[&x, &y], vec![]);
        let y = net.norm(&x, SIZE);
        let y = net.linear(&y, SIZE, 4 * SIZE);
        // GELU, spelled out the way exporters write it.
        let g = net.step("Div", &[&y, &root], vec![]);
        let g = net.step("Erf", &[&g], vec![]);
        let g = net.step("Add", &[&g, &one], vec![]);
        let y = net.step("Mul", &[&y, &g], vec![]);
        let y = net.step("Mul", &[&y, &half], vec![]);
        let y = net.linear(&y, 4 * SIZE, SIZE);
        x = net.step("Add", &[&x, &y], vec![]);
    }
    let x = net.norm(&x, SIZE);
    let average = vec![attribute("axes", &[1]), int("keepdims", 0)];
    (net.step("ReduceMean", &[&x], average), SIZE)
}

/// ResNet-34 with its normalization already folded into the weights.
fn conv(net: &mut Net) -> (String, i64) {
    let x = net.conv("picture", 3, 64, 7, 2);
    let x = net.step("Relu", &[&x], vec![]);
    let pool = vec![
        attribute("kernel_shape", &[3, 3]),
        attribute("strides", &[2, 2]),
        attribute("pads", &[1, 1, 1, 1]),
    ];
    let mut x = net.step("MaxPool", &[&x], pool);
    let mut size = 64;
    for (to, blocks) in [(64, 3), (128, 4), (256, 6), (512, 3)] {
        for _ in 0..blocks {
            let stride = if size == to { 1 } else { 2 };
            let y = net.conv(&x, size, to, 3, stride);
            let y = net.step("Relu", &[&y], vec![]);
            let y = net.conv(&y, to, to, 3, 1);
            if size != to {
                x = net.conv(&x, size, to, 1, stride);
            }
            x = net.step("Add", &[&x, &y], vec![]);
            // Halved so random weights don't grow without end.
            let half = net.number(0.5);
            x = net.step("Mul", &[&x, &half], vec![]);
            x = net.step("Relu", &[&x], vec![]);
            size = to;
        }
    }
    let average = vec![attribute("axes", &[2, 3]), int("keepdims", 0)];
    (net.step("ReduceMean", &[&x], average), size)
}

fn network(kind: &str, width: i64, height: i64) -> (Vec<u8>, usize) {
    let mut net = Net {
        model: Fixture::new(&[1, 3, height, width]),
        names: 0,
        parameters: 0,
        seed: 0x9E37_79B9_7F4A_7C15,
    };
    let (x, size) = match kind {
        "vit" => vit(&mut net, width, height),
        "conv" => conv(&mut net),
        _ => usage(),
    };
    // Position and its certainty, a heading, and four screens.
    let head = net.linear(&x, size, 9);
    let model = net
        .model
        .step("Identity", &[&head], "answers", vec![])
        .output("answers", &[1, 9]);
    let description = serde_json::json!({
        "format": "blockwork.model.v1",
        "about": "Random weights for timing",
        "input": {"width": width, "height": height,
            "mean": [0.485, 0.456, 0.406], "std": [0.229, 0.224, 0.225]},
        "outputs": [
            {"name": "position", "kind": "number", "tensor": "answers", "start": 0,
             "parts": ["x", "y"], "unit": "m", "certainty": {"tensor": "answers", "start": 2}},
            {"name": "heading", "kind": "angle", "tensor": "answers", "start": 3},
            {"name": "screen", "kind": "class", "tensor": "answers", "start": 5,
             "labels": ["a", "b", "c", "d"]},
        ],
    });
    let model = model.metadata("blockwork.model", &description.to_string());
    (model.bytes(), net.parameters)
}

fn usage() -> ! {
    eprintln!("usage: model_benchmark <vit|conv> <width> <height> <cpu|gpu> [seconds] [threads]");
    std::process::exit(2);
}

/// A line of /proc/self/status in MB, on Linux.
fn memory(line: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let row = status.lines().find(|l| l.starts_with(line))?;
    Some(row.split_whitespace().nth(1)?.parse::<u64>().ok()? / 1024)
}

/// This process's video memory in MB, from nvidia-smi.
fn video_memory() -> Option<u64> {
    let out = std::process::Command::new("nvidia-smi")
        .args([
            "--query-compute-apps=pid,used_memory",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    let me = std::process::id().to_string();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|line| {
            let (pid, used) = line.split_once(',')?;
            (pid.trim() == me).then(|| used.trim().parse().ok())?
        })
}

fn report(what: &str, mut times: Vec<f64>) {
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share).round() as usize];
    println!(
        "{what}: median {:.2} ms, 95th percentile {:.2} ms, slowest {:.2} ms ({} runs)",
        at(0.5),
        at(0.95),
        at(1.0),
        times.len()
    );
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [kind, width, height, device, rest @ ..] = args.as_slice() else {
        usage()
    };
    let (Ok(width), Ok(height)) = (width.parse::<i64>(), height.parse::<i64>()) else {
        usage()
    };
    let device = match device.as_str() {
        "cpu" => Device::Cpu,
        "gpu" => Device::Gpu,
        _ => usage(),
    };
    let budget = rest.first().and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let threads = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    if threads > 1 {
        set_default_executor(Executor::multithread(threads));
    }

    let (bytes, parameters) = network(kind, width, height);
    println!(
        "{kind} at {width} by {height}: {:.1} million parameters, {} MB file, {device:?}, \
         {threads} CPU thread(s)",
        parameters as f64 / 1e6,
        bytes.len() / 1_000_000
    );
    let path = std::env::temp_dir().join(format!("bw-benchmark-{}.onnx", std::process::id()));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let before = memory("VmRSS:");
    let started = Instant::now();
    let model = AnswerModel::open(&path, device);
    let load = started.elapsed();
    let _ = std::fs::remove_file(&path);
    let model = model?.ok_or("the benchmark model lost its description")?;
    println!("load, including the first run: {:.2} s", load.as_secs_f64());

    let mut image = Image::new(1280, 720);
    for (i, byte) in image.rgba.iter_mut().enumerate() {
        *byte = (i * 31 % 251) as u8;
    }
    let deadline = Instant::now() + Duration::from_secs(3600);
    for _ in 0..3 {
        model.look(&image, deadline)?;
    }
    // The same on every device, up to rounding.
    if let Some(answers) = model.look(&image, deadline)?.answers {
        println!("answers: {}", serde_json::Value::Object(answers));
    }
    let started = Instant::now();
    let (mut whole, mut picture) = (Vec::new(), Vec::new());
    while whole.len() < MOST_RUNS && started.elapsed().as_secs_f64() < budget {
        let at = Instant::now();
        std::hint::black_box(model.description().input.prepare(&image)?);
        picture.push(at.elapsed().as_secs_f64() * 1000.0);
        let at = Instant::now();
        std::hint::black_box(model.look(&image, deadline)?);
        whole.push(at.elapsed().as_secs_f64() * 1000.0);
    }
    report("picture to answers", whole);
    report("of which preparing the picture", picture);
    let mb = |value: Option<u64>| value.map_or("unknown".into(), |v| format!("{v} MB"));
    println!(
        "memory: {} before loading, {} now, {} at most; video memory {}",
        mb(before),
        mb(memory("VmRSS:")),
        mb(memory("VmHWM:")),
        if device == Device::Gpu {
            mb(video_memory())
        } else {
            "unused".into()
        }
    );
    Ok(())
}
