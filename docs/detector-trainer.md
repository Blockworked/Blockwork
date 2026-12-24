# Detector trainer

Collect examples from one window, label them, export a dataset to train an
object detector on, and test a detector against examples it never saw. Open
it from the editor's Macro actions menu.

Projects stay on your computer. Nothing is uploaded.

## Capture and review

1. Create a project in an empty folder and enter its labels.
2. Set the Capture example and Capture negative shortcuts.
3. Pick the target window. For small targets, use **Pick region** to draw
   around the area where they appear. Choose before taking your first capture,
   so all examples in the project use the same framing.
4. Start capturing. Each start opens a new capture session. Stopping, or
   the window closing, ends it.
5. With the armed window in front, press a shortcut to queue a frame.
6. Review each frame: drag boxes over every object, then approve it, or
   discard it. Only approved examples are exported or tested.

Capture negative is for frames where the target is absent or only something
that looks like it is visible. Approve it without boxes.

## Splits

Blockwork sorts approved examples by capture time. The newest tenth goes to
testing, the tenth before it goes to validation, and the rest goes to
training. You need at least three approved examples so each split gets one.

## Train in Blockwork

Choose **Train model** in the detector project. The first setup uses Python 3
and downloads PyTorch and Ultralytics into Blockwork's training environment.
The first run with each base model also downloads its weights.

The base model gives training a head start with pretrained YOLOv8 weights.
Nano trains and runs fastest. Small and Medium can be more accurate at the
cost of training and detection speed. One epoch is one pass through all the
training images. Start with 50 epochs and 320 px, and try a larger image size
if the detector misses small objects.

Blockwork exports the approved examples, tests the trained model on the
held-out split at a minimum detection score of 0.25, and installs the model
automatically. Pick it in the Observe window block. If you trained on a capture
region, picking the model fills in the same region on blocks whose region is
empty. You can review predictions on the test examples, test the model again,
or improve the project and train another.

## Export

Export dataset writes an Ultralytics YOLO dataset into an empty folder:

```
data.yaml
export.json             provenance: sessions, splits, capture times, scale
images/{train,val,test}/<example id>.png
labels/{train,val,test}/<example id>.txt
```

Each label line is `class center-x center-y width height`, normalized to the
image size, with classes in the project's label order. Negatives have an
empty label file. Exporting the same project twice gives the same files.

Train and convert to ONNX with Ultralytics, from the dataset folder:

```bash
pip install ultralytics onnx onnxslim
yolo detect train data=data.yaml model=yolov8n.pt imgsz=640 epochs=100
yolo detect val data=data.yaml model=runs/detect/train/weights/best.pt split=test
yolo export model=runs/detect/train/weights/best.pt format=onnx imgsz=640 simplify=True
```

The exported `best.onnx` keeps the class names Blockwork reads, and works with
the Observe window block. Use a smaller `imgsz` (such as 320) for faster
detection of large objects. YOLOv8 weights are AGPL-3.0, so a model trained
from them is too.

For a model that reports something other than boxes, such as a position, see
[model answers](model-answers.md).

## Replay and install

Replay test split runs a model over the approved examples in the test split
only, and compares what it finds with your boxes. Pick an installed model or
choose a `.onnx` file, and set the minimum score a detection needs.

- A hit is a detection with the right label overlapping a box by at least
  50% (intersection over union). Each box matches one detection, most
  confident first.
- A miss is a box no detection matched.
- A false detection is any other detection with one of the project's labels,
  including any on a negative. Labels outside the project are ignored.
- Latency is the model's time per frame, including resizing.

Select an example to see its hits in green, misses in yellow and false
detections in red. Replaying only reads the project and the model.

After a replay, you can install the model under a new name. Blockwork copies it
into its models folder, next to a `.json` file with its checksum, labels and
replay scores. The model appears in the Observe window block's model list.
