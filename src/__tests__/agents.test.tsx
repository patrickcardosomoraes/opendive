import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import { AgentSettings } from '../components/settings/AgentSettings';
import { HistorySettings } from '../components/settings/HistorySettings';
import * as bridge from '../lib/tauriBridge';
import type { AgentsView, Knock, SessionEvent } from '../types/opendive';

const knock: Knock = { id: 'k', name: 'Claude Code', again: false };
const view = (over: Partial<AgentsView> = {}): AgentsView => ({ agents: [], knock: null, program: null, ...over });

const open = async (first = view()) => {
  let knocks: (k: Knock) => void = () => {};
  let events: (ev: SessionEvent) => void = () => {};
  vi.spyOn(bridge, 'getAgents').mockResolvedValue(first);
  vi.spyOn(bridge, 'subscribeKnocks').mockImplementation(async (h) => ((knocks = h), () => {}));
  vi.spyOn(bridge, 'subscribeSessionEvents').mockImplementation(async (h) => ((events = h), () => {}));
  const answer = vi.spyOn(bridge, 'answerAgent').mockResolvedValue();
  render(<App />);
  await screen.findByLabelText('O que você quer fazer');
  return { knocks: (k: Knock) => act(() => knocks(k)), emit: (e: SessionEvent) => act(() => events(e)), answer };
};

beforeEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

describe('agentes', () => {
  it('pergunta antes de conectar, com o não em foco e o sim só depois de um instante', async () => {
    const { knocks, answer } = await open();
    knocks(knock);
    const card = screen.getByRole('alertdialog', { name: 'Conectar o Claude Code ao OpenDive?' });
    expect(within(card).getByRole('button', { name: 'Agora não' })).toHaveFocus();
    const yes = within(card).getByRole('button', { name: 'Conectar' });
    expect(yes).toBeDisabled();
    await waitFor(() => expect(yes).toBeEnabled());
    await userEvent.setup().click(yes);
    expect(answer).toHaveBeenCalledWith('k', true);
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  });

  it('Esc é um não', async () => {
    const { knocks, answer } = await open();
    knocks(knock);
    await userEvent.setup().keyboard('{Escape}');
    expect(answer).toHaveBeenCalledWith('k', false);
  });

  it('a pergunta feita antes de a janela abrir também aparece', async () => {
    await open(view({ knock: { ...knock, again: true } }));
    expect(await screen.findByRole('alertdialog', { name: 'Deixar o Claude Code continuar pedindo?' })).toBeInTheDocument();
  });

  it('a autorização de uma tarefa vem antes de conectar outro agente', async () => {
    const { knocks, emit } = await open();
    emit({ kind: 'started', session_id: 's', goal: 'x', mode: 'copilot', provider_name: 'Claude' });
    emit({
      kind: 'approval_needed',
      request: {
        requestId: 'r', reason: '', riskLevel: 'high', irreversible: true, app: '', object: null, askedOnScreen: null,
        actionSummary: '', action: { type: 'run_shell', command: 'ls', summary: 'Listar' },
      },
    });
    knocks(knock);
    expect(screen.getAllByRole('alertdialog')).toHaveLength(1);
    expect(screen.queryByText(/Conectar o Claude Code/)).not.toBeInTheDocument();
  });

  it('a resposta à pergunta de uma tarefa vai marcada como resposta', async () => {
    const { emit } = await open();
    const start = vi.spyOn(bridge, 'startAgentTask').mockResolvedValue();
    emit({ kind: 'started', session_id: 's', goal: 'x', mode: 'copilot', provider_name: 'Claude', requested_by: 'Codex' });
    emit({ kind: 'completed', summary: 'Qual dos dois?', steps: 1 });
    await userEvent.setup().type(await screen.findByLabelText('Sua resposta'), 'o segundo{Enter}');
    expect(start).toHaveBeenCalledWith('o segundo', true);
  });

  it('lista, desconecta e mostra como conectar', async () => {
    const disconnect = vi.fn().mockResolvedValue(undefined);
    const agent = { id: 'a', name: 'Codex', since: new Date().toISOString(), lastSeen: null, paused: false };
    render(
      <AgentSettings
        view={view({ agents: [agent], program: '/Volumes/Meu Mac/opendive-mcp' })}
        onOpen={async () => {}}
        onDisconnect={disconnect}
      />
    );
    expect(screen.getByText("codex mcp add opendive -- '/Volumes/Meu Mac/opendive-mcp'")).toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole('button', { name: 'Desconectar Codex' }));
    expect(disconnect).toHaveBeenCalledWith('a');
  });

  it('fora de Aplicativos, não dá um comando que deixaria de funcionar', () => {
    render(<AgentSettings view={view()} onOpen={async () => {}} onDisconnect={async () => {}} />);
    expect(screen.queryByText(/mcp add/)).not.toBeInTheDocument();
    expect(screen.getByText(/pasta Aplicativos/)).toBeInTheDocument();
  });

  it('o histórico diz quem pediu', () => {
    const entry = { id: '1', timestamp: new Date().toISOString(), providerId: 'x', mode: 'copilot' as const, activeApp: 'Finder', summary: 'Abrir', outcome: 'executed', requestedBy: 'Codex' };
    render(<HistorySettings entries={[entry]} onClear={async () => {}} />);
    expect(screen.getByText(/pedido do Codex/)).toBeInTheDocument();
  });
});
