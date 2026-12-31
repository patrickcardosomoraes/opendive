import { permissionItems } from '../../lib/permissions';
import type { PermissionStatus } from '../../types/opendive';
import { SettingRow } from './parts';

interface PermissionSettingsProps {
  permissions: PermissionStatus | null;
  asked: ReadonlySet<string>;
  onOpenPane: (pane: string) => void;
  onReopen: () => void;
}

export function PermissionSettings(props: PermissionSettingsProps) {
  const { permissions, asked, onOpenPane, onReopen } = props;

  return (
    <>
      <p className="lead">
        Só você pode liberar, e cada versão nova pede de novo. A de ver a tela passa a valer depois de
        reabrir o OpenDive.
      </p>
      <div className="group">
        {permissionItems(permissions, asked).map((item) => (
          <SettingRow key={item.key} title={item.title} detail={item.detail}>
            {!item.needsReopen && (
              <span className="state" data-ready={item.granted}>
                {permissions ? (item.granted ? 'Liberada' : 'Falta liberar') : 'Verificando'}
              </span>
            )}
            <button type="button" className="btn btn-small" onClick={() => onOpenPane(item.key)}>
              {item.granted || item.needsReopen ? 'Abrir no macOS' : 'Permitir'}
            </button>
            {item.needsReopen && (
              <button type="button" className="btn btn-small" onClick={onReopen}>
                Reabrir
              </button>
            )}
          </SettingRow>
        ))}
        <SettingRow
          title="Conversar com outros apps"
          detail="Automação. O macOS pergunta quando uma tarefa precisar."
        >
          <button type="button" className="btn btn-small" onClick={() => onOpenPane('automation')}>
            Abrir no macOS
          </button>
        </SettingRow>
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
