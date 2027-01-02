import { useState, type ReactNode } from 'react';
import { exchangesOf, hasContent, noteText, splitDetail, stepText, type Exchange } from '../lib/notes';
import { appName, fixTargetFor, type Conversation, type FixTarget, type StepItem } from '../lib/session';
import { IconCheck, IconClose } from './Icons';

const FIX_LABEL: Record<FixTarget, string> = {
  ai: 'Configurar a IA',
  permissions: 'Abrir permissões',
  safety: 'Ver o que está protegido',
};

/** Recolhidas abaixo da mais nova. As mais antigas ficam no histórico, em Ajustes. */
const FOLDED_AT_MOST = 3;
/** Acima disto, a nota mostra o começo e espera a pessoa pedir o resto. */
const LONG = 150;

/** Uma nota pendurada na barra, ou na nota de cima, por um fio. */
export function Note({ children, className = '', ...rest }: { children: ReactNode; className?: string } & React.HTMLAttributes<HTMLElement>) {
  return (
    <div className="drop">
      <i className="cord" />
      <article data-block className={`note ${className}`} {...rest}>
        {children}
      </article>
    </div>
  );
}

function CloseNote({ label, onClose }: { label: string; onClose: () => void }) {
  return (
    <button type="button" className="note-close" onClick={onClose} aria-label={`Fechar a nota ${label}`} title="Fechar">
      <IconClose size={14} />
    </button>
  );
}

function Step({ step }: { step: StepItem }) {
  const isCommand = step.action.type === 'run_shell' || step.action.type === 'run_applescript';
  return (
    <li data-state={step.state}>
      <span className="step-dot">
        {step.state === 'done' && <IconCheck size={12} />}
        {(step.state === 'failed' || step.state === 'stopped') && <IconClose size={12} />}
      </span>
      <span className="step-text">
        {stepText(step)}
        {step.byJev && (
          <span className="step-by" title="Foi o Jev que escolheu este botão">
            Jev<span className="sr-only"> escolheu</span>
          </span>
        )}
        {/* Nas outras ações, o motor só repete a frase de cima. */}
        {step.output && (isCommand || step.state === 'failed') && <small>{step.output}</small>}
      </span>
    </li>
  );
}

/** Um número ou um nome curto merece ser lido de longe. */
const titleSize = (title: string) => (title.length <= 17 ? 'big' : title.length <= 28 ? 'mid' : 'text');
/** Uma conta é uma resposta, mesmo quando vem só como frase. */
const isSum = (title: string) => /^[\d.,\s×÷+−=-]+$/.test(title);

interface OpenNoteProps {
  exchange: Exchange;
  onClose: () => void;
  onFold?: () => void;
  onFix: (target: FixTarget) => void;
  onRetry: (request: string) => void;
  /** Só a última tarefa sabe qual app trazer para a frente. */
  onShow?: () => void;
}

function OpenNote({ exchange: e, onClose, onFold, onFix, onRetry, onShow }: OpenNoteProps) {
  const [whole, setWhole] = useState(false);
  const [showSteps, setShowSteps] = useState(false);
  const { title, body } = noteText(e);
  const isLong = body.length > LONG;
  const detail = e.problem && splitDetail(e.problem.text)[1];
  const fix = e.problem && fixTargetFor(e.problem.status, e.problem.text);
  const ready = e.steps.filter((s) => s.state === 'done' || s.state === 'failed' || s.state === 'stopped');
  const steps = showSteps ? ready : ready.filter((s) => s.state !== 'done');
  const label = title || e.request;

  return (
    <Note role={e.problem ? 'alert' : undefined} data-kind={e.problem ? 'problem' : e.answer ? 'answer' : undefined}>
      {!e.live && <CloseNote label={label} onClose={onClose} />}
      {e.from && <p className="note-from">Pedido do {e.from}</p>}
      {title && (
        <h2 className="note-title" data-size={e.answer || isSum(title) ? titleSize(title) : 'text'} data-text>
          {title}
        </h2>
      )}
      {body && (
        <p className="note-body" data-cut={isLong && !whole} data-lead={!title} data-text>
          {body}
        </p>
      )}
      {e.during.map((text, i) => (
        <p key={i} className="note-during">
          Você: <span data-text>{text}</span>
        </p>
      ))}
      {e.notices.map((text) => (
        <p key={text} className="note-notice">
          {text}
        </p>
      ))}
      {steps.length > 0 && (
        <ol className="steps">
          {steps.map((step) => (
            <Step key={step.id} step={step} />
          ))}
        </ol>
      )}
      {detail && (
        <details>
          <summary>Ver detalhe técnico</summary>
          <pre data-text>{detail}</pre>
        </details>
      )}
      <footer className="note-foot">
        {isLong && (
          <button type="button" className="link" aria-expanded={whole} onClick={() => setWhole(!whole)}>
            {whole ? 'Mostrar menos' : 'Abrir a resposta'}
          </button>
        )}
        {fix && (
          <button type="button" className="link" onClick={() => onFix(fix)}>
            {FIX_LABEL[fix]}
          </button>
        )}
        {onShow && e.place && !e.live && (
          <button type="button" className="link" onClick={onShow}>
            Ver {appName(e.place)}
          </button>
        )}
        {e.problem?.status === 'error' && !fix && e.request && !e.live && (
          <button type="button" className="link" onClick={() => onRetry(e.request)}>
            Tentar de novo
          </button>
        )}
        {e.answer?.source && <span data-text>Fonte: {e.answer.source}</span>}
        {!e.live && ready.some((s) => s.state === 'done') && (
          <button type="button" className="note-steps" aria-expanded={showSteps} onClick={() => setShowSteps(!showSteps)}>
            {ready.length === 1 ? '1 passo' : `${ready.length} passos`}
          </button>
        )}
        {onFold && (
          <button type="button" className="note-steps" onClick={onFold}>
            Recolher
          </button>
        )}
      </footer>
    </Note>
  );
}

function FoldedNote({ exchange, onOpen, onClose }: { exchange: Exchange; onOpen: () => void; onClose: () => void }) {
  const { title, body } = noteText(exchange);
  const name = title || body || exchange.request;
  return (
    <Note className="strip">
      <button type="button" className="strip-open" onClick={onOpen} aria-label={`Abrir a nota ${name}`}>
        <b>{name}</b>
        {/* Um nome comprido já diz do que se trata. */}
        {name !== exchange.request && name.length <= 24 && <span>{exchange.request}</span>}
      </button>
      <CloseNote label={name} onClose={onClose} />
    </Note>
  );
}

interface NotesProps {
  chat: Conversation;
  hasMarks: boolean;
  onClose: (id: string) => void;
  onClearMarks: () => void;
  onFix: (target: FixTarget) => void;
  onRetry: (request: string) => void;
  onShow: () => void;
}

export function Notes({ chat, hasMarks, onClose, onClearMarks, onFix, onRetry, onShow }: NotesProps) {
  // A pessoa abre e recolhe à vontade. Sem escolha dela, só a do pedido atual fica aberta.
  const [chosen, setChosen] = useState<Record<string, 'open' | 'folded'>>({});
  const all = exchangesOf(chat);
  const newest = all[0]?.id;
  const notes = all
    .filter((e) => hasContent(e) && !chat.closed.includes(e.id))
    // Durante uma autorização, a atenção é dela: a nota da tarefa volta em seguida.
    .filter((e) => !(e.live && chat.status === 'approval'))
    .slice(0, FOLDED_AT_MOST + 1);
  const marks = hasMarks && chat.status !== 'running' && chat.status !== 'approval';
  if (notes.length === 0 && !marks) return null;

  return (
    <div className="notes" role="log" aria-label="Notas">
      {marks && (
        <Note className="strip">
          <button type="button" className="strip-open" onClick={onClearMarks}>
            <b>Limpar marcações da tela</b>
          </button>
        </Note>
      )}
      {notes.map((e) => {
        const open = (chosen[e.id] ?? (e.id === newest ? 'open' : 'folded')) === 'open';
        const close = () => onClose(e.id);
        return open ? (
          <OpenNote
            key={e.id}
            exchange={e}
            onClose={close}
            onFold={e.id !== newest ? () => setChosen({ ...chosen, [e.id]: 'folded' }) : undefined}
            onFix={onFix}
            onRetry={onRetry}
            onShow={e.id === newest ? onShow : undefined}
          />
        ) : (
          <FoldedNote
            key={e.id}
            exchange={e}
            onOpen={() => setChosen({ ...chosen, [e.id]: 'open' })}
            onClose={close}
          />
        );
      })}
    </div>
  );
}
