import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import * as bridge from '../lib/tauriBridge';
import type { SessionEvent } from '../types/opendive';

const send = async (text: string) => {
  const user = userEvent.setup();
  await user.type(await screen.findByLabelText('O que você quer fazer'), `${text}{Enter}`);
  return user;
};

beforeEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

describe('barra', () => {
  it('troca o modo de ajuda e o convite do campo', async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByLabelText('Mostrar'));
    expect(await screen.findByPlaceholderText('O que você quer que eu mostre?')).toBeInTheDocument();
    await user.click(screen.getByLabelText('Fazer comigo'));
    expect(await screen.findByPlaceholderText('O que a gente vai fazer?')).toBeInTheDocument();
  });

  it('mostra na tela sem clicar e deixa limpar as marcações', async () => {
    render(<App />);
    const user = await send('Me mostre onde exportar');
    expect(await screen.findByRole('heading', { name: 'Pronto' })).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Limpar marcações da tela' }));
    expect(screen.queryByRole('button', { name: /Limpar marcações/ })).not.toBeInTheDocument();
  });

  it('explica o bloqueio e leva ao que está protegido', async () => {
    render(<App />);
    const user = await send('Copie minha senha do 1Password');
    expect(await screen.findByRole('heading', { name: 'Não olhei esta tela' })).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Ver o que está protegido' }));
    expect(await screen.findByRole('heading', { name: 'Proteção' })).toBeInTheDocument();
  });

  it('para antes do Terminal, mostra o comando exato e só segue com o sim', async () => {
    render(<App />);
    const user = await send('Limpar a Mesa pelo Terminal');
    const dialog = await screen.findByRole('alertdialog', { name: /comando no Terminal/ });
    expect(within(dialog).getByText(/find ~\/Desktop/)).toBeInTheDocument();
    expect(within(dialog).getByRole('button', { name: 'Não, pare aqui' })).toHaveFocus();

    const allow = within(dialog).getByRole('button', { name: 'Pode fazer' });
    expect(allow).toBeDisabled();
    await vi.waitFor(() => expect(allow).toBeEnabled());
    await user.click(allow);
    expect(await screen.findByRole('heading', { name: 'Pronto' })).toBeInTheDocument();
  });

  it('Esc recusa a ação', async () => {
    render(<App />);
    const user = await send('Limpar a Mesa pelo Terminal');
    await screen.findByRole('alertdialog');
    await user.keyboard('{Escape}');
    expect(await screen.findByRole('heading', { name: 'Parei' })).toBeInTheDocument();
  });

  it('mostra qual agente pediu a ação', async () => {
    let emit: (ev: SessionEvent) => void = () => {};
    vi.spyOn(bridge, 'subscribeSessionEvents').mockImplementation(async (handler) => {
      emit = handler;
      return () => {};
    });
    render(<App />);
    await screen.findByLabelText('O que você quer fazer');
    const action = { type: 'run_shell', command: 'ls', summary: 'Listar' } as const;
    act(() => {
      emit({
        kind: 'started',
        session_id: 's',
        goal: 'Listar arquivos',
        mode: 'copilot',
        provider_name: 'Claude',
        requested_by: 'Claude Code',
      });
      emit({
        kind: 'approval_needed',
        request: { requestId: 'r', reason: '', riskLevel: 'medium', actionSummary: '', action },
      });
    });
    expect(screen.getByText('Pedido do Claude Code')).toBeInTheDocument();
  });

  it('mostra o motivo quando a tarefa nem começa', async () => {
    vi.spyOn(bridge, 'startAgentTask').mockRejectedValue('Chave de API não configurada');
    render(<App />);
    await send('Oi');
    expect(await screen.findByRole('alert')).toHaveTextContent('Chave de API não configurada');
    expect(screen.getByRole('button', { name: 'Configurar a IA' })).toBeInTheDocument();
  });

  it('diz o que falta antes da primeira tarefa', async () => {
    const all = await bridge.checkPermissions();
    vi.spyOn(bridge, 'checkPermissions').mockResolvedValue({ ...all, accessibility: false });
    const open = vi.spyOn(bridge, 'openPermissionSettings').mockResolvedValue();
    const user = userEvent.setup();
    render(<App />);
    expect(await screen.findByText('Falta 1 coisa para começar')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Permitir' }));
    expect(open).toHaveBeenCalledWith('accessibility');
  });

  it('pede para reabrir depois de liberar a tela', async () => {
    const all = await bridge.checkPermissions();
    vi.spyOn(bridge, 'checkPermissions').mockResolvedValue({ ...all, screenRecording: false });
    const open = vi.spyOn(bridge, 'openPermissionSettings').mockResolvedValue();
    const reopen = vi.spyOn(bridge, 'reopenApp').mockResolvedValue();
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Permitir' }));
    expect(open).toHaveBeenCalledWith('screen_recording');
    expect(screen.getByText(/reabra o app/)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Reabrir' }));
    expect(reopen).toHaveBeenCalledOnce();
  });
});

describe('ajustes', () => {
  const open = async (section: string) => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Ajustes' }));
    await user.click(screen.getByRole('button', { name: section }));
    return user;
  };

  it('troca a IA e volta para a barra', async () => {
    const user = await open('IA');
    await user.click(screen.getByRole('radio', { name: /Ollama/ }));
    await user.click(screen.getByRole('button', { name: 'Voltar à barra' }));
    expect(await screen.findByRole('button', { name: 'Ollama' })).toBeInTheDocument();
  });

  it('salva o modelo uma vez, ao sair do campo', async () => {
    const user = await open('IA');
    await user.click(screen.getByRole('button', { name: 'Configurar OpenAI, Chave de API da OpenAI' }));
    const save = vi.spyOn(bridge, 'saveConfig');
    const input = screen.getByDisplayValue('gpt-4o');
    await user.clear(input);
    await user.type(input, 'outro-modelo');
    expect(save).not.toHaveBeenCalled();
    await user.tab();
    expect(save).toHaveBeenCalledTimes(1);
  });

  it('protege um app novo e desfaz uma remoção', async () => {
    const user = await open('Proteção');
    await user.type(screen.getByLabelText('Aplicativos'), 'Banco Inter{Enter}');
    await user.click(await screen.findByRole('button', { name: 'Deixar de proteger Banco Inter' }));
    await user.click(await screen.findByRole('button', { name: 'Desfazer' }));
    expect(
      await screen.findByRole('button', { name: 'Deixar de proteger Banco Inter' })
    ).toBeInTheDocument();
  });

  it('não promete o atalho de parar quando outro app o usa', async () => {
    const all = await bridge.checkPermissions();
    vi.spyOn(bridge, 'checkPermissions').mockResolvedValue({ ...all, emergencyShortcut: false });
    await open('Geral');
    expect(await screen.findByText('Indisponível')).toBeInTheDocument();
  });
});
