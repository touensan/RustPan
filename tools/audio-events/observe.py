"""On-demand YAMNet observations for a bounded, already decoded audio sample."""
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import wave

os.environ["OPENBLAS_NUM_THREADS"] = "1"
RUNTIME = Path(__file__).resolve().parent
sys.path.insert(0, str(RUNTIME))
import numpy as np

MODEL = "b8cc7ebd9edf3c16fcd79230e4c105316e8872c51ce447348176f75d6d35d570"
LABELS = "8e1267a120c1932b7273c0d0e0c5529edbb9a35512b437b1c8982baa59047051"


def checked(path, expected):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError("model checksum mismatch")
    return data


def observe(path):
    root = RUNTIME
    from tflite_runtime.interpreter import Interpreter

    with path.open("rb") as f:
        payload = f.read(2 * 1024 * 1024 + 1)
    if len(payload) > 2 * 1024 * 1024:
        raise ValueError("sample too large")
    with wave.open(io.BytesIO(payload)) as source:
        frames = source.getnframes()
        if (source.getnchannels(), source.getsampwidth(), source.getframerate()) != (1, 2, 16000) or not 0 < frames <= 31 * 16000:
            raise ValueError("invalid PCM format")
        pcm = np.frombuffer(source.readframes(frames), dtype="<i2")
    if pcm.size != frames:
        raise ValueError("incomplete PCM")
    labels = checked(root / "labels.txt", LABELS).decode().splitlines()
    interpreter = Interpreter(model_content=checked(root / "yamnet.tflite", MODEL), num_threads=1)
    interpreter.allocate_tensors()
    source = interpreter.get_input_details()[0]
    target = interpreter.get_output_details()[0]
    width = int(np.prod(source["shape"]))
    if not 15000 <= width <= 16500 or source["dtype"] != np.float32:
        raise ValueError("unexpected input tensor")
    scale, zero = target["quantization"]
    windows = []
    for start in range(0, frames, 160000):
        clip = pcm[start:start + 160000]
        predictions = []
        # Cover the tail with a full real frame where possible. Only sub-frame
        # clips require zero padding, and their reported duration stays exact.
        last = max(0, len(clip) - width)
        offsets = list(range(0, last, width // 2)) + [last]
        for pos in offsets:
            frame = np.zeros(width, np.float32)
            samples = clip[pos:pos + width]
            frame[:len(samples)] = samples.astype(np.float32) / 32768.0
            interpreter.set_tensor(source["index"], frame.reshape(source["shape"]))
            interpreter.invoke()
            scores = interpreter.get_tensor(target["index"]).flatten()
            if scale:
                scores = (scores.astype(np.float32) - zero) * scale
            if len(scores) != len(labels) or not np.isfinite(scores).all():
                raise ValueError("unexpected output tensor")
            predictions.append(scores)
        scores = np.stack(predictions)
        mean, peak = scores.mean(axis=0), scores.max(axis=0)
        # Require separated frames for a sustained detection. A nearly identical
        # tail frame, possibly only one sample apart, cannot confirm itself.
        sustained = np.zeros_like(mean)
        sustained_pos = np.zeros(len(labels), dtype=int)
        for j, pos in enumerate(offsets):
            k = j - 1
            while k >= 0 and pos - offsets[k] < width // 2:
                k -= 1
            if k >= 0:
                common = np.minimum(scores[k], scores[j])
                sustained_pos = np.where(common > sustained, offsets[k], sustained_pos)
                sustained = np.maximum(common, sustained)
        indices = sorted(set(mean.argsort()[-12:]) | set(peak.argsort()[-8:]) | set(sustained.argsort()[-6:]) | {0})
        windows.append({"startSeconds": start / 16000, "durationSeconds": len(clip) / 16000,
                        "events": [{"label": labels[i], "mean": round(float(mean[i]), 4),
                                    "peak": round(float(peak[i]), 4), "sustained": round(float(sustained[i]), 4),
                                    "at": round(float(sustained_pos[i]) / 16000, 3)} for i in indices]})
    return {"modelSha256": MODEL, "sourceSha256": hashlib.sha256(payload).hexdigest(), "windows": windows}


if __name__ == "__main__":
    print(json.dumps(observe(Path(sys.argv[1])), separators=(",", ":")))
