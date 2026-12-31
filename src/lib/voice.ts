export interface VoiceController {
  supported: boolean;
  start: (lang: string, onTranscript: (text: string, isFinal: boolean) => void, onEnd: () => void) => void;
  stop: () => void;
}

interface SpeechRecognitionAlternativeLike {
  transcript: string;
}

interface SpeechRecognitionResultLike {
  isFinal: boolean;
  0: SpeechRecognitionAlternativeLike;
}

interface SpeechRecognitionEventLike {
  results: ArrayLike<SpeechRecognitionResultLike>;
}

interface SpeechRecognitionLike {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  onresult: ((ev: SpeechRecognitionEventLike) => void) | null;
  onend: (() => void) | null;
  onerror: (() => void) | null;
  start: () => void;
  stop: () => void;
}

type SpeechCtor = new () => SpeechRecognitionLike;

function getSpeechCtor(): SpeechCtor | null {
  if (typeof window === 'undefined') return null;
  const w = window as unknown as {
    SpeechRecognition?: SpeechCtor;
    webkitSpeechRecognition?: SpeechCtor;
  };
  return w.SpeechRecognition ?? w.webkitSpeechRecognition ?? null;
}

export function createVoiceController(): VoiceController {
  const Ctor = getSpeechCtor();
  let instance: SpeechRecognitionLike | null = null;

  return {
    supported: Boolean(Ctor),
    start(lang, onTranscript, onEnd) {
      if (!Ctor) {
        onEnd();
        return;
      }
      if (instance) {
        try {
          instance.stop();
        } catch {
          // ignore
        }
      }
      instance = new Ctor();
      instance.lang = lang || 'pt-BR';
      instance.continuous = true;
      instance.interimResults = true;
      instance.onresult = (event) => {
        let combined = '';
        let isFinal = false;
        for (let i = 0; i < event.results.length; i++) {
          const r = event.results[i];
          combined += r[0]?.transcript ?? '';
          if (r.isFinal) isFinal = true;
        }
        onTranscript(combined.trim(), isFinal);
      };
      instance.onend = () => {
        onEnd();
      };
      instance.onerror = () => {
        onEnd();
      };
      try {
        instance.start();
      } catch {
        onEnd();
      }
    },
    stop() {
      if (instance) {
        try {
          instance.stop();
        } catch {
          // ignore
        }
        instance = null;
      }
    },
  };
}
