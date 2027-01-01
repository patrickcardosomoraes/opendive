import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Bar } from '../components/Bar';

interface Mic {
  onresult: (ev: unknown) => void;
  onend: () => void;
  onerror: (ev: { error: string }) => void;
}
let mics: Mic[] = [];

const bar = () =>
  render(
    <Bar
      mode="copilot"
      voiceLanguage="pt-BR"
      focusSignal={0}
      draft={{ text: '', id: 0 }}
      aiName="ChatGPT"
      aiReady
      answering={false}
      working={false}
      teaching={null}
      repeating={false}
      onTeach={vi.fn()}
      waiting={false}
      phase=""
      stopShortcut
      canStartOver={false}
      onStop={vi.fn()}
      onModeChange={vi.fn()}
      onSubmit={vi.fn()}
      onStartOver={vi.fn()}
      onOpenAi={vi.fn()}
      onOpenSettings={vi.fn()}
      onHide={vi.fn()}
      onEmptyChange={vi.fn()}
    />
  );
const talk = () => userEvent.click(screen.getByRole('button', { name: 'Falar' }));
const says = (text: string) => ({ results: [{ 0: { transcript: text }, isFinal: true }] });

beforeEach(() => {
  mics = [];
  vi.stubGlobal(
    'webkitSpeechRecognition',
    class {
      constructor() {
        mics.push(this as unknown as Mic);
      }
      start() {}
      stop() {}
    }
  );
});
afterEach(() => vi.unstubAllGlobals());

describe('a voz', () => {
  it('diz o que fazer quando falta permissão, em vez de sumir', async () => {
    bar();
    await talk();
    act(() => mics[0].onerror({ error: 'service-not-allowed' }));
    act(() => mics[0].onend());
    expect(screen.getByRole('alert')).toHaveTextContent('Privacidade e Segurança');
    await userEvent.type(screen.getByRole('textbox'), 'oi');
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('avisa quando não ouviu nada, e não avisa quando ouviu', async () => {
    bar();
    await talk();
    act(() => mics[0].onend());
    expect(screen.getByRole('alert')).toHaveTextContent('Não ouvi nada');
    await talk();
    expect(screen.queryByRole('alert')).toBeNull();
    act(() => mics[1].onresult(says('abra o Safari')));
    act(() => mics[1].onend());
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('textbox')).toHaveValue('abra o Safari');
  });

  it('parar por vontade própria não vira aviso, e a escuta antiga não desliga a nova', async () => {
    bar();
    await talk();
    await userEvent.click(screen.getByRole('button', { name: 'Parar de ouvir' }));
    act(() => mics[0].onend());
    expect(screen.queryByRole('alert')).toBeNull();
    await talk();
    act(() => mics[0].onend());
    expect(screen.getByRole('button', { name: 'Parar de ouvir' })).toBeInTheDocument();
  });
});
