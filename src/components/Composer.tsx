import { useEffect, useRef, useState } from 'react';
import { setComposing } from '../lib/tauriBridge';
import { createVoiceController } from '../lib/voice';
import type { AgentMode } from '../types/opendive';
import {
  IconAlone,
  IconGear,
  IconHide,
  IconMic,
  IconPoint,
  IconSend,
  IconStop,
  IconTogether,
} from './Icons';

export const MODES: {
  id: AgentMode;
  label: string;
  hint: string;
  placeholder: string;
  icon: () => React.JSX.Element;
}[] = [
  {
    id: 'guide',
    label: 'Mostrar',
    hint: 'Marca na tela onde clicar. Não mexe em nada.',
    placeholder: 'O que você quer que eu mostre?',
    icon: IconPoint,
  },
  {
    id: 'copilot',
    label: 'Fazer comigo',
    hint: 'Faz os passos e para antes do que for sensível.',
    placeholder: 'O que a gente vai fazer?',
    icon: IconTogether,
  },
  {
    id: 'autopilot',
    label: 'Fazer sozinho',
    hint: 'Segue até o fim. Só para no que você protegeu nos ajustes.',
    placeholder: 'O que eu faço por você?',
    icon: IconAlone,
  },
];

interface ComposerProps {
  mode: AgentMode;
  voiceLanguage: string;
  focusSignal: number;
  draft: { text: string; id: number };
  aiName: string;
  aiReady: boolean;
  /** Quando a IA fez uma pergunta, o campo vira a resposta. */
  answering: boolean;
  /** Durante a tarefa, o que a pessoa escreve corrige o que está sendo feito. */
  working: boolean;
  stopShortcut: boolean;
  onStop: () => void;
  onModeChange: (mode: AgentMode) => void;
  onSubmit: (text: string) => void;
  onOpenAi: () => void;
  onOpenSettings: () => void;
  onHide: () => void;
}

export function Composer(props: ComposerProps) {
  const { mode, voiceLanguage, focusSignal, draft, answering, working } = props;
  const [text, setText] = useState('');
  const [listening, setListening] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const voiceRef = useRef(createVoiceController());
  const current = MODES.find((m) => m.id === mode) ?? MODES[1];

  useEffect(() => inputRef.current?.focus(), [focusSignal, answering]);
  useEffect(() => {
    if (draft.id === 0) return;
    setText(draft.text);
    inputRef.current?.focus();
  }, [draft]);
  useEffect(() => {
    const voice = voiceRef.current;
    return () => voice.stop();
  }, []);

  // O campo cresce com o texto, até o limite do CSS.
  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${el.scrollHeight}px`;
  }, [text]);

  const isWriting = working && text.trim().length > 0;
  useEffect(() => {
    if (working) void setComposing(isWriting);
  }, [working, isWriting]);

  const stopVoice = () => {
    voiceRef.current.stop();
    setListening(false);
  };

  const toggleVoice = () => {
    if (listening) return stopVoice();
    setListening(true);
    voiceRef.current.start(
      voiceLanguage,
      (transcript) => setText(transcript),
      () => setListening(false)
    );
  };

  const submit = () => {
    const value = text.trim();
    if (!value) return;
    stopVoice();
    setText('');
    props.onSubmit(value);
  };

  return (
    <div className="composer">
      <form
        className="composer-row"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <label htmlFor="goal" className="sr-only">
          {working ? 'Corrigir ou completar' : answering ? 'Sua resposta' : 'O que você quer fazer'}
        </label>
        <textarea
          id="goal"
          ref={inputRef}
          rows={1}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              submit();
            }
          }}
          placeholder={
            listening
              ? 'Pode falar'
              : working
                ? 'Corrija ou complete, se quiser'
                : answering
                  ? 'Escreva sua resposta'
                  : current.placeholder
          }
        />
        <button
          type="button"
          className="round"
          data-on={listening}
          onClick={toggleVoice}
          disabled={!voiceRef.current.supported}
          aria-pressed={listening}
          aria-label={listening ? 'Parar de ouvir' : 'Falar'}
          title={voiceRef.current.supported ? 'Falar' : 'A voz não está disponível neste sistema'}
        >
          <IconMic />
        </button>
        {working && !text.trim() ? (
          <button
            type="button"
            className="round round-stop"
            onClick={props.onStop}
            aria-label="Parar"
            title={props.stopShortcut ? 'Parar (⌘⇧Esc)' : 'Parar (Esc duas vezes)'}
          >
            <IconStop />
          </button>
        ) : (
          <button type="submit" className="round round-go" disabled={!text.trim()} aria-label="Enviar">
            <IconSend />
          </button>
        )}
      </form>

      <div className="composer-foot">
        <div className="modes" role="radiogroup" aria-label="Como o OpenDive ajuda">
          {MODES.map((m) => (
            <label key={m.id} className="mode" title={m.hint}>
              <input
                type="radio"
                name="mode"
                className="sr-only"
                checked={m.id === mode}
                disabled={working}
                onChange={() => props.onModeChange(m.id)}
              />
              <m.icon />
              <span className="mode-name">{m.label}</span>
            </label>
          ))}
        </div>
        <div className="composer-tools">
          <button type="button" className="ai-chip" data-ready={props.aiReady} onClick={props.onOpenAi}>
            {props.aiReady ? props.aiName : `Configurar ${props.aiName}`}
          </button>
          <button type="button" className="quiet" onClick={props.onOpenSettings} aria-label="Ajustes" title="Ajustes">
            <IconGear />
          </button>
          <button type="button" className="quiet" onClick={props.onHide} aria-label="Esconder" title="Esconder (⌘⇧Espaço traz de volta)">
            <IconHide />
          </button>
        </div>
      </div>
    </div>
  );
}
