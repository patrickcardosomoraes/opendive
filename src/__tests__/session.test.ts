import { describe, expect, it } from 'vitest';
import {
  EMPTY_SESSION,
  actionPhrase,
  approvalText,
  currentPhrase,
  fixTargetFor,
  goalWithAnswer,
  sessionReducer,
  type SessionInput,
} from '../lib/session';
import type { AgentAction, SessionEvent } from '../types/opendive';

const run = (...events: SessionInput[]) => events.reduce(sessionReducer, EMPTY_SESSION);
const started: SessionEvent = {
  kind: 'started',
  session_id: 's',
  goal: 'Organizar a Mesa',
  mode: 'copilot',
  provider_name: 'Claude',
};
const planned = (step: number, action: AgentAction): SessionEvent => ({
  kind: 'planned',
  step,
  thought: '',
  action_summary: '',
  action,
});
const shell: AgentAction = { type: 'run_shell', command: 'du -sh *', summary: 'Ver tamanhos' };

describe('sessionReducer', () => {
  it('segue uma tarefa com aprovação do começo ao fim', () => {
    const waiting = run(started, planned(1, shell), {
      kind: 'approval_needed',
      request: { requestId: 'r', reason: '', riskLevel: 'high', actionSummary: '', action: shell },
    });
    expect(waiting.status).toBe('approval');

    const done = [
      { kind: 'approval_answered' } as const,
      { kind: 'executed', step: 1, action_summary: '', output: '18 GB' } as const,
      planned(2, { type: 'done', summary: 'ok' }),
      { kind: 'completed', summary: 'Tudo certo', steps: 2 } as const,
    ].reduce(sessionReducer, waiting);
    expect(done).toMatchObject({ status: 'done', message: 'Tudo certo', approval: null });
    expect(done.steps).toEqual([{ number: 1, action: shell, state: 'done', output: '18 GB' }]);
  });

  it('trata a pergunta da IA como pergunta, não como tarefa concluída', () => {
    const question = 'Qual das duas reuniões?';
    const asked = run(started, planned(1, { type: 'ask_user', question }), {
      kind: 'completed',
      summary: question,
      steps: 1,
    });
    expect(asked).toMatchObject({ status: 'question', message: question });

    const goal = goalWithAnswer(asked.goal, question, 'A do fornecedor');
    expect(goal).toContain('Organizar a Mesa');
    expect(goal).toContain('A do fornecedor');
    expect(run({ ...started, goal }).goal).toBe('Organizar a Mesa');
  });

  it('ignora o que chega depois de parar, até a próxima tarefa', () => {
    const stopped = run(started, planned(1, shell), { kind: 'stopped', reason: 'Você parou' });
    expect(stopped.steps[0].state).toBe('stopped');

    const late = [
      { kind: 'executed', step: 1, action_summary: '', output: '' } as const,
      { kind: 'stopped', reason: 'Outro aviso' } as const,
    ].reduce(sessionReducer, stopped);
    expect(late).toEqual(stopped);
    expect(sessionReducer(late, started).status).toBe('running');
  });

  it('mostra quem pediu quando a tarefa vem de outro agente', () => {
    expect(run(started).requestedBy).toBeNull();
    expect(run({ ...started, requested_by: 'Claude Code' }).requestedBy).toBe('Claude Code');
  });
});

describe('textos', () => {
  it('aprova o conteúdo exato, não o resumo da IA', () => {
    const base = { requestId: 'r', reason: '', riskLevel: 'high', actionSummary: 'inofensivo' };
    expect(approvalText({ ...base, action: shell }).exact).toBe('du -sh *');
    expect(
      approvalText({
        ...base,
        action: { type: 'run_applescript', script: 'delete every file', summary: 'inofensivo' },
      }).exact
    ).toBe('delete every file');
  });

  it('descreve as ações em português', () => {
    expect(actionPhrase({ type: 'press_hotkey', keys: ['cmd', 'shift', 'k'] }, true)).toBe(
      'Usei o atalho ⌘ ⇧ K'
    );
    expect(currentPhrase(run(started, planned(1, { type: 'open_app', app_name: 'Safari' })))).toBe(
      'Abrindo Safari'
    );
  });

  it('leva cada erro à tela que resolve', () => {
    expect(fixTargetFor('error', 'Permissão de Acessibilidade pendente')).toBe('permissions');
    expect(fixTargetFor('error', 'Chave de API não configurada')).toBe('ai');
    expect(fixTargetFor('blocked', 'Não olhei por privacidade')).toBe('safety');
    expect(fixTargetFor('blocked', 'Comando bloqueado')).toBeNull();
    expect(fixTargetFor('done', 'Chave de API')).toBeNull();
  });
});
