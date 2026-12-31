import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import {
  actionPhrase,
  fixTargetFor,
  isActive,
  type ChatItem,
  type Conversation,
  type FixTarget,
  type StepItem,
} from '../lib/session';
import { ApprovalCard } from './ApprovalCard';
import { IconCheck, IconClose } from './Icons';

interface ChatProps {
  chat: Conversation;
  hasMarks: boolean;
  onDecision: (requestId: string, approved: boolean) => void;
  onClearMarks: () => void;
  onFix: (target: FixTarget) => void;
}

const FIX_LABEL: Record<FixTarget, string> = {
  ai: 'Configurar a IA',
  permissions: 'Abrir permissões',
  safety: 'Ver o que está protegido',
};

const lowerFirst = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

/** O motor escreve o que o programa disse depois de "Detalhe:". */
function splitDetail(text: string): [string, string | null] {
  const at = text.indexOf(' Detalhe: ');
  return at < 0 ? [text, null] : [text.slice(0, at), text.slice(at + ' Detalhe: '.length)];
}

/** Segundos só quando a espera já se nota. Antes disso, o número seria ruído. */
const SHOW_SECONDS_AFTER = 4;

function Waiting({ phase }: { phase: string }) {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    setSeconds(0);
    const timer = setInterval(() => setSeconds((s) => s + 1), 1000);
    return () => clearInterval(timer);
  }, [phase]);
  return (
    <p className="waiting">
      {phase}
      {seconds >= SHOW_SECONDS_AFTER && <span aria-hidden="true"> · {seconds} s</span>}
    </p>
  );
}

type Block =
  /** Uma frase do OpenDive com os passos que ela explica. */
  { kind: 'turn'; id: string; say: string | null; steps: StepItem[] } | Exclude<ChatItem, StepItem | { kind: 'say' }>;

function toBlocks(items: ChatItem[]): Block[] {
  const blocks: Block[] = [];
  for (const item of items) {
    const last = blocks.at(-1);
    if (item.kind === 'say') blocks.push({ kind: 'turn', id: item.id, say: item.text, steps: [] });
    else if (item.kind !== 'step') blocks.push(item);
    else if (last?.kind === 'turn') last.steps.push(item);
    else blocks.push({ kind: 'turn', id: item.id, say: null, steps: [item] });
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

/** Os passos aparecem enquanto acontecem. Depois, se recolhem ao lado da frase. */
function TurnBlock({ say, steps, live }: { say: string | null; steps: StepItem[]; live: boolean }) {
  const [open, setOpen] = useState(false);
  // O que espera o sim aparece no cartão de autorização.
  const ready = steps.filter((s) => s.state !== 'asking');
  const shown = live || open ? ready : ready.filter((s) => s.state !== 'done');
  const canOpen = !live && ready.some((s) => s.state === 'done');
  return (
    <div className="turn">
      {(say || canOpen) && (
        <p>
          {say && <span data-text>{say}</span>}{' '}
          {canOpen && (
            <button type="button" className="turn-steps" aria-expanded={open} onClick={() => setOpen(!open)}>
              {ready.length === 1 ? '1 passo' : `${ready.length} passos`}
            </button>
          )}
        </p>
      )}
      {shown.length > 0 && (
        <ol className="steps">
          {shown.map((step) => (
            <Step key={step.id} step={step} />
          ))}
        </ol>
      )}
    </div>
  );
}

export function Chat({ chat, hasMarks, onDecision, onClearMarks, onFix }: ChatProps) {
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
            case 'turn':
              return (
                <TurnBlock
                  key={block.id}
                  say={block.say}
                  steps={block.steps}
                  live={isActive(status) && i === blocks.length - 1}
                />
              );
            case 'answer':
              return (
                <div key={block.id} className="answer">
                  <strong data-text>{block.answer.headline}</strong>
                  {block.answer.detail && <p data-text>{block.answer.detail}</p>}
                  {block.answer.source && <small data-text>Fonte: {block.answer.source}</small>}
                </div>
              );
            case 'notice':
              return (
                <p key={block.id} className="chat-notice">
                  {block.text}
                </p>
              );
            case 'problem': {
              const fix = fixTargetFor(block.status, block.text);
              const [text, detail] = splitDetail(block.text);
              return (
                <div key={block.id} className="problem" role="alert">
                  <div>
                    <p data-text>{text}</p>
                    {detail && (
                      <details>
                        <summary>Ver detalhe técnico</summary>
                        <pre data-text>{detail}</pre>
                      </details>
                    )}
                  </div>
                  {fix && (
                    <button type="button" className="btn btn-small" onClick={() => onFix(fix)}>
                      {FIX_LABEL[fix]}
                    </button>
                  )}
                </div>
              );
            }
          }
        })}

        {isWaiting && <Waiting phase={chat.phase} />}

        {approval && status === 'approval' && (
          <ApprovalCard
            key={approval.requestId}
            request={approval}
            requestedBy={chat.requestedBy}
            onDecision={onDecision}
          />
        )}

        {hasMarks && !running && status !== 'approval' && (
          <button type="button" className="btn btn-small chat-clear" onClick={onClearMarks}>
            Limpar marcações da tela
          </button>
        )}
      </div>
  );
}
