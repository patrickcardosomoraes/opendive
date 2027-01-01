import type { AgentMode, PermissionStatus } from '../types/opendive';
import { permissionItems } from '../lib/permissions';
import { IconCheck, IconTeach } from './Icons';
import { MODES } from './Bar';
import { Note } from './Notes';

const IDEAS: { text: string; mode: AgentMode }[] = [
  { text: 'Me mostre onde exportar este arquivo', mode: 'guide' },
  { text: 'Abra o Safari e pesquise a previsão do tempo', mode: 'copilot' },
  { text: 'Descubra o que ocupa espaço na Mesa', mode: 'copilot' },
];

interface WelcomeProps {
  /** Com o campo aberto e vazio, e nenhuma nota, cabe sugerir por onde começar. */
  suggest: boolean;
  aiReady: boolean;
  aiName: string;
  permissions: PermissionStatus | null;
  asked: ReadonlySet<string>;
  onOpenAi: () => void;
  onOpenPane: (pane: string) => void;
  onReopen: () => void;
  onInstall: () => void;
  onTeach: () => void;
  onPickIdea: (text: string, mode: AgentMode) => void;
}

/** Primeira tela: o que falta para funcionar ou, com tudo certo, por onde começar. */
export function Welcome(props: WelcomeProps) {
  const { permissions, aiReady, aiName } = props;
  const install = {
    key: 'install',
    done: false,
    title: 'Instalar em Aplicativos',
    detail: 'O OpenDive está aberto de dentro do instalador. Instale antes de liberar o resto.',
    action: 'Instalar',
    run: props.onInstall,
    again: undefined,
  };
  const items = [
    ...(permissions?.outsideApplications ? [install] : []),
    {
      key: 'ai',
      done: aiReady,
      title: 'Escolher a IA',
      detail: aiReady ? aiName : `${aiName} ainda não está pronto neste Mac`,
      action: 'Configurar',
      run: props.onOpenAi,
      again: undefined,
    },
    ...permissionItems(permissions, props.asked).map((item) => ({
      key: item.key,
      done: item.granted,
      title: item.title,
      detail: item.detail,
      action: item.needsReopen ? 'Reabrir' : 'Permitir',
      run: item.needsReopen ? props.onReopen : () => props.onOpenPane(item.key),
      again: item.needsReopen ? () => props.onOpenPane(item.key) : undefined,
    })),
  ];
  const missing = items.filter((i) => !i.done).length;

  if (permissions && missing > 0) {
    return (
      <Note className="setup-note" aria-labelledby="setup-title">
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
              {!item.done && item.again && (
                <button type="button" className="link" onClick={item.again}>
                  Abrir a lista
                </button>
              )}
              {!item.done && (
                <button type="button" className="btn btn-small" onClick={item.run}>
                  {item.action}
                </button>
              )}
            </li>
          ))}
        </ul>
      </Note>
    );
  }

  if (!props.suggest) return null;
  return (
    <Note className="ideas">
      <ul aria-label="Ideias para começar">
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
        <li>
          <button type="button" onClick={props.onTeach}>
            <IconTeach />
            Ensinar uma tarefa para eu repetir
          </button>
        </li>
      </ul>
    </Note>
  );
}
