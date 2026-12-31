import type { PermissionStatus } from '../../types/opendive';
import { SettingRow } from './parts';

interface PermissionSettingsProps {
  permissions: PermissionStatus | null;
  onOpenPane: (pane: string) => void;
}

export function PermissionSettings({ permissions, onOpenPane }: PermissionSettingsProps) {
  const items = [
    {
      key: 'screen_recording',
      title: 'Ver a tela',
      detail: 'Gravação de Tela. Usada só durante uma tarefa sua.',
      granted: permissions?.screenRecording,
    },
    {
      key: 'accessibility',
      title: 'Clicar e digitar',
      detail: 'Acessibilidade. Também lê o nome dos botões para clicar no lugar certo.',
      granted: permissions?.accessibility,
    },
    {
      key: 'automation',
      title: 'Conversar com outros apps',
      detail: 'Automação. Finder, Safari, Mail e outros.',
      granted: permissions?.automationAppleEvents,
    },
  ];

  return (
    <>
      <p className="lead">
        O macOS pergunta uma vez por permissão. Depois de liberar, volte aqui: o estado se atualiza
        sozinho.
      </p>
      <div className="group">
        {items.map((item) => (
          <SettingRow key={item.key} title={item.title} detail={item.detail}>
            <span className="state" data-ready={item.granted ?? false}>
              {permissions ? (item.granted ? 'Liberada' : 'Falta liberar') : 'Verificando'}
            </span>
            <button type="button" className="btn btn-small" onClick={() => onOpenPane(item.key)}>
              Abrir no macOS
            </button>
          </SettingRow>
        ))}
        <SettingRow
          title="Ouvir sua voz"
          detail="Microfone. O macOS pergunta na primeira vez que você tocar em Falar."
        >
          <button type="button" className="btn btn-small" onClick={() => onOpenPane('microphone')}>
            Abrir no macOS
          </button>
        </SettingRow>
      </div>
      {permissions && !permissions.isNativeMacos && (
        <p className="lead">Este não é um Mac: as permissões acima são simuladas.</p>
      )}
    </>
  );
}
