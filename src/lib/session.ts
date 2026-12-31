import type { AgentAction, AgentMode, ApprovalRequest, SessionEvent } from '../types/opendive';

export type SessionStatus =
  | 'idle'
  | 'running'
  | 'approval'
  | 'question'
  | 'done'
  | 'stopped'
  | 'blocked'
  | 'error';

export interface SessionStep {
  number: number;
  action: AgentAction;
  state: 'doing' | 'done' | 'stopped';
  output: string | null;
}

export interface SessionView {
  status: SessionStatus;
  goal: string;
  mode: AgentMode;
  providerName: string;
  /** Agente externo que pediu a tarefa (etapa do MCP). Vazio quando o pedido é da própria pessoa. */
  requestedBy: string | null;
  activeApp: string | null;
  thought: string | null;
  steps: SessionStep[];
  warnings: string[];
  pictureWithheld: boolean;
  approval: ApprovalRequest | null;
  message: string | null;
  lastAction: AgentAction | null;
}

export const EMPTY_SESSION: SessionView = {
  status: 'idle',
  goal: '',
  mode: 'copilot',
  providerName: '',
  requestedBy: null,
  activeApp: null,
  thought: null,
  steps: [],
  warnings: [],
  pictureWithheld: false,
  approval: null,
  message: null,
  lastAction: null,
};

export type SessionInput =
  | SessionEvent
  | { kind: 'approval_answered' }
  | { kind: 'start_failed'; goal: string; message: string }
  | { kind: 'dismissed' };

export function isActive(status: SessionStatus): boolean {
  return status === 'running' || status === 'approval';
}

function closeSteps(steps: SessionStep[]): SessionStep[] {
  return steps.map((s) => (s.state === 'doing' ? { ...s, state: 'stopped' } : s));
}

/**
 * Traduz o fluxo de eventos do motor em uma única visão da tarefa.
 * Depois de um evento final, tudo é ignorado até a próxima tarefa: o motor pode
 * mandar "stopped" duas vezes ou terminar um passo que já estava em curso.
 */
export function sessionReducer(state: SessionView, ev: SessionInput): SessionView {
  if (ev.kind === 'dismissed') return isActive(state.status) ? state : EMPTY_SESSION;

  if (ev.kind === 'start_failed') {
    return { ...EMPTY_SESSION, status: 'error', goal: ev.goal, message: ev.message };
  }

  if (ev.kind === 'started') {
    return {
      ...EMPTY_SESSION,
      status: 'running',
      goal: ev.goal.split('\n')[0],
      mode: ev.mode,
      providerName: ev.provider_name,
      requestedBy: ev.requested_by ?? null,
    };
  }

  if (!isActive(state.status)) return state;

  switch (ev.kind) {
    case 'perceived':
      return {
        ...state,
        activeApp: ev.active_app,
        pictureWithheld: ev.picture_withheld ?? false,
        warnings: [...new Set([...state.warnings, ...ev.injection_warnings])],
      };
    case 'planned': {
      const isFinal = ev.action.type === 'done' || ev.action.type === 'ask_user';
      return {
        ...state,
        thought: ev.thought,
        lastAction: ev.action,
        steps: isFinal
          ? state.steps
          : [...state.steps, { number: ev.step, action: ev.action, state: 'doing', output: null }],
      };
    }
    case 'approval_needed':
      return { ...state, status: 'approval', approval: ev.request };
    case 'approval_answered':
      return { ...state, status: 'running', approval: null };
    case 'executed':
      return {
        ...state,
        status: 'running',
        approval: null,
        steps: state.steps.map((s) =>
          s.number === ev.step ? { ...s, state: 'done', output: ev.output } : s
        ),
      };
    case 'completed':
      return {
        ...state,
        // O motor encerra a rodada quando a IA pergunta algo; para a pessoa, ainda falta responder.
        status: state.lastAction?.type === 'ask_user' ? 'question' : 'done',
        approval: null,
        message: ev.summary,
        steps: state.steps.map((s) => (s.state === 'doing' ? { ...s, state: 'done' } : s)),
      };
    case 'stopped':
    case 'blocked':
      return {
        ...state,
        status: ev.kind,
        approval: null,
        message: ev.reason,
        steps: closeSteps(state.steps),
      };
    case 'error':
      return {
        ...state,
        status: 'error',
        approval: null,
        message: ev.message,
        steps: closeSteps(state.steps),
      };
    default:
      return state;
  }
}

/** Junta a resposta ao pedido original, porque cada rodada do motor começa sem memória da anterior. */
export function goalWithAnswer(goal: string, question: string, answer: string): string {
  return `${goal}\n\nVocê me perguntou: ${question}\nMinha resposta: ${answer}`;
}

/** 0 a 4: quanto a ação mexe no Mac. É o que o traço de mergulho desenha. */
export function depthOf(action: AgentAction): number {
  switch (action.type) {
    case 'open_app':
    case 'scroll':
      return 1;
    case 'click':
      return 2;
    case 'type_text':
    case 'press_hotkey':
      return 3;
    case 'run_applescript':
    case 'run_shell':
      return 4;
    default:
      return 0;
  }
}

const KEY_SYMBOLS: Record<string, string> = {
  cmd: '⌘',
  command: '⌘',
  meta: '⌘',
  shift: '⇧',
  alt: '⌥',
  option: '⌥',
  opt: '⌥',
  ctrl: '⌃',
  control: '⌃',
  enter: '↩',
  return: '↩',
  escape: 'Esc',
  esc: 'Esc',
  delete: '⌫',
  backspace: '⌫',
  space: 'Espaço',
  tab: 'Tab',
  up: '↑',
  down: '↓',
  left: '←',
  right: '→',
};

export function formatKeys(keys: string[]): string {
  return keys.map((k) => KEY_SYMBOLS[k.toLowerCase()] ?? k.toUpperCase()).join(' ');
}

function short(text: string, max = 60): string {
  const line = text.replace(/\s+/g, ' ').trim();
  return line.length > max ? `${line.slice(0, max - 1)}…` : line;
}

/** Frase da ação, no gerúndio enquanto acontece e no passado depois. */
export function actionPhrase(action: AgentAction, done: boolean): string {
  switch (action.type) {
    case 'click': {
      const verb = (action.clicks ?? 1) >= 2 ? 'duas vezes ' : '';
      const target = action.target_label ? `em “${short(action.target_label)}”` : 'na tela';
      return `${done ? 'Cliquei' : 'Clicando'} ${verb}${target}`;
    }
    case 'type_text':
      return `${done ? 'Digitei' : 'Digitando'} “${short(action.text)}”${
        action.press_enter ? ' e Enter' : ''
      }`;
    case 'press_hotkey':
      return `${done ? 'Usei' : 'Usando'} o atalho ${formatKeys(action.keys)}`;
    case 'scroll':
      return `${done ? 'Rolei' : 'Rolando'} a tela para ${action.delta_y < 0 ? 'baixo' : 'cima'}`;
    case 'open_app':
      return `${done ? 'Abri' : 'Abrindo'} ${action.app_name}`;
    case 'run_applescript':
      return `${done ? 'Rodei um script' : 'Rodando um script'}: ${short(action.summary)}`;
    case 'run_shell':
      return `${done ? 'Rodei no Terminal' : 'Rodando no Terminal'}: ${short(action.summary)}`;
    case 'annotate_overlay': {
      const n = action.annotations.length;
      return `${done ? 'Marquei' : 'Marcando'} ${n} ${n === 1 ? 'ponto' : 'pontos'} na tela`;
    }
    case 'clear_overlay':
      return done ? 'Limpei as marcações' : 'Limpando as marcações';
    case 'wait':
      return done ? 'Esperei a tela carregar' : 'Esperando a tela carregar';
    case 'ask_user':
      return 'Pergunta para você';
    case 'done':
      return 'Tarefa concluída';
  }
}

/** O que está acontecendo agora, em uma linha. */
export function currentPhrase(session: SessionView): string {
  if (session.status === 'approval') return 'Parei aqui e espero você';
  const last = session.steps.at(-1);
  if (last?.state === 'doing') return actionPhrase(last.action, false);
  if (last) return 'Decidindo o próximo passo';
  return session.activeApp ? `Olhando a tela do ${session.activeApp}` : 'Olhando a sua tela';
}

export interface ApprovalText {
  question: string;
  /** Conteúdo exato do que vai rodar. Nunca o resumo escrito pela IA. */
  exact: string | null;
  summary: string | null;
}

export function approvalText(request: ApprovalRequest): ApprovalText {
  const { action } = request;
  switch (action.type) {
    case 'run_shell':
      return {
        question: 'Posso rodar este comando no Terminal?',
        exact: action.command,
        summary: action.summary,
      };
    case 'run_applescript':
      return {
        question: 'Posso rodar este script no seu Mac?',
        exact: action.script,
        summary: action.summary,
      };
    case 'click':
      return {
        question: action.target_label
          ? `Posso clicar em “${short(action.target_label)}”?`
          : 'Posso clicar neste ponto da tela?',
        exact: null,
        summary: request.reason,
      };
    case 'type_text':
      return {
        question: action.press_enter ? 'Posso digitar e enviar este texto?' : 'Posso digitar este texto?',
        exact: action.text,
        summary: null,
      };
    case 'press_hotkey':
      return {
        question: `Posso usar o atalho ${formatKeys(action.keys)}?`,
        exact: null,
        summary: request.reason,
      };
    default:
      return { question: 'Posso fazer isto?', exact: null, summary: request.reason };
  }
}

export type FixTarget = 'ai' | 'permissions' | 'safety';

/** Tela que resolve o problema descrito na mensagem do motor, quando existe uma. */
export function fixTargetFor(status: SessionStatus, message: string | null): FixTarget | null {
  const text = (message ?? '').toLowerCase();
  if (status === 'blocked') return text.includes('privacidade') ? 'safety' : null;
  if (status !== 'error') return null;
  if (text.includes('acessibilidade') || text.includes('gravação de tela')) return 'permissions';
  if (/chave de api|login|em ajustes|ia local|abrir o programa/.test(text)) return 'ai';
  return null;
}
