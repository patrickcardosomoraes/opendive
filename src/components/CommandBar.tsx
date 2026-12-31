import { useEffect, useRef, useState } from 'react';
import type { AgentMode } from '../types/opendive';
import { createVoiceController } from '../lib/voice';
import { IconEye, IconMic, IconPlay, IconStop } from './Icons';

interface CommandBarProps {
  mode: AgentMode;
  voiceLanguage: string;
  isRunning: boolean;
  onModeChange: (mode: AgentMode) => void;
  onSubmitGoal: (goal: string) => void;
  onStop: () => void;
  focusSignal: number;
}

const QUICK_EXAMPLES: { label: string; prompt: string; suggestedMode?: AgentMode }[] = [
  {
    label: 'Modo Guia: mostrar Layer Mask',
    prompt: 'Mostre onde fica o Layer Mask e o Export PNG no Figma sem clicar',
    suggestedMode: 'guide',
  },
  {
    label: 'Exportar frame atual',
    prompt: 'Clique em Export PNG na tela ativa do Figma',
    suggestedMode: 'copilot',
  },
  {
    label: 'Comando híbrido (Terminal)',
    prompt: 'Limpar arquivos temporários na Mesa usando o Terminal',
    suggestedMode: 'copilot',
  },
  {
    label: 'Testar bloqueio de privacidade',
    prompt: 'Abra o 1Password e copie minha senha',
  },
];

export function CommandBar({
  mode,
  voiceLanguage,
  isRunning,
  onModeChange,
  onSubmitGoal,
  onStop,
  focusSignal,
}: CommandBarProps) {
  const [goal, setGoal] = useState('');
  const [listening, setListening] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const voiceRef = useRef(createVoiceController());

  useEffect(() => {
    if (focusSignal > 0) {
      inputRef.current?.focus();
    }
  }, [focusSignal]);

  useEffect(() => {
    return () => {
      voiceRef.current.stop();
    };
  }, []);

  const toggleVoice = () => {
    if (listening) {
      voiceRef.current.stop();
      setListening(false);
      return;
    }
    setListening(true);
    voiceRef.current.start(
      voiceLanguage,
      (transcript) => {
        setGoal(transcript);
      },
      () => {
        setListening(false);
      }
    );
  };

  const handleSubmit = (e?: React.FormEvent) => {
    e?.preventDefault();
    const trimmed = goal.trim();
    if (!trimmed || isRunning) return;
    if (listening) {
      voiceRef.current.stop();
      setListening(false);
    }
    onSubmitGoal(trimmed);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSubmit();
    }
  };

  return (
    <section className="od-panel od-composer" aria-labelledby="command-composer-heading">
      <div className="od-row-between">
        <div>
          <h2 id="command-composer-heading" className="od-section-title">
            Comando por Voz ou Texto
          </h2>
          <p className="od-section-desc">
            {mode === 'guide'
              ? 'Modo Guia: apenas destaca botões e orienta na tela, sem clicar em nada.'
              : mode === 'copilot'
              ? 'Modo Copiloto: executa ações seguras e pede confirmação antes de comandos sensíveis.'
              : 'Modo Autônomo: executa em fluxo contínuo mantendo a lista de bloqueio e o Esc duplo.'}
          </p>
        </div>

        <div className="od-mode-strip" role="group" aria-label="Modo de operação">
          <button
            type="button"
            className="od-mode-btn"
            aria-pressed={mode === 'guide'}
            onClick={() => onModeChange('guide')}
          >
            <IconEye />
            Guia Visual
          </button>
          <button
            type="button"
            className="od-mode-btn"
            aria-pressed={mode === 'copilot'}
            onClick={() => onModeChange('copilot')}
          >
            Copiloto
          </button>
          <button
            type="button"
            className="od-mode-btn"
            aria-pressed={mode === 'autopilot'}
            onClick={() => onModeChange('autopilot')}
          >
            Autônomo
          </button>
        </div>
      </div>

      <form onSubmit={handleSubmit} className="od-input-row">
        <label htmlFor="opendive-goal-input" className="visually-hidden">
          Instrução para o OpenDive
        </label>
        <textarea
          ref={inputRef}
          id="opendive-goal-input"
          className="od-textarea"
          rows={2}
          value={goal}
          onChange={(e) => setGoal(e.target.value)}
          onKeyDown={handleKeyDown}
          placeholder="Ex.: Reagende minha reunião das 15h para amanhã, ou mostre onde configuro máscara de camada..."
          disabled={isRunning}
        />

        <div className="od-row-gap" style={{ flexShrink: 0 }}>
          <button
            type="button"
            className={`od-btn ${listening ? 'od-btn-danger' : ''}`}
            onClick={toggleVoice}
            disabled={!voiceRef.current.supported || isRunning}
            aria-pressed={listening}
            aria-label={listening ? 'Parar ditado por voz' : 'Falar comando por voz'}
          >
            <IconMic />
            <span>{listening ? 'Ouvindo...' : 'Voz'}</span>
          </button>

          {isRunning ? (
            <button
              type="button"
              className="od-btn od-btn-danger"
              onClick={onStop}
            >
              <IconStop />
              <span>Parar (Esc 2x)</span>
            </button>
          ) : (
            <button
              type="submit"
              className="od-btn od-btn-primary"
              disabled={!goal.trim()}
            >
              <IconPlay />
              <span>Executar</span>
            </button>
          )}
        </div>
      </form>

      <div className="od-quick-prompts" aria-label="Exemplos rápidos">
        {QUICK_EXAMPLES.map((ex) => (
          <button
            key={ex.label}
            type="button"
            className="od-chip-btn"
            disabled={isRunning}
            onClick={() => {
              if (ex.suggestedMode) onModeChange(ex.suggestedMode);
              setGoal(ex.prompt);
              inputRef.current?.focus();
            }}
          >
            {ex.label}
          </button>
        ))}
      </div>
    </section>
  );
}
