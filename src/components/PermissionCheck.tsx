import type { PermissionStatus } from '../types/opendive';

interface PermissionCheckProps {
  permissions: PermissionStatus | null;
  onRefresh: () => void;
  onOpenPane: (pane: string) => void;
}

export function PermissionCheck({
  permissions,
  onRefresh,
  onOpenPane,
}: PermissionCheckProps) {
  const items = [
    {
      key: 'screen_recording',
      title: 'Gravação de Tela (Screen Recording)',
      desc: 'Permite capturar a tela sob demanda para análise multimodal e posicionar o Modo Guia.',
      granted: permissions?.screenRecording ?? false,
    },
    {
      key: 'accessibility',
      title: 'Acessibilidade (Accessibility / CGEvent)',
      desc: 'Permite ler a árvore de elementos da interface (botões, menus) e executar cliques/atalhos nativos.',
      granted: permissions?.accessibility ?? false,
    },
    {
      key: 'automation',
      title: 'Automação (Apple Events / JXA)',
      desc: 'Habilita automação híbrida rápida com Finder, Safari, Mail, Calendar e apps do macOS.',
      granted: permissions?.automationAppleEvents ?? false,
    },
    {
      key: 'microphone',
      title: 'Microfone (Comandos de Voz)',
      desc: 'Ativado apenas enquanto você pressiona o botão de voz para ditar instruções.',
      granted: permissions?.microphone ?? false,
    },
  ];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
      <section className="od-panel" aria-labelledby="macos-permissions-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="macos-permissions-heading" className="od-section-title">
              Permissões Nativas do macOS
            </h2>
            <p className="od-section-desc">
              Ambiente detectado: <strong>{permissions?.platform ?? 'Verificando...'}</strong>
            </p>
          </div>
          <button type="button" className="od-btn od-btn-sm" onClick={onRefresh}>
            Reverificar
          </button>
        </div>

        <div>
          {items.map((item) => (
            <div key={item.key} className="od-toggle-row">
              <div>
                <div className="od-row-gap">
                  <strong style={{ fontSize: 13.5 }}>{item.title}</strong>
                  <span
                    className={`od-badge ${
                      item.granted ? 'od-badge-emerald' : 'od-badge-amber'
                    }`}
                  >
                    {item.granted ? 'Concedida' : 'Pendente'}
                  </span>
                </div>
                <p className="od-hint" style={{ margin: '3px 0 0' }}>
                  {item.desc}
                </p>
              </div>
              <button
                type="button"
                className="od-btn od-btn-sm"
                onClick={() => onOpenPane(item.key)}
              >
                Abrir Ajustes
              </button>
            </div>
          ))}
        </div>
      </section>

      <section className="od-panel" aria-labelledby="shortcuts-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="shortcuts-heading" className="od-section-title">
              Atalhos Globais &amp; Kill Switch de Hardware
            </h2>
            <p className="od-section-desc">
              Sua entrada sempre tem prioridade absoluta sobre o OpenDive.
            </p>
          </div>
        </div>

        <div className="od-toggle-row">
          <span>Chamar o OpenDive de qualquer tela do macOS</span>
          <span>
            <kbd>⌘</kbd> + <kbd>⇧</kbd> + <kbd>Space</kbd>
          </span>
        </div>
        <div className="od-toggle-row">
          <span>Kill Switch imediato (cancela qualquer ação em andamento)</span>
          <span>
            <kbd>Esc</kbd> × 2 (em até 600ms)
          </span>
        </div>
        <div className="od-toggle-row">
          <span>Enviar comando na barra de texto</span>
          <span>
            <kbd>Enter</kbd>
          </span>
        </div>
      </section>
    </div>
  );
}
