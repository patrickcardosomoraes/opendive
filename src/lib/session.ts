import type { AgentAction, Answer, ApprovalRequest, SessionEvent } from '../types/opendive';

export type SessionStatus = 'idle' | 'running' | 'approval' | 'question' | 'done' | 'stopped' | 'blocked' | 'error';

export interface StepItem {
  kind: 'step';
  id: string;
  number: number;
  action: AgentAction;
  /** 'asking' espera o sim: ainda não aconteceu e, com um não, some da conversa. */
  state: 'asking' | 'doing' | 'done' | 'stopped' | 'failed';
  output: string | null;
  byJev?: boolean;
}

export type ChatItem =
  /** 'during' é o que a pessoa escreveu no meio de uma tarefa, para corrigir. */
  | { kind: 'person'; id: string; text: string; from: string | null; during: boolean }
  | { kind: 'say'; id: string; text: string }
  | { kind: 'answer'; id: string; answer: Answer }
  | { kind: 'problem'; id: string; status: 'blocked' | 'error'; text: string }
  | { kind: 'notice'; id: string; text: string }
  | { kind: 'place'; id: string; app: string }
  | StepItem;

export interface Conversation {
  status: SessionStatus;
  items: ChatItem[];
  /** Conta as tarefas da conversa: separa as falas e os passos de uma e de outra. */
  task: number;
  /** Agente externo que pediu a tarefa. Vazio quando o pedido é da própria pessoa. */
  requestedBy: string | null;
  /** O que está acontecendo enquanto não há um passo em andamento. */
  phase: string;
  /** O app em que a tarefa está, quando ela segue atrás do que a pessoa usa. */
  place: string | null;
  approval: ApprovalRequest | null;
  lastAction: AgentAction | null;
  /** Notas que a pessoa fechou, pelo id do pedido. */
  closed: string[];
}

const LOOKING = 'Olhando a tela';
const READING = 'Lendo a página';

export const EMPTY_CONVERSATION: Conversation = {
  status: 'idle',
  items: [],
  task: 0,
  requestedBy: null,
  phase: LOOKING,
  place: null,
  approval: null,
  lastAction: null,
  closed: [],
};

export type ConversationInput =
  | SessionEvent
  | { kind: 'person_said'; text: string }
  | { kind: 'approval_answered'; approved: boolean }
  | { kind: 'start_failed'; message: string }
  | { kind: 'note_closed'; id: string }
  | { kind: 'cleared' };

export function isActive(status: SessionStatus): boolean {
  return status === 'running' || status === 'approval';
}

const SUSPICIOUS =
  'Há um texto suspeito nesta tela tentando dar ordens à IA. A partir daqui, pergunto antes de cada ação.';
const WITHHELD =
  'Há um app protegido visível. Sigo sem ver a imagem da tela, só pelos nomes dos botões.';

/** Acrescenta uma linha, ou troca a que já tem o mesmo id. */
function put(items: ChatItem[], item: ChatItem): ChatItem[] {
  const at = items.findIndex((i) => i.id === item.id);
  return at < 0 ? [...items, item] : items.with(at, item);
}

function endSteps(items: ChatItem[], state: StepItem['state']): ChatItem[] {
  return items
    .filter((i) => i.kind !== 'step' || i.state !== 'asking')
    .map((i) => (i.kind === 'step' && i.state === 'doing' ? { ...i, state } : i));
}

function moveStep(items: ChatItem[], from: StepItem['state'], to: StepItem['state']): ChatItem[] {
  return items.map((i) => (i.kind === 'step' && i.state === from ? { ...i, state: to } : i));
}

/** A última frase desde a última mensagem da pessoa. */
function lastSaid(items: ChatItem[]): string | null {
  const last = items.findLast((i) => i.kind === 'say' || i.kind === 'person');
  return last?.kind === 'say' ? last.text : null;
}

/**
 * Transforma os eventos do motor em uma conversa.
 * Depois de um evento final, tudo é ignorado até a próxima tarefa: o motor pode
 * mandar "stopped" duas vezes ou terminar um passo que já estava em curso.
 */
export function conversationReducer(state: Conversation, ev: ConversationInput): Conversation {
  if (ev.kind === 'cleared') return isActive(state.status) ? state : EMPTY_CONVERSATION;

  if (ev.kind === 'note_closed') return { ...state, closed: [...state.closed, ev.id] };

  const newId = `${state.task}-${state.items.length}`;

  // Aparece na hora, antes de o motor confirmar.
  if (ev.kind === 'person_said') {
    const item: ChatItem = { kind: 'person', id: `${newId}-p`, text: ev.text, from: null, during: isActive(state.status) };
    return { ...state, items: [...state.items, item] };
  }

  if (ev.kind === 'start_failed') {
    const item: ChatItem = { kind: 'problem', id: newId, status: 'error', text: ev.message };
    return { ...state, status: 'error', items: [...state.items, item] };
  }

  if (ev.kind === 'started') {
    const from = ev.requested_by ?? null;
    const asked = state.items.findLast((i) => i.kind === 'person');
    return {
      ...state,
      status: 'running',
      task: state.task + 1,
      requestedBy: from,
      phase: LOOKING,
      place: null,
      approval: null,
      lastAction: null,
      items:
        asked?.kind === 'person' && asked.text === ev.goal
          ? // Uma correção que chegou tarde demais vira um pedido próprio.
            put(state.items, { ...asked, during: false })
          : [...state.items, { kind: 'person', id: `${newId}-p`, text: ev.goal, from, during: false }],
    };
  }

  // Chega logo depois do fim, para a pessoa poder ver o que foi feito.
  if (ev.kind === 'worked_behind') {
    return { ...state, place: null, items: [...state.items, { kind: 'place', id: newId, app: ev.app }] };
  }

  if (!isActive(state.status)) return state;

  switch (ev.kind) {
    case 'perceived': {
      // Escrever outra coisa é um não ao que estava esperando.
      let items = endSteps(state.items, 'stopped');
      if (ev.injection_warnings.length > 0) {
        items = put(items, { kind: 'notice', id: `${state.task}-suspicious`, text: SUSPICIOUS });
      }
      if (ev.picture_withheld) {
        items = put(items, { kind: 'notice', id: `${state.task}-withheld`, text: WITHHELD });
      }
      // Daqui até a próxima ação, a tela já foi lida e a espera é pela IA.
      const phase = state.phase === READING ? 'Preparando a resposta' : 'Pensando';
      const known = ev.behind && ev.active_app && ev.active_app !== '?';
      return { ...state, status: 'running', approval: null, items, phase, place: known ? appName(ev.active_app) : null };
    }
    case 'saying': {
      const id = `${state.task}-say-${ev.turn}`;
      // Vazia, o motor retirou a frase: ela não era verdade ou não deu para ler.
      const items = ev.text
        ? put(state.items, { kind: 'say', id, text: ev.text })
        : state.items.filter((i) => i.id !== id);
      return { ...state, items };
    }
    case 'planned': {
      const next = { ...state, lastAction: ev.action };
      if (['done', 'ask_user', 'look'].includes(ev.action.type)) return next;
      const step: StepItem = {
        kind: 'step',
        id: `${state.task}-step-${ev.step}`,
        number: ev.step,
        action: ev.action,
        state: 'doing',
        output: null,
        byJev: ev.by_jev,
      };
      return { ...next, items: put(state.items, step) };
    }
    case 'approval_needed':
      return {
        ...state,
        status: 'approval',
        approval: ev.request,
        items: moveStep(state.items, 'doing', 'asking'),
      };
    case 'approval_answered':
      return {
        ...state,
        status: 'running',
        approval: null,
        items: ev.approved ? moveStep(state.items, 'asking', 'doing') : endSteps(state.items, 'stopped'),
      };
    case 'executed':
    case 'failed': {
      const id = `${state.task}-step-${ev.step}`;
      // O app mudou, e a tela só é lida de novo no próximo passo.
      const opened = ev.kind === 'executed' && state.lastAction;
      const place =
        !state.place || !opened || (opened.type !== 'open_app' && opened.type !== 'open_url')
          ? state.place
          : opened.type === 'open_app' ? appName(opened.app_name) : null;
      return {
        ...state,
        status: 'running',
        approval: null,
        place,
        phase: ev.kind === 'executed' && state.lastAction?.type === 'open_url' ? READING : 'Conferindo a tela',
        items: state.items.map((i) =>
          i.kind === 'step' && i.id === id
            ? ev.kind === 'executed'
              ? { ...i, state: 'done', output: ev.output }
              : { ...i, state: 'failed', output: ev.message }
            : i
        ),
      };
    }
    case 'completed': {
      let items = endSteps(state.items, 'done');
      if (lastSaid(items) !== ev.summary) items = [...items, { kind: 'say', id: newId, text: ev.summary }];
      if (ev.answer) items = [...items, { kind: 'answer', id: `${newId}-a`, answer: ev.answer }];
      return {
        ...state,
        // O motor encerra a rodada quando a IA pergunta algo; para a pessoa, ainda falta responder.
        status:
          state.lastAction?.type === 'ask_user' || ev.summary.trimEnd().endsWith('?')
            ? 'question'
            : 'done',
        approval: null,
        items,
      };
    }
    case 'stopped':
      return {
        ...state,
        status: 'stopped',
        approval: null,
        items: [...endSteps(state.items, 'stopped'), { kind: 'say', id: newId, text: ev.reason }],
      };
    case 'blocked':
    case 'error': {
      const text = ev.kind === 'blocked' ? ev.reason : ev.message;
      return {
        ...state,
        status: ev.kind,
        approval: null,
        items: [
          ...endSteps(state.items, 'stopped'),
          { kind: 'problem', id: newId, status: ev.kind, text },
        ],
      };
    }
    default:
      return state;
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

/** O site e, em uma página de busca, o que foi pesquisado. */
export function readAddress(raw: string): { site: string; search: string | null } {
  try {
    const url = new URL(raw);
    return {
      site: url.hostname.replace(/^www\./, ''),
      search: url.searchParams.get('q') ?? url.searchParams.get('search_query'),
    };
  } catch {
    return { site: short(raw), search: null };
  }
}

/** O nome do arquivo do app não é o que o Mac mostra em português. */
const APP_NAMES: Record<string, string> = {
  'activity monitor': 'Monitor de Atividade',
  books: 'Livros',
  calculator: 'Calculadora',
  calendar: 'Calendário',
  clock: 'Relógio',
  contacts: 'Contatos',
  dictionary: 'Dicionário',
  findmy: 'Buscar',
  maps: 'Mapas',
  messages: 'Mensagens',
  music: 'Música',
  notes: 'Notas',
  photos: 'Fotos',
  preview: 'Pré-Visualização',
  reminders: 'Lembretes',
  shortcuts: 'Atalhos',
  stocks: 'Bolsa',
  'system settings': 'Ajustes do Sistema',
  textedit: 'Editor de Texto',
  voicememos: 'Gravador',
  weather: 'Tempo',
};

export function appName(name: string): string {
  return APP_NAMES[name.toLowerCase()] ?? name;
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
      return `${done ? 'Abri' : 'Abrindo'} ${appName(action.app_name)}`;
    case 'open_url': {
      const { site, search } = readAddress(action.url);
      const where = action.app_name ? ` no ${action.app_name}` : '';
      return search
        ? `${done ? 'Pesquisei' : 'Pesquisando'} “${short(search)}”${where}`
        : `${done ? 'Abri' : 'Abrindo'} ${site}${where}`;
    }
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
    case 'look':
      return done ? 'Olhei a tela' : 'Olhando a tela';
    case 'ask_user':
      return 'Pergunta para você';
    case 'done':
      return 'Tarefa concluída';
  }
}

export interface ApprovalText {
  /** Vem do que a ação faz, não do que a IA diz dela. */
  question: string;
  confirm: string;
  /** Conteúdo exato do que vai rodar. */
  exact: string | null;
  /** O que a IA diz sobre a ação, sempre apresentado como fala dela. */
  claim: string | null;
}

export function approvalText({ action, object, app, needsScreen }: ApprovalRequest): ApprovalText {
  if (needsScreen) {
    return { question: `Trazer ${appName(app)} para a frente?`, confirm: 'Pode trazer', exact: null, claim: null };
  }
  const where = object ? ` em “${short(object, 40)}”` : '';
  switch (action.type) {
    case 'run_shell':
      return {
        question: 'Rodar um comando no Terminal?',
        confirm: 'Rodar',
        exact: action.command,
        claim: action.summary,
      };
    case 'run_applescript':
      return {
        question: 'Rodar um script no seu Mac?',
        confirm: 'Rodar',
        exact: action.script,
        claim: action.summary,
      };
    case 'open_url':
      return {
        question: `Abrir uma página de ${readAddress(action.url).site}?`,
        confirm: 'Abrir',
        exact: action.url,
        claim: null,
      };
    case 'open_app':
      return { question: `Abrir ${short(appName(action.app_name))}?`, confirm: 'Abrir', exact: null, claim: null };
    case 'click':
      return {
        question: action.target_label
          ? `Clicar em “${short(action.target_label)}”${where}?`
          : `Clicar neste ponto${where || ' da tela'}?`,
        confirm: 'Clicar',
        exact: null,
        claim: null,
      };
    case 'type_text':
      return {
        question: action.press_enter ? `Digitar este texto${where} e apertar Enter?` : `Digitar este texto${where}?`,
        confirm: 'Digitar',
        exact: action.text,
        claim: null,
      };
    case 'press_hotkey':
      return {
        question: `Usar o atalho ${formatKeys(action.keys)}${where}?`,
        confirm: 'Usar',
        exact: null,
        claim: null,
      };
    default:
      return { question: `${actionPhrase(action, false)}. Pode ser?`, confirm: 'Pode', exact: null, claim: null };
  }
}

export type FixTarget = 'ai' | 'permissions' | 'safety';

/** Tela que resolve o problema descrito na mensagem do motor, quando existe uma. */
export function fixTargetFor(status: 'blocked' | 'error', message: string): FixTarget | null {
  // O detalhe é do programa, e as palavras dele não dizem qual tela resolve.
  const text = message.split(' Detalhe: ')[0].toLowerCase();
  if (status === 'blocked') return text.includes('privacidade') ? 'safety' : null;
  if (text.includes('acessibilidade') || text.includes('gravação de tela')) return 'permissions';
  if (/chave de api|login|em ajustes|ia local|abrir o programa/.test(text)) return 'ai';
  return null;
}
