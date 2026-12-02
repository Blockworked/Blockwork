# Detector trainer

Collect examples from one window, label them, export a dataset to train an
object detector on, and test a detector against examples it never saw. Open
it from the editor's Macro actions menu.

Projects stay on your computer. Nothing is uploaded.

## Capture and review

1. Create a project in an empty folder and enter its labels.
2. Set the Capture example and Capture negative shortcuts.
3. Pick the target window and arm capture. Each arm starts a new capture
   session. Disarming, or the window closing, ends it.
4. With the armed window in front, press a shortcut to queue a frame.
5. Review each frame: drag boxes over every object, then approve it, or
   discard it. Only approved examples are exported or tested.

Capture negative is for frames where the target is absent or only something
that looks like it is visible. Approve it without boxes.

## Splits

Each capture session goes into one split, so frames from one session never
appear in both training and testing. The first three sessions with approved
examples go to test, validation and training. Later sessions go wherever the
60/20/20 training/validation/test share is furthest behind. A session keeps
its split for good, and the trainer shows it next to each approved example.

Export needs approved examples in all three splits, so capture at least three
sessions.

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
