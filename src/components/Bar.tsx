import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { setComposing } from '../lib/tauriBridge';
import { createVoiceController } from '../lib/voice';
import { BAR_CLICK } from '../lib/windowFrame';
import type { AgentMode } from '../types/opendive';
import {
  IconAlone,
  IconClose,
  IconGear,
  IconHide,
  IconMic,
  IconNew,
  IconPoint,
  IconSend,
  IconTeach,
  IconTogether,
  Mark,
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

/** Segundos só quando a espera já se nota. Antes disso, o número seria ruído. */
const SHOW_SECONDS_AFTER = 4;
/** Ao perder o foco, a barra espera um clique que já começou antes de encolher. */
const SHRINK_AFTER = 300;

function Seconds({ since }: { since: string }) {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    setSeconds(0);
    const timer = setInterval(() => setSeconds((s) => s + 1), 1000);
    return () => clearInterval(timer);
  }, [since]);
  return seconds >= SHOW_SECONDS_AFTER ? (
    <span className="bar-seconds" aria-hidden="true">
      {seconds} s
    </span>
  ) : null;
}

/** A voz desenha o traço da marca, que oscila: alturas de uma volta, em pontos. */
const PEAKS = [2, 5, 3, 8, 11, 6, 10, 4, 7, 11, 5, 8, 3, 6, 2, 4];
const STEP = 9;
const WAVE = `M0 13${[...PEAKS, ...PEAKS, ...PEAKS].map((h) => ` q${STEP / 4} ${-h * 1.1} ${STEP / 2} 0 t${STEP / 2} 0`).join('')}`;

const Wave = () => (
  <span className="wave" aria-hidden="true">
    <svg width={PEAKS.length * STEP * 3} height="26" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
      <path d={WAVE} />
    </svg>
  </span>
);

interface BarProps {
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
  /** A tarefa está parada em um pedido de autorização. */
  waiting: boolean;
  /** O que está acontecendo agora. */
  phase: string;
  stopShortcut: boolean;
  /** Mostrando uma tarefa: a barra só acompanha, com o botão de terminar. */
  teaching: { onFinish: () => void; onCancel: () => void; ending: boolean } | null;
  /** Repetindo uma tarefa: não há o que corrigir por escrito, só parar. */
  repeating: boolean;
  onTeach: () => void;
  canStartOver: boolean;
  onStop: () => void;
  onModeChange: (mode: AgentMode) => void;
  onSubmit: (text: string) => void;
  onStartOver: () => void;
  onOpenAi: () => void;
  onOpenSettings: () => void;
  onHide: () => void;
  /** Aberta e vazia: a hora de sugerir por onde começar. */
  onEmptyChange: (empty: boolean) => void;
}

/**
 * Parada, é só uma barrinha. Ela cresce quando a pessoa vai escrever e mostra o andamento
 * enquanto trabalha. O campo está sempre lá, então dá para sair digitando em qualquer estado.
 */
export function Bar(props: BarProps) {
  const { mode, voiceLanguage, focusSignal, draft, answering, working, onEmptyChange } = props;
  const [text, setText] = useState('');
  const [open, setOpen] = useState(false);
  const [listening, setListening] = useState(false);
  const [voiceNote, setVoiceNote] = useState<string | null>(null);
  const formRef = useRef<HTMLFormElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const voiceRef = useRef(createVoiceController());
  const current = MODES.find((m) => m.id === mode) ?? MODES[1];
  const written = text.trim().length > 0;

  const busyShowing = props.teaching !== null || props.repeating;
  const typing = listening ? 'listen' : written || open ? 'write' : null;
  const state = (busyShowing ? null : typing) ?? (props.waiting ? 'wait' : working || busyShowing ? 'work' : 'rest');

  const openField = () => {
    setOpen(true);
    inputRef.current?.focus();
  };

  useEffect(() => {
    if (focusSignal > 0 || answering) openField();
  }, [focusSignal, answering]);
  useEffect(() => {
    if (draft.id === 0) return;
    setText(draft.text);
    openField();
  }, [draft]);
  // Antes de a barra aparecer: um toque logo na abertura também conta.
  useLayoutEffect(() => {
    const form = formRef.current;
    form?.addEventListener(BAR_CLICK, openField);
    return () => form?.removeEventListener(BAR_CLICK, openField);
  }, []);
  useEffect(() => {
    if (busyShowing) setOpen(false);
  }, [busyShowing]);
  // Quem foi para outro app terminou com a barra: ela volta a ser pequena.
  useEffect(() => {
    // O foco pode sair no meio de um clique nos botões da própria barra. Encolher na hora tiraria o
    // botão de baixo do mouse, e o clique não chegaria a ele.
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stay = () => clearTimeout(timer);
    const shrink = () => {
      stay();
      timer = setTimeout(() => setOpen(false), SHRINK_AFTER);
    };
    window.addEventListener('blur', shrink);
    window.addEventListener('focus', stay);
    return () => {
      stay();
      window.removeEventListener('blur', shrink);
      window.removeEventListener('focus', stay);
    };
  }, []);
  useEffect(() => {
    const voice = voiceRef.current;
    return () => voice.stop();
  }, []);
  // O cartão de autorização tem os próprios botões, e o campo aberto disputaria a atenção.
  useEffect(() => {
    if (props.waiting) setOpen(false);
    else inputRef.current?.focus();
  }, [props.waiting]);
  // Fechar uma nota tira o foco do campo. Quem começa a digitar em seguida está falando com a barra.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const typing = e.key.length === 1 && !e.metaKey && !e.ctrlKey;
      if (typing && document.activeElement === document.body) inputRef.current?.focus();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const empty = state === 'write' && !written && !working;
  useEffect(() => onEmptyChange(empty), [empty, onEmptyChange]);

  // O campo cresce com o texto, até o limite do CSS. Enquanto a barra ainda alarga, a medida sairia
  // errada, então ela é refeita no fim da animação.
  const growField = () => {
    const el = inputRef.current;
    if (!el) return;
    el.style.removeProperty('height');
    if (el.value && el.scrollHeight > el.clientHeight) el.style.height = `${el.scrollHeight}px`;
  };
  useEffect(growField, [text, state]);

  const isWriting = working && written;
  useEffect(() => {
    if (working) void setComposing(isWriting);
  }, [working, isWriting]);

  const stopVoice = () => {
    voiceRef.current.stop();
    setListening(false);
  };
  const listen = () => {
    setListening(true);
    setVoiceNote(null);
    inputRef.current?.focus();
    voiceRef.current.start(
      voiceLanguage,
      (transcript) => setText(transcript),
      (problem) => {
        setListening(false);
        if (!problem) return;
        setVoiceNote(problem);
        openField();
      }
    );
  };
  const dropVoice = () => {
    stopVoice();
    setVoiceNote(null);
    setText('');
    setOpen(false);
  };

  const submit = () => {
    const value = text.trim();
    if (!value) return;
    stopVoice();
    setText('');
    setOpen(false);
    props.onSubmit(value);
  };

  const phase = (
    <span role="status" className="bar-phase-text">
      {props.phase}
    </span>
  );
  const stop = props.teaching ? (
    <>
      <button type="button" className="tool" onClick={props.teaching.onCancel} aria-label="Desistir de ensinar" title="Desistir">
        <IconClose size={16} />
      </button>
      <button type="button" className="stop finish" onClick={props.teaching.onFinish} disabled={props.teaching.ending}>
        Terminar
      </button>
    </>
  ) : working && (
    <button
      type="button"
      className="stop"
      onClick={props.onStop}
      title={props.stopShortcut ? 'Parar (⌘⇧Esc)' : 'Parar (Esc duas vezes)'}
    >
      Parar
    </button>
  );
  const send = (
    <button type="submit" className="send" disabled={!written} aria-label="Enviar">
      <IconSend />
    </button>
  );

  return (
    <form
      ref={formRef}
      data-block
      className="bar"
      data-state={state}
      onTransitionEnd={growField}
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
      onKeyDown={(e) => {
        if (e.key !== 'Escape' || working || written || !(listening || open)) return;
        // O primeiro Esc fecha o campo. O seguinte, já na barra parada, esconde o app.
        e.nativeEvent.stopPropagation();
        dropVoice();
      }}
    >
      <div className="bar-row">
        <Mark size={24} bare live={state === 'work'} />
        {(state === 'work' || state === 'wait') && (
          <>
            {/* Também é alça: um toque abre o campo para corrigir. */}
            <div className="bar-phase">
              {phase}
            </div>
            {state === 'work' && !props.teaching && <Seconds since={props.phase} />}
          </>
        )}
        {state === 'listen' && !written && (
          <>
            <Wave />
            <span className="sr-only" role="status">
              Pode falar
            </span>
          </>
        )}
        <label htmlFor="goal" className="sr-only">
          {working ? 'Corrigir ou completar' : answering ? 'Sua resposta' : 'O que você quer fazer'}
        </label>
        <textarea
          id="goal"
          disabled={busyShowing}
          ref={inputRef}
          rows={1}
          value={text}
          onChange={(e) => {
            setVoiceNote(null);
            setText(e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              submit();
            }
          }}
          placeholder={
            state === 'rest'
              ? 'Pergunte ou peça'
              : working
                ? 'Corrija ou complete, se quiser'
                : answering
                  ? 'Escreva sua resposta'
                  : current.placeholder
          }
        />
        {state === 'listen' ? (
          <>
            <button type="button" className="tool" onClick={dropVoice} aria-label="Parar de ouvir" title="Parar de ouvir">
              <IconClose size={16} />
            </button>
            {send}
          </>
        ) : (
          <>
            {(state === 'rest' || state === 'write') && (
              <button
                type="button"
                className="tool"
                onClick={listen}
                disabled={!voiceRef.current.supported}
                aria-label="Falar"
                title={voiceRef.current.supported ? 'Falar' : 'A voz não está disponível neste sistema'}
              >
                <IconMic />
              </button>
            )}
            {state === 'write' && send}
            {(state === 'work' || state === 'wait') && stop}
          </>
        )}
      </div>

      {state === 'write' && voiceNote && (
        <p className="bar-note" role="alert">
          {voiceNote}
        </p>
      )}
      {state === 'write' && (
        <div className="bar-foot">
          {working ? (
            <>
              <span className="bar-foot-phase">{phase}</span>
              {stop}
            </>
          ) : (
            <>
              <div className="modes" role="radiogroup" aria-label="Como o OpenDive ajuda">
                {MODES.map((m) => (
                  <label key={m.id} className="mode" title={m.hint}>
                    <input
                      type="radio"
                      name="mode"
                      className="sr-only"
                      checked={m.id === mode}
                      onChange={() => props.onModeChange(m.id)}
                    />
                    {m.label}
                  </label>
                ))}
              </div>
              <button type="button" className="ai-chip" data-ready={props.aiReady} onClick={props.onOpenAi}>
                {props.aiReady ? props.aiName : `Configurar ${props.aiName}`}
              </button>
              <button type="button" className="tool" onClick={props.onTeach} aria-label="Ensinar uma tarefa" title="Ensinar uma tarefa">
                <IconTeach />
              </button>
              {props.canStartOver && (
                <button type="button" className="tool" onClick={props.onStartOver} aria-label="Nova conversa" title="Nova conversa">
                  <IconNew />
                </button>
              )}
              <button type="button" className="tool" onClick={props.onOpenSettings} aria-label="Ajustes" title="Ajustes">
                <IconGear />
              </button>
              <button type="button" className="tool" onClick={props.onHide} aria-label="Esconder" title="Esconder (⌘⇧Espaço traz de volta)">
                <IconHide />
              </button>
            </>
          )}
        </div>
      )}
    </form>
  );
}
