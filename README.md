# GreenCube

Run AI models on your PC. GreenCube is a Windows app for local LLMs that adapts to your computer: it measures your hardware, suggests a model that fits and sets it up to run the best way it can. Pick another of the 24 built-in models, bring any GGUF file, or connect your coding agent through a local OpenAI-style server. Everything runs on your computer.

The engine underneath is [llama.cpp](https://github.com/ggml-org/llama.cpp).

**[greencube.app](https://greencube.app)** · **[Local AI Index](https://greencube.app/local-ai-index)** (free speed data from real PCs) · **[What runs on my PC?](https://greencube.app/what-you-get)**

## What it does

- **Fits your PC.** Reads your RAM, processor and graphics card, then picks the model, the context window and the engine settings. The context window is sized to the memory that is actually free once the model has loaded.
- **Measures before it decides.** Checks whether your graphics card or your processor runs the model faster and keeps the faster one. Loads the fastest CPU build your processor supports (AVX2, AVX-VNNI or AVX-512).
- **24 models, or your own.** Gemma 4, Qwen, gpt-oss, Inkling 2 Mini and more in one list, with the ones your PC can run on top. Or open any `.gguf` file, including the ones Ollama, LM Studio and Jan already downloaded. It asks before it replaces a model you picked.
- **An engine for your graphics card.** CUDA on NVIDIA cards where it helps (downloaded once), Vulkan on the others, and the processor always.
- **Big MoE models on smaller cards.** When a mixture-of-experts model does not fit on the card, its experts stay in RAM and the rest runs on the GPU.
- **Your coding agent on your own model.** The Code tab sets up OpenCode or Pi in a terminal in one click.
- **Chat with your files and your voice.** Ask about PDFs and documents, speak or drop in audio, and make flashcards, quizzes, Word documents and PowerPoints.

## Connect any app to your local model

Open the Code tab and choose **Bring your own**. Point any app that speaks the OpenAI API at:

```
Base URL:  http://127.0.0.1:8484/v1
Model:     greencube
API key:   greencube
```

Only apps on your computer can reach it, and requests from web pages are refused. If port 8484 is busy, GreenCube takes the next free one and shows it on screen.

## Free speed data: the Local AI Index

We test models on real PCs and graphics cards and publish the results for free: tokens per second, memory use, and which models fit. Browse it at [greencube.app/local-ai-index](https://greencube.app/local-ai-index).

## Get GreenCube

- **Official installer, €19.99 once** from [greencube.app](https://greencube.app): signed Windows installer, automatic updates, ready-made CPU, Vulkan and CUDA engines, fast model downloads. 15-day full refund, no subscription.
- **Build it yourself, free for personal use**, from this repository (steps below).

Linux: the app builds on Ubuntu in our CI. Official Linux packages are coming.

## Why the code is public

When an app says your chats and files stay on your computer, you should be able to check. Read every line, audit every network call, and build it yourself. The [license](LICENSE.md) is source-available, similar to Aseprite: building it for yourself is fine; sharing builds or selling a copy is not.

## Build from source (personal use)

### Prerequisites
- Node.js 20+ and npm
- Rust 1.77.2+ (`rustup`)
- CMake, Ninja, and a C++ compiler (MSVC Build Tools on Windows, GCC/Clang on Linux)
- Optional GPU support: Vulkan SDK (`glslc` and `libvulkan-dev` on Linux) or CUDA 12 Toolkit

### Windows
```powershell
npm ci
# CPU dev build
npm run tauri dev
# Release build with Vulkan
npm run tauri build -- --features vulkan
```

For the full multi-CPU (AVX2/AVX-VNNI/AVX-512) and downloadable CUDA-pack layout used by official Windows installers, build the backend first (`cargo build --manifest-path src-tauri/Cargo.toml --release --features dynamic-backends`), run `npm run stage:engine`, then `npm run tauri build -- --features dynamic-backends --config src-tauri/tauri.engine.conf.json`.

### Linux (Ubuntu 22.04 / 24.04)
```bash
# Add the LunarG Vulkan SDK repo for glslc and spirv-headers, then install deps:
sudo apt-get update && sudo apt-get install -y \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev \
  libxdo-dev patchelf vulkan-sdk spirv-headers cmake ninja-build pkg-config \
  libssl-dev libclang-dev clang build-essential

npm ci
npx tauri build --features vulkan --bundles appimage,deb
```

## Contributing

Bug reports, speed numbers from your own hardware, and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md). Questions and ideas go in [Issues](https://github.com/greencube-ai/greencube/issues).

## License and notices

- GreenCube app code: [GreenCube Source-Available License](LICENSE.md), Copyright © 2026 Edunexis SL.
- Third-party open-source software and model licenses (`llama.cpp`, Tauri, Symphonia, and open-weight models): see `licenses/NOTICE.txt`.

## Contributors

Built by the GreenCube team with early contributions from [@Energyboy-OwO](https://github.com/Energyboy-OwO) on the automodel and hardware benchmark foundation.
