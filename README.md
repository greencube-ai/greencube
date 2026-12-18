# GreenCube

Run AI models on your PC. GreenCube checks your hardware, picks the right model and engine settings, and runs everything privately and offline after setup.

- Website: https://greencube.app
- Free hardware benchmarks (Local AI Index): https://greencube.app/local-ai-index
- Check what runs on your PC: https://greencube.app/what-you-get

## Why the code is public

When an app says your chats, files, and code stay on your computer, you should be able to check for yourself.

All of GreenCube's desktop source code is public here under our [Source-Available License](LICENSE.md) (similar to Aseprite). You can read every line, audit network calls, and compile it yourself for personal use.

### Official signed installer (€19.99 once)

Building Rust, Tauri, CMake, llama.cpp, Vulkan, and CUDA from source takes a big toolchain and a long compile. If you want everything ready in one click and want to support our small team, grab the official build at https://greencube.app:

- Microsoft-signed Windows installer (plus Linux AppImage and .deb)
- Automatic updates
- Pre-built CPU variants (AVX2, AVX-VNNI, AVX-512) plus Vulkan and downloadable CUDA packs
- Fast model downloads from our CDN
- 15-day full refund, no subscription

## What GreenCube does

- **Auto-fits your PC:** Reads your RAM, CPU, and GPU VRAM, then chooses the right model, context window, and engine flags automatically.
- **Any model:** Use the built-in open-source models (Gemma 4, Qwen, Inkling 2 Mini, and more) or load any local `.gguf` file on your PC, including folders from Ollama, LM Studio, or Jan.
- **Local coding server (`v0.1.55+`):** Built-in local OpenAI-compatible server and terminal so you can run OpenCode, Pi, or your own coding agent on your local model.
- **Chat, Voice, and files in one app:** Talk with on-device voice, read PDFs and documents, build flashcards, quizzes, Word docs, and PowerPoints, and search local files offline.

## Building from source (personal use)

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

## License and notices

- GreenCube app code: [GreenCube Source-Available License](LICENSE.md), Copyright © 2026 Edunexis SL.
- Third-party open-source software and model licenses (`llama.cpp`, Tauri, Symphonia, and open-weight models): see `licenses/NOTICE.txt`.

## Contributors

Built by the GreenCube team with early contributions from [@Energyboy-OwO](https://github.com/Energyboy-OwO) on the automodel and hardware benchmark foundation.
