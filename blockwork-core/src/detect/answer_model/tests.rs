use super::*;
use crate::detect::bounded::{ObservationWorker, ObserveError};
use crate::detect::tests::{FakeCapture, query};
use crate::screen::Shot;
use blockstitch_core::value::StructuredValue;
use fixture::{Fixture, finds_bright_spot, floats, ints};
use serde_json::{Value, json};
use std::time::Duration;

pub(in crate::detect) mod fixture;

/// A model file that is removed again.
struct File(PathBuf);

impl File {
    fn new(bytes: &[u8]) -> File {
        let name = format!("bw-answers-{}.onnx", uuid::Uuid::new_v4());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, bytes).unwrap();
        File(path)
    }

    fn open(&self) -> Result<Option<AnswerModel>, String> {
        // The CPU, so the tests don't need or disturb a GPU.
        AnswerModel::open(&self.0, Device::Cpu)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn load(fixture: &Fixture) -> Result<AnswerModel, String> {
    let bytes = fixture.bytes();
    assert!(bytes.len() < 4096, "keep fixtures tiny: {}", bytes.len());
    File::new(&bytes).open().map(|model| model.unwrap())
}

fn refused(fixture: &Fixture, why: &str) {
    let error = load(fixture).err().expect("the model should be refused");
    assert!(error.contains(why), "{error}");
    assert!(error.contains(": "), "no fix in: {error}");
}

fn answers(fixture: &Fixture) -> Value {
    Value::Object(load(fixture).unwrap().run(&Image::new(8, 8)).unwrap())
}

fn near(value: &Value, wanted: f64) {
    let value = value.as_f64().unwrap_or_else(|| panic!("{value}"));
    assert!((value - wanted).abs() < 1e-4, "{value} isn't {wanted}");
}

const PICTURE: [i64; 4] = [1, 3, 8, 8];

fn empty() -> Fixture {
    Fixture::new(&PICTURE)
}

#[test]
fn every_kind_of_answer_reads_from_a_model() {
    let model = empty()
        .constant("speed", &[1, 1], &[4.5])
        .constant("pose", &[1, 5], &[1.5, -2.0, -1.0, 0.0, 2.0])
        .constant("screen", &[1, 3], &[0.0, 5.0, 0.0])
        .constant("open", &[1, 1], &[-3.0])
        .constant("heat", &[1, 1, 2, 3], &[0.1, 0.9, 0.2, 0.0, 0.0, 0.7])
        .described(json!([
            {"name": "speed", "kind": "number", "unit": "m/s"},
            {"name": "position", "kind": "number", "tensor": "pose", "start": 0,
             "parts": ["x", "y"], "unit": "m", "certainty": {"tensor": "pose", "start": 4}},
            {"name": "heading", "kind": "angle", "tensor": "pose", "start": 2},
            {"name": "screen", "kind": "class", "labels": ["menu", "playing", "paused"]},
            {"name": "door open", "kind": "yes_no", "tensor": "open"},
            {"name": "marks", "kind": "heatmap", "tensor": "heat", "values": "scores",
             "columns": [10, 20, 30], "rows": [1, 2], "peaks": 3, "near": 5},
        ]));
    let answers = answers(&model);
    assert_eq!(
        answers["speed"],
        json!({"status": "ready", "value": 4.5, "unit": "m/s"})
    );
    assert_eq!(answers["position"]["x"], json!(1.5));
    assert_eq!(answers["position"]["y"], json!(-2.0));
    near(&answers["position"]["certainty"], 0.880797);
    // Sine -1 and cosine 0 point at 270 degrees.
    near(&answers["heading"]["value"], 270.0);
    assert_eq!(answers["screen"]["value"], "playing");
    near(&answers["screen"]["certainty"], 0.986704);
    near(&answers["screen"]["probabilities"]["menu"], 0.006648);
    assert_eq!(answers["door open"]["value"], json!(false));
    near(&answers["door open"]["probability"], 0.047426);
    near(&answers["door open"]["certainty"], 0.952574);
    let marks = &answers["marks"];
    assert_eq!((&marks["x"], &marks["y"]), (&json!(20.0), &json!(1.0)));
    let places: Vec<_> = marks["peaks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()))
        .collect();
    // The third best, 0.2, is under the default certainty.
    assert_eq!(places, [(20.0, 1.0), (30.0, 2.0)]);
}

#[test]
fn an_unsure_answer_says_so_and_gives_no_value() {
    let model = empty()
        .constant("pose", &[1, 3], &[1.5, -2.0, 0.4])
        .constant("still", &[1, 2], &[0.0, 0.0])
        .constant("screen", &[1, 2], &[0.55, 0.45])
        .constant("open", &[1, 1], &[0.6])
        .constant("heat", &[1, 4], &[0.0, 0.0, 0.0, 0.0])
        .constant("blank", &[1, 4], &[0.0, 0.0, 0.0, 0.0])
        .described(json!([
            {"name": "position", "kind": "number", "tensor": "pose", "start": 0, "parts": ["x", "y"],
             "certainty": {"tensor": "pose", "start": 2, "values": "probabilities"}},
            {"name": "heading", "kind": "angle", "tensor": "still"},
            {"name": "screen", "kind": "class", "labels": ["menu", "playing"],
             "values": "probabilities", "min_certainty": 0.8},
            {"name": "open", "kind": "yes_no", "values": "probabilities", "min_certainty": 0.9},
            {"name": "place", "kind": "heatmap", "tensor": "heat",
             "points": [[0, 0], [1, 0], [2, 0], [3, 0]]},
            {"name": "marks", "kind": "heatmap", "tensor": "blank", "values": "scores",
             "points": [[0, 0], [1, 0], [2, 0], [3, 0]], "min_certainty": 0},
        ]));
    let answers = answers(&model);
    for (name, value) in answers.as_object().unwrap() {
        assert_eq!(value["status"], "notSure", "{name}");
        for field in ["value", "x", "y"] {
            assert!(value.get(field).is_none(), "{name} made up {field}");
        }
    }
    near(&answers["position"]["certainty"], 0.4);
    near(&answers["screen"]["certainty"], 0.55);
    near(&answers["place"]["certainty"], 0.25);
    assert_eq!(answers["place"]["peaks"], json!([]));
}

/// A map 40 m wide: the model sees a bright spot, and the description says
/// where each place on its 4 by 4 output is.
pub(in crate::detect) fn known_map() -> Fixture {
    finds_bright_spot().described(json!([{
        "name": "position", "kind": "heatmap", "tensor": "map", "unit": "m",
        "columns": [-15, -5, 5, 15], "rows": [115, 105, 95, 85], "min_certainty": 0.6,
    }]))
}

pub(in crate::detect) fn badly_described() -> Fixture {
    finds_bright_spot().metadata("blockwork.model", "{}")
}

fn spot(x: u32, y: u32) -> Image {
    let mut image = Image::new(64, 64);
    for (i, pixel) in image.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (px, py) = (i as u32 % 64 / 16, i as u32 / 64 / 16);
        if (px, py) == (x, y) {
            *pixel = [255; 4];
        }
    }
    image
}

#[test]
fn a_position_on_a_known_map_comes_from_the_picture() {
    let model = load(&known_map()).unwrap();
    for (x, y, east, north) in [(0, 0, -15.0, 115.0), (3, 1, 15.0, 105.0), (2, 3, 5.0, 85.0)] {
        let answers = model.run(&spot(x, y)).unwrap();
        let position = &answers["position"];
        assert_eq!(position["status"], "ready");
        assert_eq!(
            (&position["x"], &position["y"]),
            (&json!(east), &json!(north))
        );
        assert_eq!(position["unit"], "m");
        assert!(position["certainty"].as_f64().unwrap() > 0.99);
    }
    // Nothing to see: every place is as likely, so there is no position.
    let answers = model.run(&Image::new(64, 64)).unwrap();
    assert_eq!(answers["position"]["status"], "notSure");
    near(&answers["position"]["certainty"], 1.0 / 16.0);
}

fn worker(image: Image, model: AnswerModel) -> ObservationWorker {
    let capture = FakeCapture(Shot {
        image,
        origin: (0.0, 0.0),
        scale: 1.0,
        captured: Instant::now(),
    });
    ObservationWorker::start(query("", 0.0), capture, move || Ok(Box::new(model))).unwrap()
}

#[test]
fn an_observation_carries_the_answers_with_the_picture_time_and_age() {
    let mut worker = worker(spot(3, 1), load(&known_map()).unwrap());
    let seen = worker
        .observe(
            Instant::now() + Duration::from_secs(5),
            Duration::from_secs(5),
            || false,
        )
        .unwrap();
    let StructuredValue::Record(record) = seen.record() else {
        panic!("expected a record");
    };
    assert_eq!(record["status"], "ready");
    assert_eq!(record["answers"]["position"]["x"], json!(15.0));
    assert_eq!(record["detections"], json!([]));
    let age = record["frameAgeMs"].as_f64().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        * 1000.0;
    let taken = record["capturedAtMs"].as_f64().unwrap();
    assert!((0.0..5000.0).contains(&age));
    assert!((now - taken - age).abs() < 500.0, "{now} {taken} {age}");
}

#[test]
fn a_model_that_gives_nan_or_infinity_fails_the_observation() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let model = empty()
            .constant("speed", &[1, 1], &[bad])
            .described(json!([{"name": "speed", "kind": "number"}]));
        let mut worker = worker(Image::new(8, 8), load(&model).unwrap());
        let error = worker
            .observe(
                Instant::now() + Duration::from_secs(5),
                Duration::from_secs(5),
                || false,
            )
            .unwrap_err();
        let ObserveError::Provider(reason) = error else {
            panic!("{error:?}");
        };
        assert!(reason.contains("finite number"), "{reason}");
    }
}

#[test]
fn values_that_are_not_probabilities_are_refused() {
    let class = |data: &[f32]| {
        empty().constant("screen", &[1, 2], data).described(json!([
            {"name": "screen", "kind": "class", "labels": ["a", "b"], "values": "probabilities"}
        ]))
    };
    for (data, why) in [([3.0, -2.0], "logits"), ([0.9, 0.9], "add up to")] {
        let model = load(&class(&data)).unwrap();
        let error = model.run(&Image::new(8, 8)).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
}

#[test]
fn outputs_that_do_not_match_the_description_are_refused_at_load() {
    let two = json!([{"name": "at", "kind": "number", "parts": ["x", "y"]}]);
    refused(
        &empty()
            .constant("at", &[1, 3], &[0.0; 3])
            .described(two.clone()),
        "needs 2 values",
    );
    refused(
        &empty()
            .constant("other", &[1, 2], &[0.0; 2])
            .described(two.clone()),
        "doesn't have",
    );
    refused(
        &empty().constant("at", &[1, 2], &[0.0; 2]).described(json!([
            {"name": "at", "kind": "number", "start": 1, "parts": ["x", "y"]}
        ])),
        "needs 2 values",
    );
    // Rows and columns swapped.
    refused(
        &empty()
            .constant("map", &[1, 2, 3], &[0.0; 6])
            .described(json!([
                {"name": "map", "kind": "heatmap", "columns": [0, 1], "rows": [0, 1, 2]}
            ])),
        "in the model's order",
    );
    // Whole numbers instead of decimals.
    let mut whole = empty()
        .weight(ints("n", &[1, 2]))
        .step("Identity", &["n"], "at", vec![]);
    whole = whole.output("at", &[2]);
    whole.graph().output[0].r#type = None;
    refused(&whole.described(two), "doesn't have");
}

#[test]
fn an_input_that_does_not_match_the_description_is_refused() {
    let one = json!([{"name": "speed", "kind": "number"}]);
    for shape in [&[1, 3, 8, 16][..], &[1, 1, 8, 8], &[2, 3, 8, 8], &[3, 8, 8]] {
        refused(
            &Fixture::new(shape)
                .constant("speed", &[1, 1], &[1.0])
                .described(one.clone()),
            "input doesn't have the shape",
        );
    }
    // A size the model leaves open takes the description's.
    let open = Fixture::new(&[-1, 3, -1, -1])
        .constant("speed", &[1, 1], &[1.0])
        .described(one.clone());
    assert_eq!(answers(&open)["speed"]["value"], json!(1.0));
    let mut whole = empty()
        .constant("speed", &[1, 1], &[1.0])
        .described(one.clone());
    let Some(pb::type_proto::Value::TensorType(tensor)) =
        &mut whole.graph().input[0].r#type.as_mut().unwrap().value
    else {
        panic!("expected a tensor");
    };
    tensor.elem_type = pb::tensor_proto::DataType::Uint8 as i32;
    refused(&whole, "isn't float32");
    let mut two = empty().constant("speed", &[1, 1], &[1.0]).described(one);
    let second = two.graph().input[0].clone();
    two.graph().input.push(pb::ValueInfoProto {
        name: "second".into(),
        ..second
    });
    refused(&two, "exactly one picture");
}

#[test]
fn hostile_model_files_are_refused_without_a_panic() {
    let speed = || {
        empty()
            .constant("speed", &[1, 1], &[1.0])
            .described(json!([{"name": "speed", "kind": "number"}]))
    };
    // Weights that point at another file.
    let mut outside = speed();
    let weight = &mut outside.graph().initializer[0];
    weight.float_data.clear();
    weight.data_location = Some(pb::tensor_proto::DataLocation::External as i32);
    weight.external_data = vec![pb::StringStringEntryProto {
        key: "location".into(),
        value: "../../etc/passwd".into(),
    }];
    refused(&outside, "another file");
    // A weight much larger than its data.
    let mut huge = speed();
    huge.graph().initializer[0].dims = vec![1 << 40, 1 << 20];
    refused(&huge, "can't run it");
    // Steps that ask for terabytes, and for 4 GB this computer could give.
    for size in [[1 << 21, 1 << 20], [1 << 15, 1 << 15]] {
        let wide = || {
            empty()
                .weight(floats("one", &[1], &[1.0]))
                .weight(ints("size", &size))
        };
        for wide in [
            wide().step("Expand", &["one", "size"], "wide", vec![]),
            wide().step("ConstantOfShape", &["size"], "wide", vec![]),
        ] {
            let memory = wide
                .step("ReduceMax", &["wide"], "speed", vec![])
                .output("speed", &[1, 1])
                .described(json!([{"name": "speed", "kind": "number"}]));
            refused(&memory, "512 MB");
        }
    }
    // Constant steps that only add up to too much.
    let mut many = empty().weight(ints("size", &[1 << 14, 1 << 12]));
    let names = ["a", "b", "c", "d"];
    for name in names {
        many = many.step("ConstantOfShape", &["size"], name, vec![]);
    }
    let read = |fixture: Fixture| {
        fixture
            .output("speed", &[1, 1])
            .described(json!([{"name": "speed", "kind": "number"}]))
    };
    refused(
        &read(many.step("Max", &names, "most", vec![]).step(
            "ReduceMax",
            &["most"],
            "speed",
            vec![],
        )),
        "512 MB",
    );
    // A huge step nothing reads is dropped, not run.
    let unused = speed().weight(ints("size", &[1 << 15, 1 << 15])).step(
        "ConstantOfShape",
        &["size"],
        "unused",
        vec![],
    );
    let started = Instant::now();
    assert_eq!(answers(&unused)["speed"]["value"], json!(1.0));
    assert!(started.elapsed() < Duration::from_secs(1));
    for op in ["Loop", "Scan", "If"] {
        let looping = speed().step(op, &["speed data"], "again", vec![]);
        refused(&looping, "run forever");
    }
    refused(
        &speed()
            .step("NoSuchStep", &["picture"], "x", vec![])
            .output("x", &[1]),
        ": ",
    );
    // An output nothing makes: tract panics on this one.
    refused(&speed().output("ghost", &[1]), "broken");
    let mut twice = speed();
    let again = twice.proto.metadata_props[0].clone();
    twice.proto.metadata_props.push(again);
    refused(&twice, "two descriptions");
}

#[test]
fn cut_off_and_scrambled_files_never_panic() {
    let bytes = known_map().bytes();
    for end in (0..bytes.len()).step_by(37) {
        let _ = File::new(&bytes[..end]).open();
    }
    for at in (0..bytes.len()).step_by(29) {
        let mut changed = bytes.clone();
        changed[at] ^= 0x55;
        let _ = File::new(&changed).open();
    }
}

#[test]
fn box_models_and_answer_models_stay_apart() {
    // No description: left to the box detector.
    let plain = File::new(&empty().constant("speed", &[1, 1], &[1.0]).bytes());
    assert!(plain.open().unwrap().is_none());
    assert_eq!(describe(&plain.0), Ok(None));
    // Not a model at all: also left to it, for its error.
    assert!(File::new(b"not a model").open().unwrap().is_none());
    // And a described model isn't read as boxes.
    let file = File::new(&known_map().bytes());
    let error = crate::detect::onnx::OnnxDetector::load(&file.0)
        .err()
        .unwrap();
    assert!(error.contains("Observe window"), "{error}");
    let model = file.open().unwrap().unwrap();
    assert!(
        model
            .detect(&Image::new(8, 8))
            .unwrap_err()
            .contains("Observe window")
    );
    assert_eq!(
        describe(&file.0).unwrap().unwrap().summary(),
        "Reports position"
    );
}
