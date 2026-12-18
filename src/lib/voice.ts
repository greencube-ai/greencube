/* Voice, all on this PC. The mic records; the chat model's own ears write down what was said (the same
   describe_images path a dropped voice note takes); answers are read aloud by the voices installed on this
   PC. Online voices are left out: they would send the answer's text away. */
import { invoke } from "@tauri-apps/api/core";
import { currentLanguage } from "../i18n";

/** The sample rate the models' audio encoders expect (Gemma 4 / mtmd). */
const RATE = 16_000;

/** Longer than this and the recording stops by itself. */
export const MAX_RECORDING_SECONDS = 120;

export interface Recording {
  /** Stops and returns mono samples at 16 kHz. */
  stop(): Promise<Float32Array>;
  /** Stops and throws the recording away. */
  cancel(): void;
}

export async function startRecording(): Promise<Recording> {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true },
  });
  const recorder = new MediaRecorder(stream);
  const chunks: Blob[] = [];
  recorder.ondataavailable = (event) => {
    if (event.data.size > 0) chunks.push(event.data);
  };
  recorder.start();
  const release = () => stream.getTracks().forEach((track) => track.stop());
  return {
    stop: () =>
      new Promise<Float32Array>((resolve, reject) => {
        recorder.onstop = () => {
          release();
          toMono16k(new Blob(chunks, { type: recorder.mimeType })).then(resolve, reject);
        };
        if (recorder.state === "inactive") recorder.onstop(new Event("stop"));
        else recorder.stop();
      }),
    cancel: () => {
      recorder.onstop = null;
      if (recorder.state !== "inactive") recorder.stop();
      release();
    },
  };
}

async function toMono16k(blob: Blob): Promise<Float32Array> {
  const context = new AudioContext();
  try {
    const decoded = await context.decodeAudioData(await blob.arrayBuffer());
    const offline = new OfflineAudioContext(1, Math.max(1, Math.ceil(decoded.duration * RATE)), RATE);
    const source = offline.createBufferSource();
    source.buffer = decoded;
    source.connect(offline.destination);
    source.start();
    return (await offline.startRendering()).getChannelData(0);
  } finally {
    void context.close();
  }
}

/** Whether anyone spoke: a short or near-silent recording is not sent to the model, which would
    otherwise describe the room ("the audio is silent") into the message box. */
export function heardSpeech(samples: Float32Array): boolean {
  if (samples.length < RATE * 0.3) return false;
  let peak = 0;
  for (const sample of samples) peak = Math.max(peak, Math.abs(sample));
  return peak > 0.04;
}

/** 16-bit PCM WAV, base64, the way describe_images takes a voice note. */
function wavBase64(samples: Float32Array): string {
  const bytes = new Uint8Array(44 + samples.length * 2);
  const view = new DataView(bytes.buffer);
  const text = (at: number, value: string) => [...value].forEach((ch, i) => view.setUint8(at + i, ch.charCodeAt(0)));
  text(0, "RIFF");
  view.setUint32(4, 36 + samples.length * 2, true);
  text(8, "WAVE");
  text(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, RATE, true);
  view.setUint32(28, RATE * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  text(36, "data");
  view.setUint32(40, samples.length * 2, true);
  samples.forEach((sample, i) => view.setInt16(44 + i * 2, Math.max(-1, Math.min(1, sample)) * 0x7fff, true));
  let binary = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(binary);
}

/** What was said, written down by the model's ears on this PC. */
export async function transcribe(samples: Float32Array): Promise<string> {
  const [text] = await invoke<Array<string | null>>("describe_images", {
    batchId: crypto.randomUUID(),
    imagesBase64: [wavBase64(samples)],
    kinds: ["audio"],
  });
  return (text ?? "").trim();
}

// ---- Reading aloud ------------------------------------------------------------------------------

/** Voices that run on this PC. The list fills in a moment after start-up. */
async function localVoices(): Promise<SpeechSynthesisVoice[]> {
  if (!("speechSynthesis" in window)) return [];
  let voices = speechSynthesis.getVoices();
  if (voices.length === 0) {
    await new Promise<void>((done) => {
      const timer = setTimeout(done, 1500);
      speechSynthesis.addEventListener("voiceschanged", () => { clearTimeout(timer); done(); }, { once: true });
    });
    voices = speechSynthesis.getVoices();
  }
  return voices.filter((voice) => voice.localService);
}

/** A voice for the person's language, else the PC's own default, else any local one. */
function voiceFor(voices: SpeechSynthesisVoice[], language: string): SpeechSynthesisVoice | undefined {
  const lang = language.toLowerCase().split("-")[0];
  return voices.find((voice) => voice.lang.toLowerCase().startsWith(lang)) ?? voices.find((voice) => voice.default) ?? voices[0];
}

/** The answer as it should sound: no code blocks, no markdown marks, links as their words. */
export function speakableText(markdown: string): string {
  return markdown
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/`([^`]*)`/g, "$1")
    .replace(/!\[[^\]]*\]\([^)]*\)/g, " ")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/^\s{0,3}(#{1,6}|>|[-*+]|\d+[.)])\s+/gm, "")
    .replace(/[*_~|]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

/** Reads `text` aloud; `onEnd` runs when it finishes or is stopped. False when this PC has no
    local voice to read with. */
export async function speak(text: string, onEnd: () => void): Promise<boolean> {
  const voice = voiceFor(await localVoices(), currentLanguage());
  if (!voice) return false;
  speechSynthesis.cancel();
  const utterance = new SpeechSynthesisUtterance(speakableText(text));
  utterance.voice = voice;
  utterance.lang = voice.lang;
  utterance.onend = onEnd;
  utterance.onerror = onEnd;
  speechSynthesis.speak(utterance);
  return true;
}

export function stopSpeaking(): void {
  if ("speechSynthesis" in window) speechSynthesis.cancel();
}
