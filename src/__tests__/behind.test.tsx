import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import { Pointer } from '../components/Pointer';
import { GeneralSettings } from '../components/settings/GeneralSettings';
import * as bridge from '../lib/tauriBridge';
import { doingNow } from '../lib/notes';
import { conversationReducer, EMPTY_CONVERSATION } from '../lib/session';
import type { ApprovalRequest, SessionEvent } from '../types/opendive';

const started: SessionEvent = { kind: 'started', session_id: 's', goal: 'Organize as notas', mode: 'copilot', provider_name: 'Claude' };
const seen = (app: string, behind: boolean): SessionEvent => ({
  kind: 'perceived', step: 1, active_app: app, window_title: '', elements_count: 3, injection_warnings: [], behind,
});
const lend: ApprovalRequest = {
  requestId: 'r', reason: '', riskLevel: 'low', irreversible: false, app: 'Preview', object: null, askedOnScreen: null,
  needsScreen: true, actionSummary: '', action: { type: 'click', x: 1, y: 1, target_label: 'Girar' },
};

const openWithEvents = async () => {
  let handler: (ev: SessionEvent) => void = () => {};
  vi.spyOn(bridge, 'subscribeSessionEvents').mockImplementation(async (h) => {
    handler = h;
    return () => {};
  });
  render(<App />);
  await screen.findByLabelText('O que você quer fazer');
  return (...events: SessionEvent[]) => act(() => events.forEach((ev) => handler(ev)));
};

beforeEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

describe('segundo plano', () => {
  it('a barra diz em que app ele está, só quando está atrás', () => {
    const now = (behind: boolean) => doingNow([started, seen('Notes', behind)].reduce(conversationReducer, EMPTY_CONVERSATION));
    expect(now(true)).toBe('Pensando · Notas');
    expect(now(false)).toBe('Pensando');
    const opened: SessionEvent[] = [
      started, seen('Notes', true),
      { kind: 'planned', step: 1, thought: '', action_summary: '', action: { type: 'open_app', app_name: 'Safari' } },
      { kind: 'executed', step: 1, action_summary: '', output: '' },
    ];
    expect(doingNow(opened.reduce(conversationReducer, EMPTY_CONVERSATION))).toBe('Conferindo a tela');
  });

  it('pede a tela em vez de tomar o mouse', async () => {
    const emit = await openWithEvents();
    emit(started, { kind: 'approval_needed', request: lend });
    const card = screen.getByRole('alertdialog', { name: 'Trazer Pré-Visualização para a frente?' });
    expect(card).toHaveTextContent('depois devolvo a tela');
    expect(within(card).getByRole('button', { name: 'Agora não' })).toBeVisible();
    expect(within(card).getByRole('button', { name: 'Pode trazer' })).toBeVisible();
  });

  it('no fim, mostra o app em que trabalhou se a pessoa quiser', async () => {
    const show = vi.spyOn(bridge, 'showLastApp').mockResolvedValue();
    const emit = await openWithEvents();
    emit(started, { kind: 'completed', summary: 'Organizei as notas.', steps: 2 }, { kind: 'worked_behind', app: 'Notes' });
    await userEvent.setup().click(await screen.findByRole('button', { name: 'Ver Notas' }));
    expect(show).toHaveBeenCalledOnce();
    // Um pedido novo leva a tarefa para outro lugar.
    emit({ ...started, goal: 'Outra coisa' }, { kind: 'completed', summary: 'Pronto.', steps: 0 });
    expect(screen.queryByRole('button', { name: /^Ver / })).not.toBeInTheDocument();
  });

  it('desliga a setinha, ou o segundo plano inteiro', async () => {
    const config = await bridge.getConfig();
    const save = vi.fn(async () => {});
    const props = { theme: 'system', stopShortcut: true, onThemeChange: () => {}, onSave: save } as const;
    const { rerender } = render(<GeneralSettings config={config} {...props} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole('switch', { name: 'Mostrar a setinha do OpenDive' }));
    expect(save).toHaveBeenLastCalledWith({ ...config, pointer: false });
    await user.click(screen.getByRole('switch', { name: 'Trabalhar em segundo plano' }));
    expect(save).toHaveBeenLastCalledWith({ ...config, behind: false });
    rerender(<GeneralSettings config={{ ...config, behind: false }} {...props} />);
    expect(screen.getByRole('switch', { name: 'Mostrar a setinha do OpenDive' })).toBeDisabled();
  });
});

describe('setinha', () => {
  it('entra ao lado, desliza até o botão e some quando a janela está coberta', () => {
    vi.useFakeTimers();
    try {
      const { container, rerender } = render(<Pointer at={null} />);
      expect(container).toBeEmptyDOMElement();
      rerender(<Pointer at={{ x: 300, y: 200 }} />);
      const arrow = () => container.querySelector<HTMLElement>('.pointer')!;
      expect(arrow().dataset.shown).toBe('false');
      act(() => vi.advanceTimersByTime(30));
      expect(arrow().dataset.shown).toBe('true');
      expect(arrow().style.translate).toBe('300px 200px');
      rerender(<Pointer at={{ x: 500, y: 90 }} />);
      expect([arrow().dataset.shown, arrow().style.translate]).toEqual(['true', '500px 90px']);
      rerender(<Pointer at={null} />);
      expect(arrow().dataset.shown).toBe('false');
    } finally {
      vi.useRealTimers();
    }
  });
});
