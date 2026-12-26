use std::path::PathBuf;
use crate::no_window::NoConsoleWindow;
use std::sync::OnceLock;

use sysinfo::System;

use crate::models::{self, ModelEntry};

const BYTES_PER_GIB: u64 = 1024 * 1024 * 1024;

#[cfg(windows)]
#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[cfg(windows)]
#[link(name = "Kernel32")]
unsafe extern "system" {
    fn GetSystemPowerStatus(system_power_status: *mut SystemPowerStatus) -> i32;
    fn GetPhysicallyInstalledSystemMemory(total_memory_in_kilobytes: *mut u64) -> i32;
}

/// The memory the machine was sold with, in bytes. What the system reports as its total leaves out what the firmware
/// set aside, mostly for a built-in graphics chip: a friend's 16 GB desktop read as 14 GB because its AMD chip keeps 2
/// GB, which fell under the 8-12 GB line and cost it Gemma E4B, the engine choice and the Bloom tier. The machine's
/// CLASS is what was installed; what an engine can actually use is still read from free memory wherever it is loaded.
#[cfg(windows)]
fn installed_memory_bytes() -> Option<u64> {
    let mut kilobytes = 0u64;
    // SAFETY: one out-parameter, owned here, written by the call.
    let ok = unsafe { GetPhysicallyInstalledSystemMemory(&mut kilobytes) };
    (ok != 0 && kilobytes > 0).then(|| kilobytes * 1024)
}

#[cfg(not(windows))]
fn installed_memory_bytes() -> Option<u64> {
    None
}

/// What the system reports as its total, in GB: installed memory minus what
/// the firmware set aside. For the startup report, beside the installed size.
pub fn usable_total_ram_gb() -> u64 {
    let mut sys = System::new();
    sys.refresh_memory();
    normalize_total_ram_gb(sys.total_memory())
}

/// The machine's size class in GB: installed memory where the system can say,
/// never less than what it reports as usable.
fn machine_ram_gb(reported_total_bytes: u64) -> u64 {
    normalize_total_ram_gb(installed_memory_bytes().unwrap_or(0).max(reported_total_bytes))
}

#[derive(Debug, Clone, Copy)]
pub struct HardwareInfo {
    pub total_ram_gb: u64,
    pub available_ram_gb: u64,
    pub gpu_vram_gb: u64,
    pub gpu_count: u64,
    pub cpu_threads: u64,
    pub has_battery: bool,
    pub is_laptop_likely: bool,
    pub on_battery_power: bool,
    pub selected_model: &'static ModelEntry,
}

impl HardwareInfo {
    pub fn model_path(&self) -> PathBuf {
        models::models_dir().join(self.selected_model.filename)
    }
}

pub fn select_model_for_ram(total_ram_gb: u64) -> &'static ModelEntry {
    models::recommended_model(total_ram_gb)
}

pub fn select_model_for_hardware(
    total_ram_gb: u64,
    gpu_vram_gb: u64,
    cpu_threads: u64,
    is_laptop_likely: bool,
    _on_battery_power: bool,
) -> &'static ModelEntry {
    let _ = (cpu_threads, is_laptop_likely);
    models::recommended_model_for_hw(total_ram_gb, effective_gpu_vram_gb(gpu_vram_gb))
}

pub fn select_coding_model_for_hardware(
    total_ram_gb: u64,
    gpu_vram_gb: u64,
) -> &'static ModelEntry {
    models::recommended_coding_model_for_hw(total_ram_gb, effective_gpu_vram_gb(gpu_vram_gb))
}

pub fn select_cpu_fast_moe_for_hardware(
    total_ram_gb: u64,
    gpu_vram_gb: u64,
    cpu_threads: u64,
) -> Option<&'static ModelEntry> {
    models::cpu_fast_moe_for_hw(total_ram_gb, effective_gpu_vram_gb(gpu_vram_gb), cpu_threads)
}

/// Plain machine-class bucket derived from RAM, effective VRAM (summed across
/// all discrete GPUs or Apple unified memory), and CPU threads so the choosing
/// ladder and onboarding scale smoothly from 8 GB laptops to 256 GB+ workstations.
pub fn machine_class(total_ram_gb: u64, gpu_vram_gb: u64, cpu_threads: u64) -> &'static str {
    let eff_vram = effective_gpu_vram_gb(gpu_vram_gb);
    if eff_vram >= 96 {
        "gpu_96gb_plus"
    } else if eff_vram >= 48 {
        "gpu_48gb_plus"
    } else if eff_vram >= 32 {
        "gpu_32gb"
    } else if eff_vram >= 20 {
        "gpu_24gb"
    } else if eff_vram >= 16 {
        "gpu_16gb"
    } else if eff_vram >= 12 {
        "gpu_12gb"
    } else if eff_vram >= 7 {
        "gpu_8gb"
    } else if eff_vram >= 5 {
        "gpu_6gb"
    } else if total_ram_gb >= 12 && cpu_threads >= 8 {
        "modern_cpu"
    } else {
        "light_laptop"
    }
}

fn effective_gpu_vram_gb(gpu_vram_gb: u64) -> u64 {
    if cfg!(feature = "vulkan") || cfg!(target_os = "macos") {
        // Reserve 1 GB for driver/WDDM overhead on smaller (< 12 GB) cards where
        // 1 GB is a big share of total VRAM. Cards with 12 GB+ already have
        // headroom baked into each catalog entry's `min_vram_gb`, so subtracting
        // 1 GB there falsely locked 16 GB and 20 GB cards out of their tiers.
        if gpu_vram_gb >= 12 {
            gpu_vram_gb
        } else {
            gpu_vram_gb.saturating_sub(1)
        }
    } else {
        0
    }
}

fn normalize_total_ram_gb(total_memory_bytes: u64) -> u64 {
    (total_memory_bytes + (BYTES_PER_GIB / 2)) / BYTES_PER_GIB
}

pub fn recommendation_reason(info: &HardwareInfo) -> String {
    let ram_only_model = models::recommended_model(info.total_ram_gb);
    let effective_gpu_vram = effective_gpu_vram_gb(info.gpu_vram_gb);
    let vram_boosted = effective_gpu_vram > 0 && info.selected_model.id != ram_only_model.id;

    // Macs get their own wording: "your GPU has N GB VRAM" is misleading on
    // Apple Silicon, where there is no separate pool to speak of.
    if cfg!(target_os = "macos") && cfg!(target_arch = "aarch64") {
        format!(
            "Apple unified memory detected ({} GB total). GreenCube will use Metal acceleration \
             and keeps enough memory free for macOS.",
            info.total_ram_gb
        )
    } else if cfg!(target_os = "macos") && info.gpu_vram_gb > 0 {
        format!(
            "Mac graphics memory detected ({} GB). GreenCube will try Metal acceleration and \
             fall back to CPU if the device cannot hold this model.",
            info.gpu_vram_gb
        )
    } else if vram_boosted {
        if info.gpu_count > 1 {
            format!(
                "Your {} graphics cards have {} GB total VRAM — enough to run {} across your GPUs, \
                 which is faster than what {} GB RAM alone would support.",
                info.gpu_count, info.gpu_vram_gb, info.selected_model.display_name, info.total_ram_gb
            )
        } else {
            format!(
                "Your GPU has {} GB VRAM — enough to run {} entirely on the GPU, which is faster \
                 than what {} GB RAM alone would support.",
                info.gpu_vram_gb, info.selected_model.display_name, info.total_ram_gb
            )
        }
    } else if info.gpu_vram_gb > 0 && !cfg!(feature = "vulkan") && !cfg!(target_os = "macos") {
        format!(
            "GPU detected with {} GB VRAM, but this build does not include GPU acceleration, \
             so the recommendation is based on {} GB system RAM.",
            info.gpu_vram_gb, info.total_ram_gb
        )
    } else if info.is_laptop_likely && info.cpu_threads <= 8 {
        "Thin laptop with ≤ 8 CPU threads detected — avoiding the heaviest model to prevent \
         thermal throttling during long inference."
            .to_string()
    } else if effective_gpu_vram > 0 {
        format!(
            "GPU detected with {} GB VRAM — not enough for a larger model, so the RAM-based \
             recommendation applies ({} GB RAM).",
            effective_gpu_vram, info.total_ram_gb
        )
    } else {
        format!(
            "No dedicated GPU detected. Model selected based on {} GB system RAM \
             ({} GB usable after OS overhead).",
            info.total_ram_gb,
            models::usable_ram_gb(info.total_ram_gb)
        )
    }
}

#[cfg(windows)]
fn detect_power_profile() -> (bool, bool) {
    let mut status = SystemPowerStatus {
        ac_line_status: 255,
        battery_flag: 255,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: u32::MAX,
        battery_full_life_time: u32::MAX,
    };

    let ok = unsafe { GetSystemPowerStatus(&mut status) } != 0;
    if !ok {
        return (false, false);
    }

    let has_battery = !matches!(status.battery_flag, 128 | 255);
    let on_battery_power = has_battery && status.ac_line_status == 0;
    (has_battery, on_battery_power)
}

#[cfg(target_os = "macos")]
fn detect_power_profile() -> (bool, bool) {
    let output = match std::process::Command::new("pmset")
        .args(["-g", "batt"])
        .output()
    {
        Ok(o) => o,
        Err(_) => return (false, false),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let has_battery = text.contains("InternalBattery");
    let on_battery = text.contains("'Battery Power'");
    (has_battery, on_battery)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn detect_power_profile() -> (bool, bool) {
    // Linux: check /sys/class/power_supply
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return (false, false);
    };
    let mut has_battery = false;
    let mut on_ac = false;
    for entry in entries.flatten() {
        let type_path = entry.path().join("type");
        let Ok(ptype) = std::fs::read_to_string(&type_path) else {
            continue;
        };
        if ptype.trim() == "Battery" {
            has_battery = true;
        }
        if ptype.trim() == "Mains" {
            let status_path = entry.path().join("online");
            if let Ok(val) = std::fs::read_to_string(&status_path) {
                on_ac = val.trim() == "1";
            }
        }
    }
    (has_battery, has_battery && !on_ac)
}

static GPU_VRAM_AND_COUNT: OnceLock<(u64, u64)> = OnceLock::new();

pub fn detect_gpu_vram_gb() -> u64 {
    GPU_VRAM_AND_COUNT.get_or_init(detect_gpu_vram_and_count_inner).0
}

pub fn detect_gpu_count() -> u64 {
    GPU_VRAM_AND_COUNT.get_or_init(detect_gpu_vram_and_count_inner).1
}

/// Minimum dedicated VRAM (1.5 GiB) for a discrete GPU, and minimum UMA pool
/// (16 GiB) for a standalone large-UMA integrated GPU (e.g. AMD Strix Halo
/// 64-96 GB) when no discrete GPU is present.
const DISCRETE_GPU_MIN_BYTES: u64 = 1_536 * 1024 * 1024;
const UNIFIED_IGPU_MIN_BYTES: u64 = 16 * BYTES_PER_GIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GpuAdapterInfo {
    vram_bytes: u64,
    is_integrated: bool,
}

/// Summarize physical GPU adapters into `(total_vram_gb, gpu_count)`:
/// - If any discrete GPU is present: ignore integrated GPUs (even Ryzen APUs
///   with 2-4 GB UMA carve-out) and sum only discrete cards within 2x of the
///   largest card (so RTX 4090 24 GB + old 6 GB display card stays 24 GB / 1 card,
///   while 2x RTX 3090 = 48 GB / 2 cards and 4x RTX 5090 = 128 GB / 4 cards).
/// - If NO discrete GPU is present: allow a single large-UMA integrated GPU
///   (>= 16 GiB carved out, e.g. Strix Halo 64-96 GB) while keeping standard
///   laptop iGPUs (128 MiB - 4 GB BIOS carve-out) at `(0, 0)` so laptops stay
///   on the CPU/iGPU tier.
fn summarize_gpu_adapters(adapters: &[GpuAdapterInfo]) -> (u64, u64) {
    let max_discrete = adapters
        .iter()
        .filter(|a| !a.is_integrated && a.vram_bytes >= DISCRETE_GPU_MIN_BYTES)
        .map(|a| a.vram_bytes)
        .max()
        .unwrap_or(0);

    if max_discrete > 0 {
        let mut total_bytes: u64 = 0;
        let mut count: u64 = 0;
        for a in adapters {
            if !a.is_integrated
                && a.vram_bytes >= DISCRETE_GPU_MIN_BYTES
                && a.vram_bytes.saturating_mul(2) >= max_discrete
            {
                total_bytes = total_bytes.saturating_add(a.vram_bytes);
                count += 1;
            }
        }
        let total_gb = (total_bytes + BYTES_PER_GIB / 2) / BYTES_PER_GIB;
        return (total_gb, count);
    }

    let max_igpu = adapters
        .iter()
        .filter(|a| a.is_integrated && a.vram_bytes >= UNIFIED_IGPU_MIN_BYTES)
        .map(|a| a.vram_bytes)
        .max()
        .unwrap_or(0);

    if max_igpu > 0 {
        let gb = (max_igpu + BYTES_PER_GIB / 2) / BYTES_PER_GIB;
        (gb, 1)
    } else {
        (0, 0)
    }
}

/// Query llama.cpp's ggml device list on Linux when GPU backends are loaded:
/// Vulkan/CUDA report the exact hardware device type (`Gpu` vs `IntegratedGpu`).
#[cfg(target_os = "linux")]
fn detect_gpu_adapters_from_ggml() -> Option<Vec<GpuAdapterInfo>> {
    use llama_cpp_2::LlamaBackendDeviceType::{Gpu, IntegratedGpu};
    let devices = llama_cpp_2::list_llama_ggml_backend_devices();
    let mut seen_ids: Vec<String> = Vec::new();
    let mut out: Vec<GpuAdapterInfo> = Vec::new();
    for dev in devices {
        let is_integrated = match dev.device_type {
            Gpu if dev.backend != "RPC" => false,
            IntegratedGpu => true,
            _ => continue,
        };
        if let Some(id) = dev.device_id.as_ref() {
            if seen_ids.contains(id) {
                continue;
            }
            seen_ids.push(id.clone());
        }
        out.push(GpuAdapterInfo {
            vram_bytes: dev.memory_total as u64,
            is_integrated,
        });
    }
    (!out.is_empty()).then_some(out)
}

/// Ask Windows Direct3D 12 directly whether a DXGI adapter uses unified memory
/// (integrated GPU / APU) vs discrete VRAM. Avoids fragile chip-name lists and
/// never depends on whether llama.cpp backends have been loaded yet.
#[cfg(windows)]
fn query_dxgi_adapter_is_uma(adapter: &windows::Win32::Graphics::Dxgi::IDXGIAdapter) -> Option<bool> {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D12::{
        D3D12CreateDevice, ID3D12Device, D3D12_FEATURE_ARCHITECTURE,
        D3D12_FEATURE_DATA_ARCHITECTURE,
    };

    let mut device: Option<ID3D12Device> = None;
    // SAFETY: Standard Win32 D3D12 device query on a valid enumerated DXGI adapter;
    // the temporary device handle is dropped immediately after reading UMA.
    unsafe { D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device).ok()? };
    let device = device?;
    let mut arch = D3D12_FEATURE_DATA_ARCHITECTURE::default();
    unsafe {
        device
            .CheckFeatureSupport(
                D3D12_FEATURE_ARCHITECTURE,
                std::ptr::from_mut(&mut arch).cast(),
                std::mem::size_of::<D3D12_FEATURE_DATA_ARCHITECTURE>() as u32,
            )
            .ok()?;
    }
    Some(arch.UMA.as_bool())
}

/// The most this machine's graphics may take from system memory (what Windows
/// says, 9058 MiB on a 16 GB laptop). 0 where it is not known.
static SHARED_GRAPHICS_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn shared_graphics_bytes() -> u64 {
    detect_gpu_vram_gb();
    SHARED_GRAPHICS_BYTES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether ANY real GPU adapter exists — integrated or discrete. This gates
/// whether a Vulkan load is worth ATTEMPTING, unlike `gpu_vram_gb`, which
/// measures dedicated VRAM (0 on iGPUs) and drives model-size recommendations.
/// Benchmarked on an Intel iGPU (128 MiB dedicated, shared-memory): Vulkan won
/// batch/prompt decode 2–6x and the vision pipeline 1.6x over CPU, so "no
/// dedicated VRAM" was the wrong gate for trying — and a failed Vulkan load
/// already falls back to CPU inside load_model.
static GPU_ADAPTER_PRESENT: OnceLock<bool> = OnceLock::new();

pub fn gpu_adapter_present() -> bool {
    *GPU_ADAPTER_PRESENT.get_or_init(gpu_adapter_present_inner)
}

/// The graphics cards and their driver versions, to notice a new one; empty where Windows is not there to ask.
pub fn graphics_drivers() -> &'static str {
    static DRIVERS: OnceLock<String> = OnceLock::new();
    DRIVERS.get_or_init(graphics_drivers_inner)
}

#[cfg(windows)]
fn graphics_drivers_inner() -> String {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1};

    // SAFETY: same canonical DXGI enumeration as gpu_adapter_present_inner.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return String::new();
    };
    (0u32..)
        .map_while(|i| unsafe { factory.EnumAdapters(i) }.ok())
        .filter_map(|adapter| {
            let card = unsafe { adapter.GetDesc() }.ok()?;
            let driver = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }.ok()?;
            Some(format!("{:x}:{:x}:{driver:x};", card.VendorId, card.DeviceId))
        })
        .collect()
}

#[cfg(not(windows))]
fn graphics_drivers_inner() -> String {
    String::new()
}

/// An NVIDIA graphics card is in this computer, so the CUDA engine is worth
/// fetching (engine_backends.rs). Asked of Windows, not of the engine: the
/// engine that would answer is the one being chosen.
pub fn nvidia_adapter_present() -> bool {
    static NVIDIA: OnceLock<bool> = OnceLock::new();
    *NVIDIA.get_or_init(nvidia_adapter_present_inner)
}

#[cfg(windows)]
fn nvidia_adapter_present_inner() -> bool {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory1};
    const NVIDIA_VENDOR_ID: u32 = 0x10DE;

    // SAFETY: same canonical DXGI enumeration as gpu_adapter_present_inner.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return false;
    };
    (0u32..)
        .map_while(|i| unsafe { factory.EnumAdapters(i) }.ok())
        .any(|adapter: IDXGIAdapter| {
            unsafe { adapter.GetDesc() }.is_ok_and(|desc| desc.VendorId == NVIDIA_VENDOR_ID)
        })
}

#[cfg(target_os = "linux")]
fn nvidia_adapter_present_inner() -> bool {
    if std::path::Path::new("/dev/nvidia0").exists() {
        return true;
    }
    // Check PCI vendor IDs under /sys/class/drm/card*/device/vendor (0x10de = NVIDIA)
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let vendor_path = entry.path().join("device/vendor");
            if let Ok(v) = std::fs::read_to_string(vendor_path) {
                if v.trim().eq_ignore_ascii_case("0x10de") {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(not(any(windows, target_os = "linux")))]
fn nvidia_adapter_present_inner() -> bool {
    false
}

/// An AMD Radeon graphics adapter is present (PCI vendor 0x1002).
pub fn amd_adapter_present() -> bool {
    amd_adapter_name().is_some()
}

/// Display description of the first AMD Radeon adapter on this machine, if any.
/// Used by `hip_check` to allowlist RDNA 2/3/3.5/4 while keeping Polaris / RDNA 1 on Vulkan.
pub fn amd_adapter_name() -> Option<String> {
    static AMD: OnceLock<Option<String>> = OnceLock::new();
    AMD.get_or_init(amd_adapter_name_inner).clone()
}

#[cfg(windows)]
fn amd_adapter_name_inner() -> Option<String> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    const AMD_VENDOR_ID: u32 = 0x1002;

    let factory = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }.ok()?;
    let mut best: Option<(u64, String)> = None;
    for i in 0u32.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters(i) }) else {
            break;
        };
        let Ok(desc) = (unsafe { adapter.GetDesc() }) else {
            continue;
        };
        if desc.VendorId != AMD_VENDOR_ID {
            continue;
        }
        let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..end]).trim().to_string();
        let vram = desc.DedicatedVideoMemory as u64;
        if best.as_ref().map_or(true, |(b_vram, _)| vram > *b_vram) {
            best = Some((vram, name));
        }
    }
    best.map(|(_, name)| name)
}

#[cfg(target_os = "linux")]
fn amd_adapter_name_inner() -> Option<String> {
    let entries = std::fs::read_dir("/sys/class/drm").ok()?;
    for entry in entries.flatten() {
        let vendor_path = entry.path().join("device/vendor");
        if let Ok(v) = std::fs::read_to_string(&vendor_path) {
            if v.trim().eq_ignore_ascii_case("0x1002") {
                let name = std::fs::read_to_string(entry.path().join("device/product_name"))
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "AMD Radeon".to_string());
                return Some(name);
            }
        }
    }
    None
}

#[cfg(not(any(windows, target_os = "linux")))]
fn amd_adapter_name_inner() -> Option<String> {
    None
}

/// A Qualcomm Snapdragon Adreno GPU on Windows ARM64, eligible for the compact
/// `ggml-opencl` Adreno hardware pack (`16.9 MB`).
pub fn snapdragon_adreno_adapter_present() -> bool {
    static ADRENO: OnceLock<bool> = OnceLock::new();
    *ADRENO.get_or_init(snapdragon_adreno_adapter_present_inner)
}

#[cfg(all(windows, target_arch = "aarch64"))]
fn snapdragon_adreno_adapter_present_inner() -> bool {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    const QUALCOMM_VENDOR_IDS: [u32; 2] = [0x5143, 0x4D4F];

    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return false;
    };
    (0u32..)
        .map_while(|i| unsafe { factory.EnumAdapters(i) }.ok())
        .any(|adapter| {
            unsafe { adapter.GetDesc() }.is_ok_and(|desc| {
                if QUALCOMM_VENDOR_IDS.contains(&desc.VendorId) {
                    return true;
                }
                let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
                let name = String::from_utf16_lossy(&desc.Description[..end]).to_ascii_lowercase();
                name.contains("adreno") || name.contains("qualcomm")
            })
        })
}

#[cfg(not(all(windows, target_arch = "aarch64")))]
fn snapdragon_adreno_adapter_present_inner() -> bool {
    false
}

#[cfg(windows)]
fn gpu_adapter_present_inner() -> bool {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory1};

    // SAFETY: same canonical DXGI enumeration as detect_gpu_vram_gb_inner.
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(f) => f,
        Err(_) => return detect_gpu_vram_gb() > 0,
    };
    let mut i = 0u32;
    loop {
        let adapter: IDXGIAdapter = match unsafe { factory.EnumAdapters(i) } {
            Ok(a) => a,
            Err(_) => break,
        };
        if let Ok(desc) = unsafe { adapter.GetDesc() } {
            let name_end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..name_end]);
            // The Basic Render Driver is a software rasterizer, not a GPU.
            if !name.contains("Microsoft Basic Render Driver") {
                return true;
            }
        }
        i += 1;
    }
    false
}

#[cfg(target_os = "linux")]
fn gpu_adapter_present_inner() -> bool {
    if detect_gpu_vram_gb() > 0 {
        return true;
    }
    // Return true for AMD/Intel integrated GPUs with DRM render nodes so Vulkan can be tried.
    std::path::Path::new("/dev/dri/renderD128").exists()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn gpu_adapter_present_inner() -> bool {
    detect_gpu_vram_gb() > 0
}

/// Detect dedicated VRAM across all physical GPUs via DXGI on Windows.
/// Deduplicates adapters by LUID so a single card with multiple monitors is never
/// double-counted, skips software renderers, and sums all discrete GPUs so multi-GPU
/// rigs (2x 3090/4090/5090, 4x workstations, etc.) report 100% of their combined VRAM.
///
/// Falls back to the legacy wmic path only if DXGI itself fails to initialize.
#[cfg(windows)]
fn detect_gpu_vram_and_count_inner() -> (u64, u64) {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory1};

    // SAFETY: DXGI factory creation is the canonical entry point. We're not
    // holding the factory across threads or doing anything fancy with it.
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(f) => f,
        Err(e) => {
            log::warn!("CreateDXGIFactory1 failed: {e:?}; falling back to wmic");
            let gb = detect_gpu_vram_gb_via_wmic();
            return (gb, if gb > 0 { 1 } else { 0 });
        }
    };

    let mut seen_luids: Vec<(i32, u32)> = Vec::new();
    let mut dxgi_adapters: Vec<GpuAdapterInfo> = Vec::new();
    let mut adapter_labels: Vec<String> = Vec::new();
    let mut adapter_count = 0u32;

    let mut i = 0u32;
    loop {
        let adapter: IDXGIAdapter = match unsafe { factory.EnumAdapters(i) } {
            Ok(a) => a,
            Err(_) => break, // DXGI_ERROR_NOT_FOUND once we've enumerated them all
        };
        adapter_count += 1;
        match unsafe { adapter.GetDesc() } {
            Ok(desc) => {
                let luid = (desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart);
                if seen_luids.contains(&luid) {
                    i += 1;
                    continue;
                }
                seen_luids.push(luid);

                let dedicated = desc.DedicatedVideoMemory as u64;
                let shared = desc.SharedSystemMemory as u64;
                let name_end = desc
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(desc.Description.len());
                let name = String::from_utf16_lossy(&desc.Description[..name_end]);
                if name.contains("Basic Render") {
                    i += 1;
                    continue;
                }
                let uma = query_dxgi_adapter_is_uma(&adapter);
                let is_integrated = uma.unwrap_or(dedicated < DISCRETE_GPU_MIN_BYTES);
                log::info!(
                    "DXGI adapter #{i}: '{name}' vendor=0x{:04x} uma={uma:?} integrated={is_integrated} \
                     dedicated_vram={} MiB shared_system={} MiB",
                    desc.VendorId,
                    dedicated / (1024 * 1024),
                    shared / (1024 * 1024)
                );
                SHARED_GRAPHICS_BYTES.fetch_max(shared, std::sync::atomic::Ordering::Relaxed);
                dxgi_adapters.push(GpuAdapterInfo {
                    vram_bytes: dedicated,
                    is_integrated,
                });
                adapter_labels.push(format!(
                    "{name} ({} MiB, {})",
                    dedicated / (1024 * 1024),
                    if is_integrated { "iGPU" } else { "dGPU" }
                ));
            }
            Err(e) => log::warn!("DXGI adapter #{i} GetDesc failed: {e:?}"),
        }
        i += 1;
    }

    if adapter_count == 0 {
        log::warn!("DXGI enumerated 0 adapters; falling back to wmic");
        let gb = detect_gpu_vram_gb_via_wmic();
        return (gb, if gb > 0 { 1 } else { 0 });
    }

    // Always size Windows VRAM from DXGI + D3D12 UMA, never from Vulkan's
    // shared-RAM heap (which reports ~8.85 GiB on a 16 GB iGPU laptop).
    let (gb, gpu_count) = summarize_gpu_adapters(&dxgi_adapters);
    if gb > 0 {
        log::info!(
            "GPU acceleration target: {} card(s) with {} GB usable VRAM (adapters: {})",
            gpu_count,
            gb,
            adapter_labels.join(" | ")
        );
    } else {
        log::info!(
            "GPU acceleration target: 0 discrete cards (integrated graphics only; adapters: {}) — \
             will use CPU/iGPU path",
            adapter_labels.join(" | ")
        );
    }
    (gb, gpu_count)
}

/// Legacy fallback for when DXGI itself fails. wmic was removed from
/// Windows 11 24H2+ so this will usually just return 0 on modern systems
/// — that's fine, it only runs when DXGI failed which is itself rare.
#[cfg(windows)]
fn detect_gpu_vram_gb_via_wmic() -> u64 {
    let output = match std::process::Command::new("wmic").no_console_window()
        .args([
            "path",
            "win32_videocontroller",
            "get",
            "adapterram",
            "/value",
        ])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            log::warn!("wmic fallback also unavailable: {e}");
            return 0;
        }
    };

    let text = String::from_utf8_lossy(&output.stdout);
    let max_bytes: u64 = text
        .lines()
        .filter_map(|line| {
            let val = line.trim().strip_prefix("AdapterRAM=")?;
            val.trim().parse::<u64>().ok()
        })
        .max()
        .unwrap_or(0);

    let gb = (max_bytes + BYTES_PER_GIB / 2) / BYTES_PER_GIB;
    log::info!("wmic GPU VRAM fallback detected: {} GB", gb);
    gb
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn detect_gpu_vram_and_count_inner() -> (u64, u64) {
    // Apple Silicon: unified memory, GPU can use most of it.
    // Report 75% of total as available VRAM (scales cleanly to 128/256/512 GB Macs).
    let mut sys = System::new();
    sys.refresh_memory();
    let total_gb = normalize_total_ram_gb(sys.total_memory());
    let vram = (total_gb * 3) / 4;
    log::info!(
        "Apple Silicon unified memory: {} GB total, reporting {} GB as GPU-usable",
        total_gb,
        vram
    );
    (vram, if vram > 0 { 1 } else { 0 })
}

/// Intel Macs have discrete or integrated graphics memory rather than Apple
/// Silicon's unified pool, so the 75%-of-RAM figure above would badly overstate
/// what the GPU can hold and push the model recommendation too high.
/// `system_profiler` reports values like "VRAM (Total): 4 GB" or
/// "VRAM (Dynamic, Max): 1536 MB".
#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
fn detect_gpu_vram_and_count_inner() -> (u64, u64) {
    let output = match std::process::Command::new("system_profiler")
        .arg("SPDisplaysDataType")
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return (0, 0),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let adapter_bytes: Vec<u64> = text
        .lines()
        .filter(|line| line.contains("VRAM"))
        .filter_map(|line| line.split_once(':').map(|(_, value)| value.trim()))
        .filter_map(|value| {
            let mut parts = value.split_whitespace();
            let amount = parts.next()?.replace(',', ".").parse::<f64>().ok()?;
            let unit = parts.next()?.to_ascii_uppercase();
            let bytes = match unit.as_str() {
                "GB" => (amount * (BYTES_PER_GIB as f64)) as u64,
                "MB" => (amount * (1024.0 * 1024.0)) as u64,
                _ => return None,
            };
            Some(bytes)
        })
        .collect();
    let adapters: Vec<GpuAdapterInfo> = adapter_bytes
        .into_iter()
        .map(|vram_bytes| GpuAdapterInfo {
            vram_bytes,
            is_integrated: vram_bytes < DISCRETE_GPU_MIN_BYTES,
        })
        .collect();
    let (vram, count) = summarize_gpu_adapters(&adapters);
    log::info!("Intel Mac graphics memory detected: {} GB ({} card(s))", vram, count);
    (vram, count)
}

#[cfg(target_os = "linux")]
fn detect_gpu_vram_and_count_inner() -> (u64, u64) {
    if let Some(ggml_adapters) = detect_gpu_adapters_from_ggml() {
        let (gb, count) = summarize_gpu_adapters(&ggml_adapters);
        log::info!("Linux GPU VRAM detected via ggml: {} GB across {} card(s)", gb, count);
        return (gb, count);
    }

    let mut adapters: Vec<GpuAdapterInfo> = Vec::new();
    let mut nvidia_reported = false;

    // 1. NVIDIA: nvidia-smi reports dedicated VRAM in MiB per discrete GPU
    if let Ok(o) = std::process::Command::new("nvidia-smi")
        .no_console_window()
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
        .output()
    {
        if o.status.success() {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                if let Ok(mib) = line.trim().parse::<u64>() {
                    adapters.push(GpuAdapterInfo {
                        vram_bytes: mib.saturating_mul(1024 * 1024),
                        is_integrated: false,
                    });
                    nvidia_reported = true;
                }
            }
        }
    }

    // 2. AMD / Intel GPUs: sysfs exposes dedicated VRAM bytes and boot_vga.
    // Skip NVIDIA vendor (0x10de) when nvidia-smi already reported them.
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let dev_dir = entry.path().join("device");
            let vendor = std::fs::read_to_string(dev_dir.join("vendor"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if nvidia_reported && vendor == "0x10de" {
                continue;
            }
            let vram_path = dev_dir.join("mem_info_vram_total");
            if let Ok(text) = std::fs::read_to_string(vram_path) {
                if let Ok(bytes) = text.trim().parse::<u64>() {
                    // Integrated AMD/Intel APUs commonly expose <= 4 GiB carve-out
                    // with boot_vga=1 alongside a discrete GPU; treat as integrated
                    // when a discrete NVIDIA card is also present and bytes <= 4 GiB.
                    let is_integrated = (vendor == "0x8086" && bytes < 4 * BYTES_PER_GIB)
                        || (vendor == "0x1002" && nvidia_reported && bytes <= 4 * BYTES_PER_GIB);
                    adapters.push(GpuAdapterInfo {
                        vram_bytes: bytes,
                        is_integrated,
                    });
                }
            }
        }
    }

    let (gb, count) = summarize_gpu_adapters(&adapters);
    log::info!(
        "Linux GPU VRAM detected: {} GB across {} card(s)",
        gb,
        count
    );
    (gb, count)
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn detect_gpu_vram_and_count_inner() -> (u64, u64) {
    (0, 0)
}

/// Memory we can realistically expect to get, in bytes.
///
/// macOS needs its own answer. sysinfo computes `available_memory()` there as
///
/// ```text
/// (free + inactive + purgeable) - compressor_page_count
/// ```
///
/// and the memory compressor is always substantial on Apple Silicon, so on a
/// perfectly healthy Mac that subtraction SATURATES TO ZERO. Every caller then
/// believes the machine has no memory: the RAM preflight refused to load any
/// model ("~0.0 GB free, ~3.1 GB needed") and the context window collapsed to
/// its floor. Quitting apps did not help, because freeing pages does not shrink
/// the compressor pool — which is exactly what it looked like on an M1.
///
/// `total - used` is the honest figure: sysinfo's macOS `used` is
/// active + wire + compressor + speculative, so compressed pages are counted
/// once, on the used side, where they belong. Inactive and purgeable pages stay
/// available, which is what macOS actually reclaims under pressure.
pub fn available_memory_bytes(sys: &System) -> u64 {
    if cfg!(target_os = "macos") {
        sys.total_memory().saturating_sub(sys.used_memory())
    } else {
        sys.available_memory()
    }
}

/// What a new engine load can count on. On Windows that is what the system
/// can still promise (memory plus page file), not free physical memory:
/// engine weights are read from their file as needed, and what does not fit
/// is paged — slow, but it answers. Counting physical memory only refused an
/// 8 GB laptop with 1 GB free ("~2.4 GB needed", 2026-10-06) that had run the
/// same engine two days before.
///
/// On a Mac, half the memory: macOS compresses and swaps to make room, so
/// what reads as free is not what a load gets. An 8 GB M1 was refused E2B five
/// times in three days ("~1.3 to 2.0 GB free, ~2.4 GB needed"), then loaded it
/// at "2.4 GB free, ~3.6 GB needed" and answered normally (test Mac,
/// 2026-11-08). Half still refuses what cannot fit: Mellum (7.7 GB) on 8 GB.
/// Elsewhere, available memory.
pub fn load_headroom_bytes(sys: &System) -> u64 {
    let available = available_memory_bytes(sys);
    if cfg!(target_os = "macos") {
        return available.max(sys.total_memory() / 2);
    }
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
            return available.max(status.ullAvailPageFile);
        }
    }
    available
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn load_headroom_is_at_least_free_memory() {
        let mut sys = System::new();
        sys.refresh_memory();
        let headroom = load_headroom_bytes(&sys);
        assert!(headroom >= available_memory_bytes(&sys));
        println!("free {} MB, load headroom {} MB", available_memory_bytes(&sys) / 1_048_576, headroom / 1_048_576);
    }

    #[test]
    fn available_memory_is_plausible_on_this_machine() {
        // The macOS bug this guards against produced exactly 0 on a healthy
        // machine, so the floor matters more than the precision. Runs on
        // whatever platform CI is on; on macOS runners it is the real check.
        let mut sys = System::new();
        sys.refresh_memory();
        let total = sys.total_memory();
        let available = available_memory_bytes(&sys);

        assert!(total > 0, "total memory should be known");
        assert!(
            available > 0,
            "available memory read as zero on a running machine — the macOS \
             compressor subtraction bug is back"
        );
        assert!(available <= total, "available must not exceed total");
    }
}

/// Physical CPU topology for thread sizing on homogeneous and hybrid CPUs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTopology {
    pub physical_cores: usize,
    /// Recommended thread count for single-token decode (excludes slow LP-E
    /// barrier stragglers on hybrid Intel/AMD CPUs).
    pub fast_decode_cores: usize,
}

/// Pure decode thread selector from physical core efficiency classes.
/// Leaves 1 physical core free for the OS/UI on >= 4-core CPUs; on hybrid CPUs
/// with >= 6 fast P-cores and 2 classes, uses the fast P-core count.
pub(crate) fn choose_decode_threads_from_classes(classes: &[u8]) -> usize {
    let total = classes.len();
    if total == 0 {
        return 4;
    }
    let fallback = if total >= 4 { total - 1 } else { total.max(1) };
    let mut distinct: Vec<u8> = classes.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() <= 1 {
        return fallback;
    }
    let fastest = *distinct.last().unwrap_or(&0);
    let p_cores = classes.iter().filter(|&&c| c == fastest).count();
    if p_cores >= 6 {
        p_cores
    } else {
        fallback
    }
}

/// Parse a raw `GetLogicalProcessorInformationEx(RelationProcessorCore)` buffer.
/// Uses each variable-length record's own `Size` header (8-byte header: 4-byte
/// `Relationship` + 4-byte `Size`; `EfficiencyClass` sits at offset +9) instead
/// of `size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()` (80 bytes), which
/// previously dropped the trailing 48-byte `RelationProcessorCore` record.
pub(crate) fn parse_windows_core_efficiency_classes(buf: &[u8]) -> Vec<u8> {
    const RELATION_PROCESSOR_CORE: i32 = 0;
    const HEADER_BYTES: usize = 8;
    const EFFICIENCY_CLASS_OFFSET: usize = 9;
    let mut classes = Vec::new();
    let mut offset = 0usize;
    while offset + HEADER_BYTES <= buf.len() {
        let rel = i32::from_ne_bytes([
            buf[offset],
            buf[offset + 1],
            buf[offset + 2],
            buf[offset + 3],
        ]);
        let size = u32::from_ne_bytes([
            buf[offset + 4],
            buf[offset + 5],
            buf[offset + 6],
            buf[offset + 7],
        ]) as usize;
        if size < HEADER_BYTES || offset.saturating_add(size) > buf.len() {
            break;
        }
        if rel == RELATION_PROCESSOR_CORE && size > EFFICIENCY_CLASS_OFFSET {
            classes.push(buf[offset + EFFICIENCY_CLASS_OFFSET]);
        }
        offset = offset.saturating_add(size);
    }
    classes
}

#[cfg(windows)]
fn query_windows_core_efficiency_classes() -> Option<Vec<u8>> {
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore,
        SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };

    let mut len: u32 = 0;
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len) };
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()),
            &mut len,
        )
    };
    if ok.is_err() {
        return None;
    }
    let total_len = (len as usize).min(buf.len());
    let classes = parse_windows_core_efficiency_classes(&buf[..total_len]);
    (!classes.is_empty()).then_some(classes)
}

#[cfg(not(windows))]
fn query_windows_core_efficiency_classes() -> Option<Vec<u8>> {
    None
}

/// Cached physical CPU topology (queried once per process).
pub fn cpu_core_topology() -> CpuTopology {
    static TOPOLOGY: OnceLock<CpuTopology> = OnceLock::new();
    *TOPOLOGY.get_or_init(|| {
        if let Some(classes) = query_windows_core_efficiency_classes() {
            let physical_cores = classes.len();
            let fast_decode_cores = choose_decode_threads_from_classes(&classes);
            log::info!(
                "CPU topology: {physical_cores} physical cores, {fast_decode_cores} fast decode threads (classes={classes:?})"
            );
            return CpuTopology {
                physical_cores,
                fast_decode_cores,
            };
        }
        let mut sys = System::new();
        sys.refresh_cpu();
        let physical_cores = sys.physical_core_count().unwrap_or(4).max(1);
        let fast_decode_cores = if physical_cores >= 4 {
            physical_cores - 1
        } else {
            physical_cores
        };
        CpuTopology {
            physical_cores,
            fast_decode_cores,
        }
    })
}

pub fn detect() -> HardwareInfo {
    let mut sys = System::new_all();
    sys.refresh_memory();
    let cpu_threads = sys.cpus().len() as u64;

    let total_ram_gb = machine_ram_gb(sys.total_memory());
    let available_ram_gb = normalize_total_ram_gb(available_memory_bytes(&sys));
    let gpu_vram_gb = detect_gpu_vram_gb();
    let gpu_count = detect_gpu_count();
    let (has_battery, on_battery_power) = detect_power_profile();
    let is_laptop_likely = has_battery;
    let selected_model = select_model_for_hardware(
        total_ram_gb,
        gpu_vram_gb,
        cpu_threads,
        is_laptop_likely,
        on_battery_power,
    );

    HardwareInfo {
        total_ram_gb,
        available_ram_gb,
        gpu_vram_gb,
        gpu_count,
        cpu_threads,
        has_battery,
        is_laptop_likely,
        on_battery_power,
        selected_model,
    }
}

pub fn find_available_model() -> Option<(String, String)> {
    let hw = detect();

    for model in models::installed_search_order(hw.selected_model) {
        if let Some(path) = models::installed_path(model) {
            return Some((
                path.to_string_lossy().to_string(),
                model.display_name.to_string(),
            ));
        }
    }

    None
}

/// Returns the model to use for the UIA computer-use agent loop. Picks the
/// lightest installed general-purpose model that meets a minimum size
/// floor — token-throughput matters but reliability matters more.
///
/// `MIN_UIA_MODEL_BYTES` is the empirical floor. Phi-4 Mini (~2.5 GB)
/// tested below it consistently picked window chrome buttons (Minimize,
/// Close) over content buttons when given a real Calculator view. Llama
/// 3.1 8B (~5 GB) and above did the task cleanly. Until we have a
/// richer prompt that holds smaller models steady, default to 4 GB+.
///
/// Returns (model_path, display_name) or None if no eligible model is
/// installed.
pub fn find_uia_model() -> Option<(String, String)> {
    /// Reliability floor — see doc comment above.
    const MIN_UIA_MODEL_BYTES: u64 = 4_000_000_000;

    for model in models::MODELS.iter() {
        if model.coding_specialist || model.vision_captioner || model.vision_action {
            continue;
        }
        if model.size_bytes < MIN_UIA_MODEL_BYTES {
            continue;
        }
        if let Some(path) = models::installed_path(model) {
            return Some((
                path.to_string_lossy().to_string(),
                model.display_name.to_string(),
            ));
        }
    }
    None
}

/// Returns the heaviest installed vision-action model the machine can run for
/// the computer-use agent loop, plus its mmproj path. Tries the entries in
/// catalog order (3B before 7B), so the LAST match wins — i.e. we prefer the
/// 7B if both fit and both are downloaded.
///
/// Returns `(model_path, mmproj_path, display_name)` or `None` if no
/// vision-action model is either installed or fits the hardware.
pub fn find_vision_action_model() -> Option<(String, String, String)> {
    let hw = detect();
    let mut chosen: Option<&'static ModelEntry> = None;
    for entry in models::MODELS.iter().filter(|m| m.vision_action) {
        let has_enough_ram = hw.total_ram_gb >= entry.min_ram_gb;
        let has_enough_vram = effective_gpu_vram_gb(hw.gpu_vram_gb) >= entry.min_vram_gb;
        if !has_enough_ram && !has_enough_vram {
            continue;
        }
        if models::installed_path(entry).is_some() {
            chosen = Some(entry);
        }
    }
    let entry = chosen?;
    let model_path = models::installed_path(entry)?;
    let mmproj_filename = entry.mmproj_filename?;
    let mmproj_path = models::models_dir().join(mmproj_filename);
    if !mmproj_path.exists() {
        log::warn!(
            "Vision-action model {} is installed but mmproj file {} is missing",
            entry.display_name,
            mmproj_path.display()
        );
        return None;
    }
    Some((
        model_path.to_string_lossy().to_string(),
        mmproj_path.to_string_lossy().to_string(),
        entry.display_name.to_string(),
    ))
}

/// Returns the installed coding specialist model if the machine meets the minimum
/// requirements: either ≥ min_ram_gb system RAM **or** ≥ min_vram_gb dedicated
/// GPU VRAM (since the model can run entirely on GPU).
pub fn find_coding_model() -> Option<(String, String)> {
    // The chat engine codes on machines without a usable card (see
    // commands::chat_engine_codes_here); a specialist the person picks still wins.
    if crate::commands::chat_engine_codes_here() {
        return None;
    }
    let hw = detect();
    // There is more than one coding specialist now, so take the first one this
    // machine can both run and has. They are ordered lightest first, which is
    // the right preference: Mellum 2 at 7.5 GB beat our chat engine at writing
    // a function (docs/MEASUREMENTS.md, 2026-09-21) and fits an 8 GB card,
    // while Qwen2.5-Coder 32B wants 40 GB of memory and has therefore never
    // run on a customer's machine.
    //
    // This used to take the FIRST specialist in the catalog and give up if that
    // one did not fit — so adding a lighter one ahead of a heavier one would
    // have quietly hidden the heavier one from the machines that could run it.
    models::MODELS
        .iter()
        .filter(|m| m.coding_specialist)
        .filter(|m| {
            let has_enough_ram = models::usable_ram_gb(hw.total_ram_gb) >= m.min_ram_gb;
            let has_enough_vram = effective_gpu_vram_gb(hw.gpu_vram_gb) >= m.min_vram_gb;
            has_enough_ram || has_enough_vram
        })
        .find_map(|m| {
            let path = models::installed_path(m)?;
            Some((
                path.to_string_lossy().to_string(),
                m.display_name.to_string(),
            ))
        })
}

pub fn find_model_pair() -> (Option<(String, String)>, Option<(String, String)>) {
    let hw = detect();
    let preferred = hw.selected_model;

    if preferred.id == "gemma4-31b" {
        let moe = models::MODELS.iter().find(|m| m.id == "gemma4-26b-moe");
        let dense = Some(preferred);

        let moe_path = moe.and_then(|m| models::installed_path(m));
        let dense_path = dense.and_then(|m| models::installed_path(m));

        if let (Some(m), Some(path)) = (moe, moe_path) {
            let fast = Some((
                path.to_string_lossy().to_string(),
                m.display_name.to_string(),
            ));
            let reasoning = if let (Some(d), Some(dpath)) = (dense, dense_path) {
                Some((
                    dpath.to_string_lossy().to_string(),
                    d.display_name.to_string(),
                ))
            } else {
                None
            };
            return (fast, reasoning);
        }

        if let (Some(d), Some(dpath)) = (dense, dense_path) {
            return (
                Some((
                    dpath.to_string_lossy().to_string(),
                    d.display_name.to_string(),
                )),
                None,
            );
        }
    }

    let fast_entry = models::installed_search_order(preferred)
        .into_iter()
        .find(|m| models::installed_path(m).is_some());

    let fast = fast_entry.and_then(|m| {
        models::installed_path(m)
            .map(|p| (p.to_string_lossy().to_string(), m.display_name.to_string()))
    });

    let reasoning = fast_entry
        .and_then(models::find_reasoning_pair)
        .and_then(|rm| {
            models::installed_path(rm)
                .map(|p| (p.to_string_lossy().to_string(), rm.display_name.to_string()))
        });

    (fast, reasoning)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_hardware() {
        let info = detect();

        println!("\n--- Hardware Detection ---");
        println!("Total RAM    : {} GB", info.total_ram_gb);
        println!("Available RAM: {} GB", info.available_ram_gb);
        println!("GPU VRAM     : {} GB", info.gpu_vram_gb);
        println!("CPU threads  : {}", info.cpu_threads);
        println!("Battery      : {}", info.has_battery);
        println!("On battery   : {}", info.on_battery_power);
        println!("Model        : {}", info.selected_model.display_name);
        println!("--------------------------");

        assert!(info.total_ram_gb > 0);
        assert!(info.total_ram_gb < 10_000);
        assert!(info.available_ram_gb <= info.total_ram_gb);
    }

    #[test]
    fn test_select_model_for_ram_uses_expected_tiers() {
        // Universal default policy: Gemma 4 E4B is the automatic engine for EVERY machine it fits — it is smart enough
        // for what GreenCube is for, and the only entry with native vision wired. Better hardware = faster, not
        // different. Bigger general models stay manually selectable but are never auto-recommended. Amended 2026-08-09:
        // "every machine it FITS" now excludes 8 GB. Gemma is ~3.9 GB of weights plus a context; on 8 GB the OS fights
        // it for what is left and the result is paging, not thinking. That tier gets the Quick engine: Llama 3.2 3B,
        // then Phi-4 Mini, then Gemma 4 E2B. Named by its slot rather than by whichever model currently holds it — that
        // is a measurement we keep redoing.
        assert_eq!(select_model_for_ram(8).id, crate::models::FAST_ENGINE_ID);
        assert_eq!(select_model_for_ram(16).id, "gemma4-e4b");
        assert_eq!(select_model_for_ram(19).id, "gemma4-e4b");
        assert_eq!(select_model_for_ram(26).id, "gemma4-e4b");
        assert_eq!(select_model_for_ram(32).id, "gemma4-e4b");
        assert_eq!(select_model_for_ram(43).id, "gemma4-e4b");
        assert_eq!(select_model_for_ram(64).id, "gemma4-e4b");
    }

    #[test]
    fn test_select_model_for_hardware_avoids_heaviest_model_on_thin_laptops() {
        // Universal default: even monster hardware auto-recommends E4B (just
        // runs it faster). Heavier models remain a manual choice.
        assert_eq!(
            select_model_for_hardware(64, 0, 8, true, false).id,
            "gemma4-e4b"
        );
        assert_eq!(
            select_model_for_hardware(64, 0, 16, true, false).id,
            "gemma4-e4b"
        );
    }

    #[test]
    fn the_machine_is_never_smaller_than_what_the_system_reports() {
        assert!(machine_ram_gb(14 * BYTES_PER_GIB) >= 14);
        #[cfg(windows)]
        assert_eq!(machine_ram_gb(0), normalize_total_ram_gb(installed_memory_bytes().expect("installed memory")));
    }

    #[test]
    fn windows_core_efficiency_parser_keeps_trailing_48_byte_records() {
        // Reproduce Windows GetLogicalProcessorInformationEx returning twelve
        // 48-byte RelationProcessorCore records (smaller than the 80-byte union).
        let expected: [u8; 12] = [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0];
        let mut buf = Vec::with_capacity(12 * 48);
        for &eff in &expected {
            let mut rec = [0u8; 48];
            rec[0..4].copy_from_slice(&0i32.to_ne_bytes()); // RelationProcessorCore
            rec[4..8].copy_from_slice(&48u32.to_ne_bytes());
            rec[9] = eff;
            buf.extend_from_slice(&rec);
        }
        assert_eq!(parse_windows_core_efficiency_classes(&buf), expected);
    }

    #[test]
    fn decode_threads_from_core_classes_are_conservative() {
        assert_eq!(choose_decode_threads_from_classes(&[0, 0]), 2);
        assert_eq!(choose_decode_threads_from_classes(&[0, 0, 0, 0]), 3);
        assert_eq!(choose_decode_threads_from_classes(&[0; 8]), 7);
        assert_eq!(
            choose_decode_threads_from_classes(&[1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0]),
            6
        );
        assert_eq!(
            choose_decode_threads_from_classes(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0]),
            11
        );
    }

    #[test]
    fn effective_gpu_vram_preserves_12gb_plus_tiers_and_8gb_safety() {
        if cfg!(feature = "vulkan") || cfg!(target_os = "macos") {
            assert_eq!(effective_gpu_vram_gb(8), 7);
            assert_eq!(effective_gpu_vram_gb(12), 12);
            assert_eq!(effective_gpu_vram_gb(16), 16);
            assert_eq!(effective_gpu_vram_gb(20), 20);
            assert_eq!(effective_gpu_vram_gb(24), 24);
            assert_eq!(select_model_for_hardware(32, 16, 16, false, false).id, "qwen4-35b-a3b");
            assert_eq!(select_model_for_hardware(48, 20, 16, false, false).id, "gemma4-26b-moe");
        }
    }

    #[test]
    fn machine_class_and_coding_picks_cover_all_hardware_profiles() {
        assert_eq!(machine_class(8, 0, 4), "light_laptop");
        assert_eq!(machine_class(16, 0, 14), "modern_cpu");
        assert_eq!(select_coding_model_for_hardware(16, 0).id, "qwen3.5-4b");
        assert_eq!(select_cpu_fast_moe_for_hardware(16, 0, 14).map(|m| m.id), Some("lfm2.5-8b-a1b"));
        if cfg!(feature = "vulkan") || cfg!(target_os = "macos") {
            assert_eq!(machine_class(16, 6, 12), "gpu_6gb");
            assert_eq!(machine_class(16, 8, 12), "gpu_8gb");
            assert_eq!(machine_class(32, 12, 16), "gpu_12gb");
            assert_eq!(machine_class(32, 16, 16), "gpu_16gb");
            assert_eq!(machine_class(64, 24, 16), "gpu_24gb");
            assert_eq!(machine_class(32, 32, 16), "gpu_32gb");
            assert_eq!(machine_class(64, 48, 24), "gpu_48gb_plus");
            assert_eq!(machine_class(128, 64, 32), "gpu_48gb_plus");
            assert_eq!(machine_class(128, 96, 32), "gpu_96gb_plus");
            assert_eq!(machine_class(256, 192, 32), "gpu_96gb_plus");
            assert_eq!(select_coding_model_for_hardware(16, 8).id, "qwen3.5-9b");
            assert_eq!(select_coding_model_for_hardware(32, 24).id, "qwen4-35b-a3b");
            assert_eq!(select_model_for_hardware(32, 32, 16, false, false).id, "gemma4-31b");
        }
    }

    #[test]
    fn summarize_gpu_adapters_handles_apus_mismatched_cards_and_multi_gpu() {
        let mib = 1024 * 1024;
        let igpu = |bytes| GpuAdapterInfo { vram_bytes: bytes, is_integrated: true };
        let dgpu = |bytes| GpuAdapterInfo { vram_bytes: bytes, is_integrated: false };

        // Laptop Intel iGPU only (128 MiB dedicated): 0 GB, 0 cards
        assert_eq!(summarize_gpu_adapters(&[igpu(128 * mib)]), (0, 0));
        // Ryzen gaming laptop: RTX 4060 8 GB + Radeon 780M 2 GB UMA -> (8, 1), never (10, 2)
        assert_eq!(
            summarize_gpu_adapters(&[dgpu(8 * BYTES_PER_GIB), igpu(2 * BYTES_PER_GIB)]),
            (8, 1)
        );
        // Mismatched discrete cards: RTX 4090 24 GB + old GTX 1660 6 GB -> (24, 1)
        assert_eq!(
            summarize_gpu_adapters(&[dgpu(24 * BYTES_PER_GIB), dgpu(6 * BYTES_PER_GIB)]),
            (24, 1)
        );
        // Dual RTX 3090 (2x 24 GB) + iGPU: 48 GB, 2 cards
        assert_eq!(
            summarize_gpu_adapters(&[igpu(128 * mib), dgpu(24 * BYTES_PER_GIB), dgpu(24 * BYTES_PER_GIB)]),
            (48, 2)
        );
        // Dual RTX 5090 (2x 32 GB): 64 GB, 2 cards
        assert_eq!(
            summarize_gpu_adapters(&[dgpu(32 * BYTES_PER_GIB), dgpu(32 * BYTES_PER_GIB)]),
            (64, 2)
        );
        // Quad RTX 5090 (4x 32 GB): 128 GB, 4 cards
        assert_eq!(summarize_gpu_adapters(&[dgpu(32 * BYTES_PER_GIB); 4]), (128, 4));
        // Dual RTX PRO 6000 (2x 96 GB): 192 GB, 2 cards
        assert_eq!(summarize_gpu_adapters(&[dgpu(96 * BYTES_PER_GIB); 2]), (192, 2));
        // Standalone AMD Strix Halo large UMA (64 GB carved out, no dGPU): (64, 1)
        assert_eq!(summarize_gpu_adapters(&[igpu(64 * BYTES_PER_GIB)]), (64, 1));
        // Laptop iGPU with 4 GB BIOS carve-out or 8.85 GiB shared heap stays (0, 0)
        assert_eq!(summarize_gpu_adapters(&[igpu(4 * BYTES_PER_GIB)]), (0, 0));
        assert_eq!(summarize_gpu_adapters(&[igpu(9 * BYTES_PER_GIB)]), (0, 0));
    }

    #[test]
    fn test_normalize_total_ram_gb_rounds_nominal_ram_sizes() {
        assert_eq!(normalize_total_ram_gb(14 * BYTES_PER_GIB), 14);
        assert_eq!(
            normalize_total_ram_gb((15 * BYTES_PER_GIB) + (800 * 1024 * 1024)),
            16
        );
        assert_eq!(
            normalize_total_ram_gb((31 * BYTES_PER_GIB) + (700 * 1024 * 1024)),
            32
        );
    }
}
