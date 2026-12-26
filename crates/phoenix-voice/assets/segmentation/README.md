# Segmentation assets

| File | Origin | SHA-256 |
| --- | --- | --- |
| `selfie_segmenter_landscape.onnx` | MediaPipe selfie segmentation (landscape), Apache-2.0, <https://huggingface.co/onnx-community/mediapipe_selfie_segmentation_landscape>, commit `2497d5be` | `7a0adcfdb1715d3b0ff0f61486d8a181c33f4a208343a5abfccbc6540e872d24` |
| `LICENSE-APACHE-2.0.txt` | Licence of the model | `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30` |
| `portrait.png` | `astronaut` sample of scikit-image, NASA photograph in the public domain, used by the tests | `88431cd9653ccd539741b555fb0a46b61558b301d4110412b5bc28b5e3ea6cb5` |

Model input: 1x3x144x256 RGB scaled by 1/255, no normalisation. Output: one foreground value per pixel, from 0 to 1.
