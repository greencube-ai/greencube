import { t, msg } from "../i18n";

interface ModelLicense {
  name: string;
  author: string;
  license: string;
  licenseUrl: string;
  modelUrl: string;
  governance: string;
}

interface FontLicense {
  name: string;
  author: string;
  license: string;
  licenseUrl: string;
}

// Bundled typefaces. The OFL lets us embed, redistribute and sell these, on the
// condition its notices ship with them — so they belong on this screen exactly
// like the models do. (The marketing site's display face, General Sans, is NOT
// here on purpose: its licence permits embedding only in read-only documents,
// never shipping the files inside an app, so the app uses Geist — the site's own
// declared fallback. See src/styles/fonts.css.)
const FONTS: FontLicense[] = [
  {
    name: "Geist",
    author: "Vercel",
    license: "SIL Open Font License 1.1",
    licenseUrl: "https://github.com/vercel/geist-font/blob/main/LICENSE.txt",
  },
  {
    name: "Literata",
    author: "The Literata Project Authors (TypeTogether)",
    license: "SIL Open Font License 1.1",
    licenseUrl: "https://github.com/googlefonts/literata/blob/main/OFL.txt",
  },
];

const MODELS: ModelLicense[] = [
  // The engine everyone actually runs — listed first. Gemma 4 ships under
  // Apache 2.0 (unlike older Gemmas' custom Terms of Use), which requires the
  // license text + attribution to accompany distribution: that is this screen.
  {
    name: "Gemma 4 E4B Instruct (default local engine)",
    author: "Google",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/google/gemma-4-E4B-it/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/google/gemma-4-E4B-it",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Gemma 4 E4B multimodal projector (vision + audio)",
    author: "Google",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/google/gemma-4-E4B-it/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/unsloth/gemma-4-E4B-it-qat-GGUF",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Gemma 4 E2B Instruct",
    author: "Google",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/google/gemma-4-E2B-it/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/google/gemma-4-E2B-it",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Gemma 4 E2B multimodal projector (vision + audio)",
    author: "Google",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/google/gemma-4-E2B-it/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/unsloth/gemma-4-E2B-it-qat-GGUF",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Gemma 4 26B-A4B MoE Instruct",
    author: "Google",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/google/gemma-4-26B-A4B-it/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/google/gemma-4-26B-A4B-it",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Gemma 4 31B Instruct",
    author: "Google",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/google/gemma-4-31B-it/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/google/gemma-4-31B-it",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Phi-4 Mini Instruct",
    author: "Microsoft",
    license: "MIT License",
    licenseUrl: "https://huggingface.co/microsoft/Phi-4-mini-instruct/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/microsoft/Phi-4-mini-instruct",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Llama 3.1 8B Instruct",
    author: "Meta",
    license: "Llama Community License",
    licenseUrl: "https://github.com/meta-llama/llama-models/blob/main/models/llama3_1/LICENSE",
    modelUrl: "https://huggingface.co/meta-llama/Llama-3.1-8B-Instruct",
    governance: msg("Provider policy"),
  },
  {
    name: "Llama 3.2 3B Instruct",
    author: "Meta",
    license: "Llama Community License",
    licenseUrl: "https://github.com/meta-llama/llama-models/blob/main/models/llama3_2/LICENSE",
    modelUrl: "https://huggingface.co/meta-llama/Llama-3.2-3B-Instruct",
    governance: msg("Provider policy"),
  },
  {
    name: "Qwen3.5 4B / 9B, Qwen3 14B, Qwen3.6 35B, Qwen3.8 27B, Qwen 4 35B, Qwen3-Coder 30B, Qwen2.5-Coder 32B, Qwen2.5-VL 3B / 7B",
    author: "Alibaba Cloud",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/Qwen/Qwen3-14B/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/Qwen",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "LFM2.5 8B A1B",
    author: "Liquid AI",
    license: "LFM Open License",
    licenseUrl: "https://huggingface.co/LiquidAI/LFM2.5-8B-A1B/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/LiquidAI/LFM2.5-8B-A1B",
    governance: msg("Commercial threshold"),
  },
  {
    name: "Inkling 2 Mini",
    author: "Thinking Machines Lab",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/thinkingmachines/Inkling-2-Mini/blob/main/README.md",
    modelUrl: "https://huggingface.co/thinkingmachines/Inkling-2-Mini",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Mellum 2",
    author: "JetBrains",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/JetBrains/Mellum2-12B-A2.5B-Instruct/blob/main/README.md",
    modelUrl: "https://huggingface.co/JetBrains/Mellum2-12B-A2.5B-Instruct",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Ornith 1.5 9B / 35B",
    author: "Ornith AI",
    license: "MIT License",
    licenseUrl: "https://huggingface.co/ornith-ai/Ornith-1.5-9B/blob/main/README.md",
    modelUrl: "https://huggingface.co/ornith-ai",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "gpt-oss 20B",
    author: "OpenAI",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/openai/gpt-oss-20b/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/openai/gpt-oss-20b",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "MiniCPM5 2B",
    author: "OpenBMB",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/openbmb/MiniCPM5-2B/blob/main/README.md",
    modelUrl: "https://huggingface.co/openbmb/MiniCPM5-2B",
    governance: msg("GreenCube Direct"),
  },
  {
    name: "Moondream 2",
    author: "Vikhyat Korrapati",
    license: "Apache License 2.0",
    licenseUrl: "https://huggingface.co/moondream/moondream2/blob/main/LICENSE",
    modelUrl: "https://huggingface.co/moondream/moondream2",
    governance: msg("GreenCube Direct"),
  },
];

export default function LicensesScreen({ onClose }: { onClose: () => void }) {
  return (
    <div className="fixed inset-0 z-50 bg-cream flex flex-col">
      <div className="flex items-center justify-between px-8 py-5 border-b border-[var(--border)]">
        <span
          className="text-ink-rich"
          style={{ fontFamily: "var(--serif)", fontWeight: 400, fontSize: "20px" }}
        >
          {t("GreenCube · Licenses")}
        </span>
        <button
          type="button"
          onClick={onClose}
          className="text-[13px] px-4 py-2 bg-ink-rich text-white rounded-lg border-0 cursor-pointer hover:opacity-90"
        >
          {t("Close")}
        </button>
      </div>

      <div className="flex-1 overflow-y-auto px-8 py-6 max-w-[780px]">
        <p className="text-[13px] text-ink-soft leading-relaxed mb-6">
          {t("GreenCube runs AI models entirely on your device. The models below are made by their authors. GreenCube ships them in a form that runs on your PC, under each model's own license.")}
        </p>

        <div className="mb-6 rounded-xl border border-[var(--border)] bg-[var(--surface-sunken)] px-5 py-4 text-[12px] leading-relaxed text-ink-soft">
          <div className="font-semibold text-ink">{t("The rules each model comes with")}</div>
          <div className="mt-1">
            {t("“GreenCube Direct”: only the model's license applies. “Provider policy”: the model's maker also has a use policy. “Commercial threshold”: business use is free only below the revenue limit in its license. GreenCube adds no filter of its own to the answers, but it can't change what a model learned. The full license and notice files ship with GreenCube.")}
          </div>
          <div className="mt-2 font-medium text-ink">{t("Built with Llama")}</div>
        </div>

        <div className="flex flex-col gap-3">
          {MODELS.map((model) => (
            <div
              key={model.name}
              className="rounded-xl border border-[var(--border)] bg-[var(--surface-card)] px-5 py-4"
            >
              <div className="flex items-start justify-between gap-4">
                <div className="min-w-0">
                  <div className="text-[14px] font-medium text-ink">{model.name}</div>
                  <div className="text-[12px] text-ink-soft mt-0.5">{t("by {author}", { author: model.author })}</div>
                  <div className="text-[12px] text-ink-soft mt-1">
                    {t("License:")}{" "}
                    <a
                      href={model.licenseUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="text-ink-rich underline underline-offset-2 hover:opacity-75"
                    >
                      {model.license}
                    </a>
                  </div>
                  <div className="mt-2 inline-flex rounded-full bg-[var(--surface-sunken)] px-2.5 py-1 text-[10.5px] font-medium text-ink-soft">
                    {t(model.governance)}
                  </div>
                </div>
                <a
                  href={model.modelUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="shrink-0 text-[12px] px-3 py-1.5 border border-[var(--border)] text-ink-soft rounded-lg hover:border-ink hover:text-ink-rich transition-colors"
                >
                  {t("View model")}
                </a>
              </div>
            </div>
          ))}
        </div>

        {/* Fonts are redistributed inside the app, so the OFL requires their
            notices to travel with them — the same reason the models are listed. */}
        <div className="mt-9 text-[13px] font-medium text-ink">{t("Typefaces")}</div>
        <p className="mt-1 mb-3 text-[12px] leading-relaxed text-ink-soft">
          {t("GreenCube bundles its typefaces so it renders correctly with no internet connection — nothing is fetched from a font service at any point.")}
        </p>
        <div className="flex flex-col gap-3">
          {FONTS.map((font) => (
            <div
              key={font.name}
              className="rounded-xl border border-[var(--border)] bg-[var(--surface-card)] px-5 py-4"
            >
              <div className="text-[14px] font-medium text-ink">{font.name}</div>
              <div className="mt-0.5 text-[12px] text-ink-soft">{t("by {author}", { author: font.author })}</div>
              <div className="mt-1 text-[12px] text-ink-soft">
                {t("License:")}{" "}
                <a
                  href={font.licenseUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="text-ink-rich underline underline-offset-2 hover:opacity-75"
                >
                  {font.license}
                </a>
              </div>
            </div>
          ))}
        </div>

        <p className="text-[11px] text-ink-soft mt-8 leading-relaxed">
          {t("GreenCube is not affiliated with Microsoft, Meta, Alibaba Cloud, Google, or any other model author. All model names and trademarks belong to their respective owners. The ready-to-run versions of these models are made by the open-source community (bartowski, unsloth, and others).")}
        </p>
      </div>
    </div>
  );
}
