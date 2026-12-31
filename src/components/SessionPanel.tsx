import {
  actionPhrase,
  depthOf,
  fixTargetFor,
  isActive,
  type FixTarget,
  type SessionView,
} from '../lib/session';
import { ApprovalPanel } from './ApprovalPanel';
import { DiveProfile } from './DiveProfile';
import { IconClose } from './Icons';
import { StepsToggle } from './StepsToggle';

interface SessionPanelProps {
  session: SessionView;
  hasMarks: boolean;
  showSteps: boolean;
  onToggleSteps: () => void;
  onDecision: (requestId: string, approved: boolean) => void;
  onClearMarks: () => void;
  onDismiss: () => void;
  onFix: (target: FixTarget) => void;
}

const FIX_LABEL: Record<FixTarget, string> = {
  ai: 'Configurar a IA',
  permissions: 'Abrir permissões',
  safety: 'Ver o que está protegido',
};

const HEADLINE = {
  done: 'Pronto',
  stopped: 'Parei',
  blocked: 'Não olhei esta tela',
  error: 'Não consegui continuar',
} as const;

const lowerFirst = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

export function SessionPanel({
  session,
  hasMarks,
  showSteps,
  onToggleSteps,
  onDecision,
  onClearMarks,
  onDismiss,
  onFix,
}: SessionPanelProps) {
  const { status, steps, approval } = session;
  const fix = fixTargetFor(status, session.message);
  const blockedByPrivacy = status === 'blocked' && fix === 'safety';
  // Só mostrar não mergulha: um traço reto não diria nada.
  const showDive = status === 'running' || steps.some((s) => depthOf(s.action) > 0);

  return (
    <div className="panel" data-status={status}>
      {status === 'approval' && approval ? (
        <ApprovalPanel
          key={approval.requestId}
          request={approval}
          requestedBy={session.requestedBy}
          activeApp={session.activeApp}
          onDecision={onDecision}
        />
      ) : status === 'running' || status === 'approval' || status === 'idle' ? null : (
        <section className="result" role={status === 'done' ? 'status' : 'alert'}>
          <div className="result-head">
            {/* Numa pergunta da IA, a própria pergunta é o título. */}
            {status === 'question' ? (
              <p className="turn-tag">Sua vez</p>
            ) : (
              <h2>{status === 'blocked' && !blockedByPrivacy ? 'Bloqueei esta ação' : HEADLINE[status]}</h2>
            )}
            <StepsToggle count={steps.length} open={showSteps} onToggle={onToggleSteps} />
            <button type="button" className="quiet" onClick={onDismiss} aria-label="Fechar resultado">
              <IconClose />
            </button>
          </div>
          {status === 'question' ? (
            <h2>{session.message}</h2>
          ) : (
            <>
              <p className="result-goal">{session.goal}</p>
              <p className="result-text">{session.message}</p>
            </>
          )}
          {(fix || hasMarks) && (
            <div className="result-actions">
              {fix && (
                <button type="button" className="btn" onClick={() => onFix(fix)}>
                  {FIX_LABEL[fix]}
                </button>
              )}
              {hasMarks && (
                <button type="button" className="btn" onClick={onClearMarks}>
                  Limpar marcações da tela
                </button>
              )}
            </div>
          )}
        </section>
      )}

      {session.warnings.length > 0 && (
        <p className="warning" role="alert">
          Há um texto suspeito nesta tela tentando dar ordens à IA. A partir daqui, pergunto antes de cada ação.
        </p>
      )}

      {session.pictureWithheld && isActive(status) && (
        <p className="notice">
          Há um app protegido visível. Sigo sem ver a imagem da tela, só pelos nomes dos botões.
        </p>
      )}

      {showDive && status !== 'approval' && status !== 'question' && (
        <DiveProfile steps={steps} status={status} />
      )}

      {showSteps && steps.length > 0 && (
        <div id="steps" className="steps">
          <ol>
            {steps.map((step) => (
              <li key={step.number} data-state={step.state}>
                <span>
                  {step.state === 'stopped'
                    ? `Não terminei: ${lowerFirst(actionPhrase(step.action, false))}`
                    : actionPhrase(step.action, step.state === 'done')}
                </span>
                {/* Nas outras ações, o motor só repete a frase de cima. */}
                {step.output && depthOf(step.action) === 4 && <small>{step.output}</small>}
              </li>
            ))}
          </ol>
        </div>
      )}
    </div>
  );
}
