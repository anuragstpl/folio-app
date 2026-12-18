// Read aloud: the phone's own text-to-speech voice, one paragraph at a time, with the
// next couple queued so speech doesn't pause between paragraphs.
import { kit, onKit, onMobile } from "./native";

type Done = (id: string) => void;
let onDone: Done = () => {};
let listening = false;

function ensureListening(): void {
  if (listening) return;
  listening = true;
  onKit<{ id: string }>("ttsDone", (e) => onDone(e.id));
  onKit<{ id: string }>("ttsError", (e) => onDone(e.id));
}

export function setOnDone(cb: Done): void {
  onDone = cb;
}

/** Splits long paragraphs (engines limit utterance length). */
export function chunks(text: string, max = 3000): string[] {
  const t = text.replace(/\s+/g, " ").trim();
  if (t.length <= max) return t ? [t] : [];
  const out: string[] = [];
  let rest = t;
  while (rest.length > max) {
    let cut = rest.lastIndexOf(". ", max);
    if (cut < max * 0.5) cut = rest.lastIndexOf(" ", max);
    if (cut <= 0) cut = max;
    out.push(rest.slice(0, cut + 1).trim());
    rest = rest.slice(cut + 1);
  }
  if (rest.trim()) out.push(rest.trim());
  return out;
}

export async function speak(text: string, id: string, flush: boolean, lang: string): Promise<void> {
  if (onMobile) {
    ensureListening();
    await kit("tts_speak", { text, id, rate: 1.0, lang: lang || null, flush });
    return;
  }
  // Browser preview: the Web Speech API if present, else pretend.
  const synth = window.speechSynthesis;
  if (synth) {
    if (flush) synth.cancel();
    const u = new SpeechSynthesisUtterance(text);
    if (lang) u.lang = lang;
    u.onend = () => onDone(id);
    u.onerror = () => onDone(id);
    synth.speak(u);
  } else {
    setTimeout(() => onDone(id), Math.min(8000, 400 + text.length * 40));
  }
}

export async function stopSpeaking(): Promise<void> {
  if (onMobile) await kit("tts_stop").catch(() => {});
  else window.speechSynthesis?.cancel();
}
