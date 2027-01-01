export interface VoiceController {
  supported: boolean;
  start: (lang: string, onTranscript: (text: string, isFinal: boolean) => void, onEnd: (problem: string | null) => void) => void;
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
  onerror: ((ev: { error?: string }) => void) | null;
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

const NO_PERMISSION =
  'Sem permissão para ouvir. Ligue o OpenDive em Ajustes do Sistema, Privacidade e Segurança, no Microfone e no Reconhecimento de Fala.';
const NOT_HEARD = 'Não ouvi nada. Toque no microfone e fale de novo.';

/** O que dizer quando a voz termina sozinha. Parar por vontade da pessoa não é um problema. */
export function voiceProblem(error: string | undefined): string | null {
  switch (error) {
    case 'aborted':
      return null;
    case 'not-allowed':
    case 'service-not-allowed':
      return NO_PERMISSION;
    case 'audio-capture':
      return 'Não consegui usar o microfone. Confira se há um ligado a este Mac.';
    case 'language-not-supported':
      return 'O Mac não entende a voz neste idioma. Troque o idioma da voz em Ajustes.';
    case 'no-speech':
      return NOT_HEARD;
    default:
      return 'A voz parou de funcionar. Tente de novo, ou escreva o pedido.';
  }
}

export function createVoiceController(): VoiceController {
  const Ctor = getSpeechCtor();
  let instance: SpeechRecognitionLike | null = null;

  return {
    supported: Boolean(Ctor),
    start(lang, onTranscript, onEnd) {
      if (!Ctor) {
        onEnd(null);
        return;
      }
      if (instance) {
        try {
          instance.stop();
        } catch {
          // ignore
        }
      }
      const current = new Ctor();
      instance = current;
      let heard = false;
      let problem: string | null | undefined;
      // Uma escuta antiga que termina depois não pode desligar a nova.
      const end = () => {
        if (instance !== current) return;
        instance = null;
        onEnd(heard ? null : problem === undefined ? NOT_HEARD : problem);
      };
      instance.lang = lang || 'pt-BR';
      instance.continuous = true;
      instance.interimResults = true;
      instance.onresult = (event) => {
        if (instance !== current) return;
        let combined = '';
        let isFinal = false;
        for (let i = 0; i < event.results.length; i++) {
          const r = event.results[i];
          combined += r[0]?.transcript ?? '';
          if (r.isFinal) isFinal = true;
        }
        if (combined.trim()) heard = true;
        onTranscript(combined.trim(), isFinal);
      };
      instance.onend = end;
      instance.onerror = (event) => {
        problem = voiceProblem(event?.error);
        end();
      };
      try {
        instance.start();
      } catch {
        problem = voiceProblem('start');
        end();
      }
    },
    stop() {
      const last = instance;
      instance = null;
      try {
        last?.stop();
      } catch {
        // ignore
      }
    },
  };
}
