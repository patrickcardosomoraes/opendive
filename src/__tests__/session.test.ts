import { describe, expect, it } from 'vitest';
import {
  EMPTY_CONVERSATION,
  actionPhrase,
  approvalText,
  conversationReducer,
  fixTargetFor,
  readAddress,
  type Conversation,
  type ConversationInput,
} from '../lib/session';
import type { AgentAction, ApprovalRequest, SessionEvent } from '../types/opendive';

const play = (from: Conversation, ...events: ConversationInput[]) =>
  events.reduce(conversationReducer, from);
const run = (...events: ConversationInput[]) => play(EMPTY_CONVERSATION, ...events);

const started = (goal = 'Organizar a Mesa'): SessionEvent => ({
  kind: 'started',
  session_id: 's',
  goal,
  mode: 'copilot',
  provider_name: 'Claude',
});
const planned = (step: number, action: AgentAction): SessionEvent => ({
  kind: 'planned',
  step,
  thought: '',
  action_summary: '',
  action,
});
const executed = (step: number, output = ''): SessionEvent => ({
  kind: 'executed',
  step,
  action_summary: '',
  output,
});
const shell: AgentAction = { type: 'run_shell', command: 'du -sh *', summary: 'Ver tamanhos' };
const request = (action: AgentAction): ApprovalRequest => ({
  requestId: 'r',
  reason: '',
  riskLevel: 'high',
  irreversible: false,
  app: '',
  object: null,
  askedOnScreen: null,
  actionSummary: 'inofensivo',
  action,
});
const lines = (c: Conversation) =>
  c.items.map((i) => {
    if (i.kind === 'step') return `passo ${i.state}`;
    if (i.kind === 'place') return `em ${i.app}`;
    return i.kind === 'answer' ? `resposta: ${i.answer.headline}` : `${i.kind}: ${i.text}`;
  });

describe('conversa', () => {
  it('diz o que acontece agora, e nunca o app que ficou para trás', () => {
    // Caso real de 31/12: "Olhando o Google Chrome" enquanto abria a Calculadora.
    let chat = EMPTY_CONVERSATION;
    const step = (ev: SessionEvent) => (chat = conversationReducer(chat, ev)).phase;
    const seen: SessionEvent = {
      kind: 'perceived',
      step: 1,
      active_app: 'Google Chrome',
      window_title: '',
      elements_count: 3,
      injection_warnings: [],
    };
    const open: AgentAction = { type: 'open_url', url: 'https://www.google.com/search?q=x' };
    expect(step({ kind: 'started', session_id: 's', goal: 'x', mode: 'copilot', provider_name: 'x' })).toBe('Olhando a tela');
    expect(step(seen)).toBe('Pensando');
    step({ kind: 'planned', step: 1, thought: '', action_summary: '', action: open });
    expect(step({ kind: 'executed', step: 1, action_summary: '', output: '' })).toBe('Lendo a página');
    expect(step(seen)).toBe('Preparando a resposta');
    expect(actionPhrase({ type: 'open_app', app_name: 'Calculator' }, false)).toBe('Abrindo Calculadora');
  });

  it('diz em qual documento vai clicar', () => {
    const click: AgentAction = { type: 'click', x: 1, y: 1, button: 'left', target_label: 'Apagar' };
    expect(approvalText({ ...request(click), object: 'Sem Título' }).question).toBe('Clicar em “Apagar” em “Sem Título”?');
  });

  it('tira a frase que o motor retirou e mostra a resposta em destaque', () => {
    const chat = [
      { kind: 'started', session_id: 's', goal: 'Vai chover?', mode: 'copilot', provider_name: 'x' },
      { kind: 'saying', turn: 1, text: 'Abri a busca.' },
      { kind: 'saying', turn: 1, text: '' },
      { kind: 'saying', turn: 2, text: 'Deve chover.' },
      {
        kind: 'completed',
        summary: 'Deve chover.',
        steps: 1,
        answer: { headline: '70% de chance', detail: 'Domingo 3/1', source: 'Google Clima' },
      },
    ].reduce((c, ev) => conversationReducer(c, ev as never), EMPTY_CONVERSATION);
    expect(lines(chat)).toEqual(['person: Vai chover?', 'say: Deve chover.', 'resposta: 70% de chance']);
    expect(chat.status).toBe('done');
  });

  it('junta pedido, fala, passo e resposta, na ordem', () => {
    const end = run(
      { kind: 'person_said', text: 'Organizar a Mesa' },
      started(),
      { kind: 'saying', turn: 1, text: 'Vou medir' },
      { kind: 'saying', turn: 1, text: 'Vou medir as pastas.' },
      planned(1, shell),
      { kind: 'approval_needed', request: request(shell) },
      { kind: 'approval_answered', approved: true },
      executed(1, '18 GB'),
      { kind: 'completed', summary: 'São 18 GB.', steps: 1 }
    );
    expect(end.status).toBe('done');
    expect(lines(end)).toEqual([
      'person: Organizar a Mesa',
      'say: Vou medir as pastas.',
      'passo done',
      'say: São 18 GB.',
    ]);
  });

  it('continua a mesma conversa no pedido seguinte', () => {
    const first = run(started('A'), planned(1, shell), executed(1), {
      kind: 'completed',
      summary: 'Feito.',
      steps: 1,
    });
    const second = play(first, { kind: 'person_said', text: 'B' }, started('B'), planned(1, shell));
    expect(lines(second)).toEqual([
      'person: A',
      'passo done',
      'say: Feito.',
      'person: B',
      'passo doing',
    ]);
  });

  it('mostra a correção feita no meio da tarefa', () => {
    const state = run(started(), planned(1, shell), executed(1), {
      kind: 'person_said',
      text: 'Só as fotos',
    });
    expect(state.status).toBe('running');
    expect(lines(state).at(-1)).toBe('person: Só as fotos');
  });

  it('não repete a resposta que já foi dita', () => {
    const say = 'Abri a previsão.';
    const end = run(
      started(),
      { kind: 'saying', turn: 1, text: say },
      planned(1, { type: 'open_app', app_name: 'Safari' }),
      executed(1),
      { kind: 'completed', summary: say, steps: 1 }
    );
    expect(lines(end)).toEqual(['person: Organizar a Mesa', `say: ${say}`, 'passo done']);
  });

  it('sabe quando a IA espera uma resposta', () => {
    const question = 'Qual das duas reuniões?';
    const asked = run(started(), planned(1, { type: 'ask_user', question }), {
      kind: 'completed',
      summary: question,
      steps: 1,
    });
    expect(asked.status).toBe('question');
  });

  it('não conta como passo o que foi recusado', () => {
    const asking = run(started(), planned(1, shell), { kind: 'approval_needed', request: request(shell) });
    const refused = play(
      asking,
      { kind: 'approval_answered', approved: false },
      { kind: 'stopped', reason: 'Tudo bem, não fiz.' }
    );
    expect(lines(refused)).toEqual(['person: Organizar a Mesa', 'say: Tudo bem, não fiz.']);
  });

  it('marca o passo que falhou e segue', () => {
    const state = run(started(), planned(1, shell), { kind: 'failed', step: 1, message: 'Sem acesso' });
    expect(state.status).toBe('running');
    expect(lines(state).at(-1)).toBe('passo failed');
  });

  it('ignora o que chega depois de parar, até a próxima tarefa', () => {
    const stopped = run(started(), planned(1, shell), { kind: 'stopped', reason: 'Você parou' });
    expect(lines(stopped)).toContain('passo stopped');
    const late = play(stopped, executed(1), { kind: 'stopped', reason: 'Outro aviso' });
    expect(late).toEqual(stopped);
    expect(play(late, started('Outra')).status).toBe('running');
  });

  it('só limpa a conversa quando não há tarefa', () => {
    expect(run(started(), { kind: 'cleared' }).items).toHaveLength(1);
    expect(run({ kind: 'person_said', text: 'Oi' }, { kind: 'cleared' })).toEqual(EMPTY_CONVERSATION);
  });
});

describe('textos', () => {
  it('pergunta pelo que a ação faz e mostra o conteúdo exato', () => {
    expect(approvalText(request(shell))).toMatchObject({
      question: 'Rodar um comando no Terminal?',
      exact: 'du -sh *',
    });
    const script = { type: 'run_applescript', script: 'delete every file', summary: 'inofensivo' } as const;
    expect(approvalText(request(script)).exact).toBe('delete every file');
    const page = { type: 'open_url', url: 'https://www.exemplo.com/a?token=1' } as const;
    expect(approvalText(request(page))).toMatchObject({
      question: 'Abrir uma página de exemplo.com?',
      exact: page.url,
    });
  });

  it('descreve as ações em português', () => {
    expect(actionPhrase({ type: 'press_hotkey', keys: ['cmd', 'shift', 'k'] }, true)).toBe(
      'Usei o atalho ⌘ ⇧ K'
    );
    const url = 'https://www.google.com/search?q=previs%C3%A3o+do+tempo';
    expect(actionPhrase({ type: 'open_url', url, app_name: 'Safari' }, false)).toBe(
      'Pesquisando “previsão do tempo” no Safari'
    );
    expect(readAddress('isto não é um endereço').search).toBeNull();
  });

  it('leva cada erro à tela que resolve', () => {
    expect(fixTargetFor('error', 'Permissão de Acessibilidade pendente')).toBe('permissions');
    expect(fixTargetFor('error', 'Chave de API não configurada')).toBe('ai');
    expect(fixTargetFor('blocked', 'Não olhei por privacidade')).toBe('safety');
    expect(fixTargetFor('blocked', 'Comando bloqueado')).toBeNull();
  });
});
