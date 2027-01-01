import { act, fireEvent, render, screen, within, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import * as bridge from '../lib/tauriBridge';
import { HistorySettings } from '../components/settings/HistorySettings';
import type { AgentAction, ApprovalRequest, AuditEntry, SessionEvent } from '../types/opendive';

const send = async (text: string) => {
  const user = userEvent.setup();
  await user.type(await screen.findByLabelText('O que você quer fazer'), `${text}{Enter}`);
  return user;
};

const theBar = async () => (await screen.findByLabelText(/O que você quer fazer|Sua resposta|Corrigir/)).closest('form')!;
/** Parada, a barra é só alça: um toque abre o campo, com os modos, a IA e os ajustes. */
const openBar = async () => {
  fireEvent.mouseDown(await theBar());
  await waitFor(async () => expect(await theBar()).toHaveAttribute('data-state', 'write'));
};

type Started = Extract<SessionEvent, { kind: 'started' }>;
const started = (goal: string): Started => ({
  kind: 'started',
  session_id: 's',
  goal,
  mode: 'copilot',
  provider_name: 'Claude',
});

const ask = (action: AgentAction, extra: Partial<ApprovalRequest> = {}): ApprovalRequest => ({
  requestId: 'r',
  reason: '',
  riskLevel: 'low',
  irreversible: false,
  app: '',
  object: null,
  askedOnScreen: null,
  actionSummary: '',
  action,
  ...extra,
});

/** Abre o app com os eventos do motor nas mãos do teste. */
const openWithEvents = async () => {
  let handler: (ev: SessionEvent) => void = () => {};
  vi.spyOn(bridge, 'subscribeSessionEvents').mockImplementation(async (h) => {
    handler = h;
    return () => {};
  });
  render(<App />);
  await screen.findByLabelText('O que você quer fazer');
  return { emit: (ev: SessionEvent) => handler(ev) };
};

beforeEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

describe('barra', () => {
  it('troca o modo de ajuda e o convite do campo', async () => {
    const user = userEvent.setup();
    render(<App />);
    expect(screen.queryByLabelText('Mostrar')).not.toBeInTheDocument();
    await openBar();
    await user.click(await screen.findByLabelText('Mostrar'));
    expect(await screen.findByPlaceholderText('O que você quer que eu mostre?')).toBeInTheDocument();
    await user.click(screen.getByLabelText('Fazer comigo'));
    expect(await screen.findByPlaceholderText('O que a gente vai fazer?')).toBeInTheDocument();
  });

  it('mostra na tela sem clicar e deixa limpar as marcações', async () => {
    render(<App />);
    const user = await send('Me mostre onde exportar');
    await user.click(await screen.findByRole('button', { name: 'Limpar marcações da tela' }));
    expect(screen.queryByRole('button', { name: /Limpar marcações/ })).not.toBeInTheDocument();
  });

  it('explica o bloqueio e leva ao que está protegido', async () => {
    render(<App />);
    const user = await send('Copie minha senha do 1Password');
    expect(await screen.findByRole('alert')).toHaveTextContent('Não olhei por privacidade');
    await user.click(screen.getByRole('button', { name: 'Ver o que está protegido' }));
    expect(await screen.findByRole('heading', { name: 'Proteção' })).toBeInTheDocument();
  });

  it('pede autorização com calma e guarda o código em Ver detalhes', async () => {
    render(<App />);
    const user = await send('Veja o espaço da Mesa');
    const card = await screen.findByRole('alertdialog', { name: 'Rodar um comando no Terminal?' });
    expect(within(card).queryByText('du -sh ~/Desktop')).not.toBeInTheDocument();
    expect(within(card).queryByText(/desfazer/)).not.toBeInTheDocument();
    await user.click(within(card).getByRole('button', { name: 'Ver detalhes' }));
    expect(within(card).getByText('du -sh ~/Desktop')).toBeInTheDocument();
  });

  it('com risco real, o comando inteiro já aparece e o sim demora a valer', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const resolve = vi.spyOn(bridge, 'resolveApproval');
      const { emit } = await openWithEvents();
      const action = { type: 'run_shell', command: 'rm ~/Desktop/a.png', summary: 'Limpar' } as const;
      act(() => {
        emit(started('Limpar'));
        emit({ kind: 'approval_needed', request: ask(action, { riskLevel: 'high', irreversible: true }) });
      });
      const card = screen.getByRole('alertdialog');
      expect(within(card).getByText('rm ~/Desktop/a.png')).toBeInTheDocument();
      expect(within(card).getByText('Pode não dar para desfazer.')).toBeInTheDocument();
      expect(within(card).getByRole('button', { name: 'Agora não' })).toHaveFocus();
      const allow = within(card).getByRole('button', { name: 'Rodar' });
      expect(allow).toBeDisabled();
      act(() => vi.advanceTimersByTime(500));
      expect(allow).toBeEnabled();
      act(() => allow.click());
      expect(resolve).toHaveBeenCalledWith('r', true);
    } finally {
      vi.useRealTimers();
    }
  });

  it('Esc recusa a ação e a conversa continua', async () => {
    render(<App />);
    const user = await send('Veja o espaço da Mesa');
    await screen.findByRole('alertdialog');
    await user.keyboard('{Escape}');
    expect(await screen.findByText(/Tudo bem, não fiz/)).toBeInTheDocument();
    expect(screen.getByPlaceholderText('Pergunte ou peça')).toBeEnabled();
  });

  it('o que se escreve durante a tarefa corrige a tarefa', async () => {
    const { emit } = await openWithEvents();
    const steer = vi.spyOn(bridge, 'steerAgent').mockResolvedValueOnce(true);
    const start = vi.spyOn(bridge, 'startAgentTask').mockResolvedValue();
    act(() => emit(started('Pesquise o tempo')));
    const user = userEvent.setup();
    const field = screen.getByLabelText('Corrigir ou completar');
    await user.type(field, 'Em Guarulhos{Enter}');
    expect(steer).toHaveBeenCalledWith('Em Guarulhos');
    expect(start).not.toHaveBeenCalled();
    expect(screen.getByText('Em Guarulhos')).toBeInTheDocument();

    // A tarefa acabou antes de a mensagem chegar: ela vira o próximo pedido.
    steer.mockResolvedValueOnce(false);
    await user.type(field, 'E amanhã{Enter}');
    await vi.waitFor(() => expect(start).toHaveBeenCalledWith('E amanhã', false));
  });

  it('mostra qual agente pediu a ação', async () => {
    const { emit } = await openWithEvents();
    const action = { type: 'run_shell', command: 'ls', summary: 'Listar' } as const;
    act(() => {
      emit({ ...started('Listar arquivos'), requested_by: 'Claude Code' });
      emit({ kind: 'approval_needed', request: ask(action) });
    });
    expect(screen.getByText('Pedido do Claude Code')).toBeInTheDocument();
    expect(screen.getByText('ls')).toBeInTheDocument();
  });

  it('mostra o motivo quando a tarefa nem começa', async () => {
    vi.spyOn(bridge, 'startAgentTask').mockRejectedValue('Chave de API não configurada');
    render(<App />);
    await send('Oi');
    expect(await screen.findByRole('alert')).toHaveTextContent('Chave de API não configurada');
    expect(screen.getByRole('button', { name: 'Configurar a IA' })).toBeInTheDocument();
  });

  it('começa outra conversa do zero', async () => {
    const forget = vi.spyOn(bridge, 'newConversation');
    render(<App />);
    const user = await send('Me mostre onde exportar');
    await screen.findByRole('log');
    await openBar();
    await user.click(await screen.findByRole('button', { name: 'Nova conversa' }));
    expect(forget).toHaveBeenCalledOnce();
    expect(screen.queryByRole('log')).not.toBeInTheDocument();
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

  it('oferece instalar quando foi aberto de dentro do instalador', async () => {
    const all = await bridge.checkPermissions();
    vi.spyOn(bridge, 'checkPermissions').mockResolvedValue({ ...all, outsideApplications: true });
    const failed = 'Não consegui copiar sozinho. Arraste o OpenDive para a pasta Aplicativos e abra de lá.';
    const install = vi.spyOn(bridge, 'installApp').mockRejectedValue(failed);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Instalar' }));
    expect(install).toHaveBeenCalledOnce();
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Não consegui copiar sozinho');
    expect(alert).toHaveTextContent('Arraste o OpenDive para a pasta Aplicativos e abra de lá.');
    // Fechado o erro, o que falta fazer volta a aparecer.
    await user.click(screen.getByRole('button', { name: /Fechar a nota/ }));
    expect(await screen.findByRole('button', { name: 'Instalar' })).toBeInTheDocument();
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

describe('notas', () => {
  const finished = (goal: string, headline: string, detail = ''): SessionEvent[] => [
    started(goal),
    { kind: 'completed', summary: `${headline}.`, steps: 1, answer: { headline, detail, source: 'Google' } },
  ];
  const ask3 = async () => {
    const { emit } = await openWithEvents();
    act(() => {
      finished('Tempo em Santos', '24 a 29 °C').forEach(emit);
      finished('Tempo em Campinas', '21 a 31 °C').forEach(emit);
      finished('Tempo em Guarulhos', '19 a 31 °C').forEach(emit);
    });
    return { emit, user: userEvent.setup() };
  };

  it('a mais nova fica aberta e as outras se recolhem sozinhas', async () => {
    const { user } = await ask3();
    expect(screen.getByRole('heading', { name: '19 a 31 °C' })).toBeInTheDocument();
    expect(screen.getAllByRole('heading')).toHaveLength(1);
    await user.click(screen.getByRole('button', { name: 'Abrir a nota 24 a 29 °C' }));
    expect(screen.getAllByRole('heading')).toHaveLength(2);
    await user.click(screen.getByRole('button', { name: 'Recolher' }));
    expect(screen.getAllByRole('heading')).toHaveLength(1);
  });

  it('cada nota fecha sozinha, sem fechar as outras', async () => {
    const { user, emit } = await ask3();
    await user.click(screen.getByRole('button', { name: 'Fechar a nota 21 a 31 °C' }));
    expect(screen.queryByText('21 a 31 °C')).not.toBeInTheDocument();
    expect(screen.getByText('24 a 29 °C')).toBeInTheDocument();
    expect(screen.getByText('19 a 31 °C')).toBeInTheDocument();
    // Uma nota fechada não volta quando chega a próxima.
    act(() => finished('Tempo em Itu', '18 a 27 °C').forEach(emit));
    expect(screen.queryByText('21 a 31 °C')).not.toBeInTheDocument();
  });

  it('a autorização e o Parar continuam à vista, com qualquer nota na tela', async () => {
    const { emit } = await ask3();
    act(() => {
      emit(started('Limpar a Mesa'));
      emit({ kind: 'approval_needed', request: ask({ type: 'run_shell', command: 'ls', summary: 'Listar' }) });
    });
    const card = screen.getByRole('alertdialog');
    // Fora da lista, que rola quando há muitas notas.
    expect(screen.getByRole('log')).not.toContainElement(card);
    expect(within(card).queryByRole('button', { name: /Fechar/ })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Parar' })).toBeVisible();
    expect(screen.getByText('Esperando você')).toBeInTheDocument();
  });

  it('o Parar também fica à vista enquanto a pessoa escreve uma correção', async () => {
    const { emit } = await openWithEvents();
    act(() => emit(started('Pesquise o tempo')));
    const stop = vi.spyOn(bridge, 'stopAgent').mockResolvedValue();
    const user = userEvent.setup();
    await user.type(screen.getByLabelText('Corrigir ou completar'), 'Em Santos');
    await user.click(screen.getByRole('button', { name: 'Parar' }));
    expect(stop).toHaveBeenCalledOnce();
  });

  it('a resposta longa só abre quando a pessoa quer', async () => {
    const { emit } = await openWithEvents();
    act(() => finished('Compare cortinas', 'Três cortinas até R$ 210', 'Muitos detalhes. '.repeat(20)).forEach(emit));
    const more = screen.getByRole('button', { name: 'Abrir a resposta' });
    expect(more).toHaveAttribute('aria-expanded', 'false');
    await userEvent.setup().click(more);
    expect(screen.getByRole('button', { name: 'Mostrar menos' })).toHaveAttribute('aria-expanded', 'true');
  });

  it('um erro sem conserto nos ajustes oferece tentar de novo', async () => {
    const { emit } = await openWithEvents();
    const start = vi.spyOn(bridge, 'startAgentTask').mockResolvedValue();
    act(() => {
      emit(started('Pesquise o tempo'));
      emit({ kind: 'error', message: 'A página não abriu. O Mac está sem internet.' });
    });
    await userEvent.setup().click(screen.getByRole('button', { name: 'Tentar de novo' }));
    expect(start).toHaveBeenCalledWith('Pesquise o tempo', false);
  });
});

describe('ajustes', () => {
  const open = async (section: string) => {
    const user = userEvent.setup();
    render(<App />);
    await openBar();
    await user.click(await screen.findByRole('button', { name: 'Ajustes' }));
    await user.click(screen.getByRole('button', { name: section }));
    return user;
  };

  it('abre mesmo quando o foco sai no meio do clique', async () => {
    render(<App />);
    await openBar();
    fireEvent.mouseDown(await screen.findByRole('button', { name: 'Ajustes' }));
    fireEvent.blur(window);
    await act(() => new Promise((done) => setTimeout(done, 120)));
    fireEvent.click(screen.getByRole('button', { name: 'Ajustes' }));
    expect(await screen.findByRole('button', { name: 'Voltar à barra' })).toBeInTheDocument();
  });

  it('a barra encolhe quando a pessoa vai para outro app', async () => {
    render(<App />);
    await openBar();
    fireEvent.blur(window);
    await waitFor(async () => expect(await theBar()).toHaveAttribute('data-state', 'rest'));
  });

  it('troca a IA e volta para a barra', async () => {
    const user = await open('IA');
    await user.click(screen.getByRole('radio', { name: /Ollama/ }));
    await user.click(screen.getByRole('button', { name: 'Voltar à barra' }));
    await openBar();
    expect(await screen.findByRole('button', { name: 'Ollama' })).toBeInTheDocument();
  });

  it('escolhe o modelo na lista e salva uma vez', async () => {
    const user = await open('IA');
    await user.click(screen.getByRole('button', { name: 'Configurar OpenAI, Chave de API da OpenAI' }));
    const save = vi.spyOn(bridge, 'saveConfig');
    const main = screen.getByRole('combobox', { name: 'Modelo principal' });
    await waitFor(() => expect(main).toHaveValue('GPT-6.2 Sol'));
    await user.click(main);
    await user.type(main, 'terra');
    expect(save).not.toHaveBeenCalled();
    await user.click(screen.getByRole('option', { name: /GPT-6.1 Terra/ }));
    expect(save).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(main).toHaveValue('GPT-6.1 Terra'));
    expect(screen.getByText(/Recomendado: GPT-6.2 Sol/)).toBeInTheDocument();

    await user.click(screen.getByRole('combobox', { name: 'Modelo dos passos simples' }));
    await user.click(screen.getByRole('option', { name: /GPT-6 Luna/ }));
    const saved = save.mock.lastCall![0].providers.find((p) => p.id === 'openai-api')!;
    expect(saved).toMatchObject({ model: 'gpt-6.1-terra', fastModel: 'gpt-6-luna' });
  });

  it('o Jev só liga com uma chave, e a chave não fica na tela', async () => {
    const user = await open('IA');
    const onOff = screen.getByRole('switch', { name: 'Deixar o Jev escolher o próximo botão' });
    expect(onOff).not.toBeChecked();
    expect(onOff).toBeDisabled();

    const check = vi.spyOn(bridge, 'checkJevKey').mockRejectedValueOnce('O Jev não aceitou esta chave.');
    const field = screen.getByLabelText('Chave do Jev');
    const form = within(field.closest('form')!);
    await user.type(field, 'chave-errada');
    await user.click(form.getByRole('button', { name: 'Salvar chave' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('não aceitou esta chave');
    expect(field).toHaveValue('');

    await user.type(field, 'chave-certa');
    await user.click(form.getByRole('button', { name: 'Salvar chave' }));
    expect(await screen.findByText(/A chave funciona/)).toBeInTheDocument();
    expect(check).toHaveBeenCalledTimes(2);
    expect(onOff).not.toBeChecked();
    await user.click(onOff);
    expect(onOff).toBeChecked();

    await user.click(form.getByRole('button', { name: 'Remover' }));
    await waitFor(() => expect(onOff).toBeDisabled());
    expect(onOff).not.toBeChecked();
  });

  it('aceita um modelo que não está na lista, e Esc desiste', async () => {
    const user = await open('IA');
    await user.click(screen.getByRole('button', { name: 'Configurar ChatGPT, Sua assinatura Plus ou Pro' }));
    const main = screen.getByRole('combobox', { name: 'Modelo principal' });
    await waitFor(() => expect(main).toHaveValue('GPT-6.2 Sol'));
    await user.click(main);
    await user.type(main, 'terra{Escape}');
    expect(main).toHaveValue('GPT-6.2 Sol');

    await user.click(main);
    await user.type(main, 'modelo-novo{Enter}');
    await waitFor(() => expect(main).toHaveValue('modelo-novo'));
    expect(screen.getByText(/“modelo-novo” não está na lista atual/)).toBeInTheDocument();
  });

  it('pede a atualização quando o programa da IA é antigo', async () => {
    const all = await bridge.detectCliBridges();
    const find = vi.spyOn(bridge, 'detectCliBridges').mockResolvedValue(
      all.map((c) =>
        c.providerId === 'codex-sub'
          ? { ...c, version: '0.36.0', outdated: true, updateCommand: 'brew upgrade --cask codex' }
          : c
      )
    );
    const user = await open('IA');
    expect(screen.getByText('Falta atualizar')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Configurar ChatGPT, Sua assinatura Plus ou Pro' }));
    expect(screen.getByText('brew upgrade --cask codex')).toBeInTheDocument();
    find.mockResolvedValue(all);
    await user.click(screen.getByRole('button', { name: 'Já atualizei, procurar de novo' }));
    await waitFor(() => expect(screen.queryByText('Falta atualizar')).not.toBeInTheDocument());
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

describe('Jev', () => {
  it('mostra no passo quando foi ele que escolheu', async () => {
    const { emit } = await openWithEvents();
    const user = await send('Entre em Geral');
    act(() => {
      emit(started('Entre em Geral'));
      const click = (label: string): AgentAction => ({ type: 'click', x: 1, y: 1, button: 'left', target_label: label });
      emit({ kind: 'planned', step: 1, thought: '', action_summary: "Clicar em 'Geral'", action: click('Geral'), by_jev: false });
      emit({ kind: 'executed', step: 1, action_summary: "Clicar em 'Geral'", output: '' });
      emit({ kind: 'planned', step: 2, thought: '', action_summary: "Clicar em 'Sobre'", action: click('Sobre'), by_jev: true });
      emit({ kind: 'executed', step: 2, action_summary: "Clicar em 'Sobre'", output: '' });
      emit({ kind: 'completed', summary: 'Abri Sobre.', steps: 2, answer: null });
    });
    await user.click(await screen.findByText('2 passos'));
    expect(screen.getAllByTitle('Foi o Jev que escolheu este botão')).toHaveLength(1);
    expect(screen.getByTitle('Foi o Jev que escolheu este botão').closest('li')).toHaveTextContent('Sobre');
  });

  it('diz no Histórico por que não escolheu, sem dizer que escolheu', () => {
    const entry = { id: '1', timestamp: new Date().toISOString(), providerId: 'Jev', mode: 'copilot', activeApp: 'Ajustes', summary: 'O Jev não escolheu: demorou mais de 2,5 s', outcome: 'jev_skipped' };
    render(<HistorySettings entries={[entry as unknown as AuditEntry]} onClear={async () => {}} />);
    expect(screen.getByText(/demorou mais de 2,5 s/)).toHaveTextContent('O Jev não escolheu');
    expect(screen.queryByText(/escolhido pelo Jev/)).not.toBeInTheDocument();
  });
});
