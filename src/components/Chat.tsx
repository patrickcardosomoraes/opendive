import { useLayoutEffect, useRef, useState } from 'react';
import {
  actionPhrase,
  fixTargetFor,
  waitingPhrase,
  type ChatItem,
  type Conversation,
  type FixTarget,
  type StepItem,
} from '../lib/session';
import { ApprovalCard } from './ApprovalCard';
import { IconCheck, IconClose, IconNew, Mark } from './Icons';

interface ChatProps {
  chat: Conversation;
  hasMarks: boolean;
  onDecision: (requestId: string, approved: boolean) => void;
  onClearMarks: () => void;
  onClear: () => void;
  onFix: (target: FixTarget) => void;
}

const FIX_LABEL: Record<FixTarget, string> = {
  ai: 'Configurar a IA',
  permissions: 'Abrir permissões',
  safety: 'Ver o que está protegido',
};

const lowerFirst = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

type Block = { kind: 'steps'; id: string; steps: StepItem[] } | Exclude<ChatItem, StepItem>;

/** Passos seguidos viram um grupo só. */
function toBlocks(items: ChatItem[]): Block[] {
  const blocks: Block[] = [];
  for (const item of items) {
    if (item.kind !== 'step') {
      blocks.push(item);
      continue;
    }
    const last = blocks.at(-1);
    if (last?.kind === 'steps') last.steps.push(item);
    else blocks.push({ kind: 'steps', id: item.id, steps: [item] });
  }
  return blocks;
}

function stepText(step: StepItem): string {
  if (step.state === 'done') return actionPhrase(step.action, true);
  if (step.state === 'doing') return actionPhrase(step.action, false);
  const phrase = lowerFirst(actionPhrase(step.action, false));
  return step.state === 'failed' ? `Não deu certo: ${phrase}` : `Não terminei: ${phrase}`;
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
        {/* Nas outras ações, o motor só repete a frase de cima. */}
        {step.output && (isCommand || step.state === 'failed') && <small>{step.output}</small>}
      </span>
    </li>
  );
}

/** Enquanto trabalha, mostra os últimos passos. Depois, eles se recolhem em uma linha. */
function Steps({ steps, live }: { steps: StepItem[]; live: boolean }) {
  const [open, setOpen] = useState(false);
  const folds = steps.length > 2;
  const hidden = folds && !open ? (live ? steps.length - 2 : steps.length) : 0;
  return (
    <div className="steps">
      {folds && (
        <button type="button" className="steps-more" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? 'Recolher passos' : live ? `Mais ${hidden} antes` : `${steps.length} passos`}
        </button>
      )}
      <ol>
        {steps.slice(hidden).map((step) => (
          <Step key={step.id} step={step} />
        ))}
      </ol>
    </div>
  );
}

export function Chat({ chat, hasMarks, onDecision, onClearMarks, onClear, onFix }: ChatProps) {
  const { status, items, approval } = chat;
  const listRef = useRef<HTMLDivElement>(null);
  const blocks = toBlocks(items);
  const running = status === 'running';
  const last = items.at(-1);
  // Um passo em andamento já diz o que está acontecendo.
  const isWaiting = running && !(last?.kind === 'step' && last.state === 'doing');

  useLayoutEffect(() => {
    const list = listRef.current;
    if (list) list.scrollTop = list.scrollHeight;
  }, [items, approval, isWaiting]);

  return (
    <div className="chat" data-status={status}>
      <div className="chat-head">
        <Mark size={22} live={running} />
        <span role="status">
          {running ? 'Trabalhando' : status === 'approval' || status === 'question' ? 'Sua vez' : 'OpenDive'}
        </span>
        {!running && status !== 'approval' && (
          <button type="button" className="quiet" onClick={onClear} aria-label="Nova conversa" title="Nova conversa">
            <IconNew />
          </button>
        )}
      </div>

      <div className="chat-list" ref={listRef} role="log" aria-label="Conversa">
        {blocks.map((block, i) => {
          switch (block.kind) {
            case 'person':
              return (
                <div key={block.id} className="person">
                  {block.from && <small>{block.from}</small>}
                  <p data-text>{block.text}</p>
                </div>
              );
            case 'say':
              return (
                <p key={block.id} className="say">
                  <span data-text>{block.text}</span>
                </p>
              );
            case 'notice':
              return (
                <p key={block.id} className="chat-notice">
                  {block.text}
                </p>
              );
            case 'problem': {
              const fix = fixTargetFor(block.status, block.text);
              return (
                <div key={block.id} className="problem" role="alert">
                  <p data-text>{block.text}</p>
                  {fix && (
                    <button type="button" className="btn btn-small" onClick={() => onFix(fix)}>
                      {FIX_LABEL[fix]}
                    </button>
                  )}
                </div>
              );
            }
            case 'steps':
              return <Steps key={block.id} steps={block.steps} live={running && i === blocks.length - 1} />;
          }
        })}

        {isWaiting && <p className="waiting">{waitingPhrase(chat)}</p>}

        {approval && status === 'approval' && (
          <ApprovalCard
            key={approval.requestId}
            request={approval}
            requestedBy={chat.requestedBy}
            activeApp={chat.activeApp}
            onDecision={onDecision}
          />
        )}

        {hasMarks && !running && status !== 'approval' && (
          <button type="button" className="btn btn-small chat-clear" onClick={onClearMarks}>
            Limpar marcações da tela
          </button>
        )}
      </div>
    </div>
  );
}
