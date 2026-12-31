import type { AgentMode, PermissionStatus } from '../types/opendive';
import { IconCheck } from './Icons';
import { MODES } from './Composer';

const IDEAS: { text: string; mode: AgentMode }[] = [
  { text: 'Me mostre onde exportar este arquivo', mode: 'guide' },
  { text: 'Abra o Safari e pesquise a previsão do tempo', mode: 'copilot' },
  { text: 'Descubra o que está ocupando espaço na Mesa', mode: 'copilot' },
];

interface WelcomeProps {
  aiReady: boolean;
  aiName: string;
  permissions: PermissionStatus | null;
  onOpenAi: () => void;
  onOpenPane: (pane: string) => void;
  onPickIdea: (text: string, mode: AgentMode) => void;
}

/** Primeira tela: o que falta para funcionar ou, com tudo certo, por onde começar. */
export function Welcome(props: WelcomeProps) {
  const { permissions, aiReady, aiName } = props;
  const items = [
    {
      key: 'ai',
      done: aiReady,
      title: 'Escolher a IA',
      detail: aiReady ? aiName : `${aiName} ainda não está pronto neste Mac`,
      action: 'Configurar',
      run: props.onOpenAi,
    },
    {
      key: 'screen_recording',
      done: permissions?.screenRecording ?? false,
      title: 'Deixar o OpenDive ver a tela',
      detail: 'Só olha durante uma tarefa sua',
      action: 'Permitir',
      run: () => props.onOpenPane('screen_recording'),
    },
    {
      key: 'accessibility',
      done: permissions?.accessibility ?? false,
      title: 'Deixar clicar e digitar',
      detail: 'No macOS, chama Acessibilidade',
      action: 'Permitir',
      run: () => props.onOpenPane('accessibility'),
    },
    {
      key: 'automation',
      done: permissions?.automationAppleEvents ?? false,
      title: 'Deixar conversar com outros apps',
      detail: 'No macOS, chama Automação',
      action: 'Permitir',
      run: () => props.onOpenPane('automation'),
    },
  ];
  const missing = items.filter((i) => !i.done).length;

  if (permissions && missing > 0) {
    return (
      <section className="welcome" aria-labelledby="setup-title">
        <h2 id="setup-title">
          {missing === 1 ? 'Falta 1 coisa para começar' : `Faltam ${missing} coisas para começar`}
        </h2>
        <ul className="setup">
          {items.map((item) => (
            <li key={item.key} data-done={item.done}>
              <span className="setup-dot">{item.done && <IconCheck size={13} />}</span>
              <span className="setup-text">
                {item.title}
                {!item.done && <small>{item.detail}</small>}
              </span>
              {!item.done && (
                <button type="button" className="btn btn-small" onClick={item.run}>
                  {item.action}
                </button>
              )}
            </li>
          ))}
        </ul>
      </section>
    );
  }

  return (
    <ul className="welcome ideas" aria-label="Ideias para começar">
      {IDEAS.map((idea) => {
        const mode = MODES.find((m) => m.id === idea.mode)!;
        return (
          <li key={idea.text}>
            <button type="button" onClick={() => props.onPickIdea(idea.text, idea.mode)}>
              <mode.icon />
              {idea.text}
            </button>
          </li>
        );
      })}
    </ul>
  );
}
