# Models that answer questions

Object detectors find boxes. Other models look at the whole picture and answer
something about it: where you are, which way you face, which screen is showing,
whether a door is open. **Observe window** runs those too, when the ONNX file
carries a short description of what it takes and what it gives.

Models without a description are read as YOLO object detectors, as before.

## Use one in a macro

1. In an **Observe window** block, click the model button and choose
   **Add a .onnx file**. Blockwork checks the description and copies the file
   into its models folder.
2. Pick the window, and the region if the model was trained on part of it.
3. Read the record. The block works on its own and inside **Run within**.

The label and the percentage in the block only apply to object detectors. An
answer's own `min_certainty` decides when it counts.

The record has the usual fields (`status`, `frameAgeMs`, `window` and so on)
and two more:

- `capturedAtMs`: when the picture was taken, in milliseconds since 1970.
  `frameAgeMs` is how old it was when the record was made.
- `answers`: a record with one entry for each named answer.

```json
{
  "status": "ready",
  "frameAgeMs": 21.4,
  "capturedAtMs": 1798146791000,
  "detections": [],
  "answers": {
    "position": {"status": "ready", "x": -15, "y": 115, "unit": "m", "certainty": 0.93,
                 "peaks": [{"x": -15, "y": 115, "certainty": 0.93}]},
    "screen": {"status": "notSure", "certainty": 0.41,
               "probabilities": {"menu": 0.41, "playing": 0.35, "paused": 0.24}}
  }
}
```

To read `x`, nest three **field of record** reporters: field `x` of field
`position` of field `answers` of the observation variable. Check that the
observation's `status` and the answer's `status` are both `ready` first. An
unsure answer has no value field at all, so reading one is an error instead of
a made-up number.

## The description

The description is JSON text in the ONNX file's metadata, under the key
`blockwork.model`. It is part of the file, so it can't get lost when the model
is copied, and no other file is read.

```json
{
  "format": "blockwork.model.v1",
  "about": "Where you are on the test map",
  "input": {
    "width": 224, "height": 224,
    "mean": [0.485, 0.456, 0.406], "std": [0.229, 0.224, 0.225]
  },
  "outputs": [
    {"name": "position", "kind": "heatmap", "tensor": "map_logits", "unit": "m",
     "columns": [-15, -5, 5, 15], "rows": [115, 105, 95, 85],
     "near": 10, "min_certainty": 0.6},
    {"name": "heading", "kind": "angle", "tensor": "pose", "start": 0,
     "certainty": {"tensor": "pose", "start": 2}},
    {"name": "screen", "kind": "class", "tensor": "screen_logits",
     "labels": ["menu", "playing", "paused"], "min_certainty": 0.8},
    {"name": "door open", "kind": "yes_no", "tensor": "door_logit"}
  ]
}
```

Add it to a model with Python:

```python
import json, onnx

model = onnx.load("model.onnx")
onnx.helper.set_model_props(model, {"blockwork.model": json.dumps(description)})
onnx.save(model, "model.onnx")
```

`set_model_props` replaces any metadata already there. After changing a model you
already added, add it again so Blockwork loads the new file.

### Input

The model takes one float32 picture shaped `[1, colors, height, width]`.

| Field | Meaning |
| --- | --- |
| `width`, `height` | 1 to 2048 pixels each. They must match the model, unless it leaves them open. |
| `colors` | `rgb` (the default), `bgr` or `gray`. |
| `fit` | `stretch` (the default) fills the input. `pad` keeps the picture's shape and centers it on black. |
| `mean`, `std` | One number per color. The model gets `(color / 255 - mean) / std`. Without them, colors run from 0 to 1. |

Each input pixel is the average of the screen pixels it covers. Shrink training
pictures the same way (OpenCV's `INTER_AREA`, for example).

### Outputs

List 1 to 32 answers. Every answer has:

| Field | Meaning |
| --- | --- |
| `name` | What the macro calls it. Up to 64 characters. |
| `kind` | One of the kinds below. |
| `tensor` | The model output to read. The answer's name if left out. |
| `start` | The first value to read, counting from 0, when one output holds several answers. Without it the output must hold exactly the values the answer needs. |
| `min_certainty` | 0 to 1. Below it the answer is `notSure`. The default is 0.5. |

The kinds:

| Kind | Reads | Gives |
| --- | --- | --- |
| `number` | One number, or with `parts` (up to 16 names) a short vector | `value`, or one field for each part. Set `unit` to pass a unit along. |
| `angle` | A sine and a cosine | `value`, 0 to 360 degrees |
| `class` | One number for each of `labels` (2 to 1024) | `value` (the label) and `probabilities` |
| `yes_no` | One number | `value` (true or false) and `probability` (of yes) |
| `heatmap` | One number for each place on a map | The best place's coordinates, and `peaks` with every place found, surest first |

`values` says what the raw numbers are: `logits` (the default) or
`probabilities`. A heatmap can also use `scores`, where every place is judged
on its own from 0 to 1.

How sure an answer is:

- For `class` it is the chosen label's probability, and for `yes_no` the
  probability of the answer given, so never below 0.5.
- For `number` and `angle` the model has to say, in one more value:
  `"certainty": {"tensor": "sure", "start": 0, "values": "logits"}`. Without
  it the answer has no `certainty` and is always `ready`.
- For `heatmap` it is the share of the whole map within `near` of the place,
  since a model often spreads one answer over neighbors. With `scores` it is
  the place's own score.

### Heatmaps

List where the places are: `columns` and `rows` for a grid (up to 512 each, in
the model's order, top row first), or `points` as `[x, y]` pairs (up to 4096).
`parts` renames `x` and `y`. For more than one place set `peaks` (up to 16) and
`near`, the distance within which two places count as one.

## What Blockwork refuses

A model file may come from someone else, so Blockwork checks it before it runs:

- The description is limited to 256 KB and unknown fields are errors.
- Output names, sizes and types must match when the model loads.
- Weights stored in another file, loops and branches are refused. So are files
  over 512 MB and steps that need over 512 MB each.
- A value that is NaN or infinite, or a probability outside 0 to 1, fails the
  observation with a `providerError` status.

These checks don't make a hostile model harmless: it still runs inside
Blockwork and can be slow or use a lot of memory. Only add models you trust.

## Speed

The first observation loads the model, so allow it a few seconds. On a GPU the
very first load also compiles kernels, about 30 seconds.

`model_benchmark` times a network of about 20 million random weights:

```bash
cargo run --release -p blockwork-core --example model_benchmark -- vit 224 224 gpu
cargo run --release -p blockwork-core --example model_benchmark -- vit 400 224 cpu
```
