import { useState } from 'react';
import type { AppConfig, AuditEntry, SafetyPolicy } from '../types/opendive';

interface SafetyGuardProps {
  config: AppConfig;
  auditLog: AuditEntry[];
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onClearAudit: () => Promise<void>;
  onRefreshAudit: () => Promise<void>;
}

export function SafetyGuard({
  config,
  auditLog,
  onSaveConfig,
  onClearAudit,
  onRefreshAudit,
}: SafetyGuardProps) {
  const [newApp, setNewApp] = useState('');
  const [newKeyword, setNewKeyword] = useState('');

  const updateSafety = async (patch: Partial<SafetyPolicy>) => {
    await onSaveConfig({
      ...config,
      safety: { ...config.safety, ...patch },
    });
  };

  const addBlockedApp = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newApp.trim();
    if (!trimmed || config.safety.blockedApps.includes(trimmed)) return;
    await updateSafety({
      blockedApps: [...config.safety.blockedApps, trimmed],
    });
    setNewApp('');
  };

  const removeBlockedApp = async (app: string) => {
    await updateSafety({
      blockedApps: config.safety.blockedApps.filter((item) => item !== app),
    });
  };

  const addBlockedKeyword = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newKeyword.trim();
    if (!trimmed || config.safety.blockedTitleKeywords.includes(trimmed)) return;
    await updateSafety({
      blockedTitleKeywords: [...config.safety.blockedTitleKeywords, trimmed],
    });
    setNewKeyword('');
  };

  const removeBlockedKeyword = async (kw: string) => {
    await updateSafety({
      blockedTitleKeywords: config.safety.blockedTitleKeywords.filter((item) => item !== kw),
    });
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
      <section className="od-panel" aria-labelledby="privacy-blocklist-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="privacy-blocklist-heading" className="od-section-title">
              Bloqueio Automático por Privacidade
            </h2>
            <p className="od-section-desc">
              Quando qualquer aplicativo ou janela abaixo estiver em foco, o OpenDive bloqueia a captura
              antes mesmo de tirar screenshot ou chamar qualquer LLM.
            </p>
          </div>
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))', gap: 18 }}>
          <div>
            <form onSubmit={addBlockedApp} className="od-field">
              <label htmlFor="blocked-app-input" className="od-label">
                Aplicativos bloqueados
              </label>
              <div className="od-row-gap">
                <input
                  id="blocked-app-input"
                  className="od-input"
                  style={{ flex: 1 }}
                  placeholder="Ex.: 1Password, Banking App..."
                  value={newApp}
                  onChange={(e) => setNewApp(e.target.value)}
                />
                <button type="submit" className="od-btn od-btn-sm">
                  Adicionar
                </button>
              </div>
            </form>
            <div className="od-row-gap" style={{ marginTop: 10 }}>
              {config.safety.blockedApps.map((app) => (
                <button
                  key={app}
                  type="button"
                  className="od-chip-btn"
                  aria-label={`Remover ${app} da lista de bloqueio`}
                  onClick={() => removeBlockedApp(app)}
                >
                  {app} ×
                </button>
              ))}
            </div>
          </div>

          <div>
            <form onSubmit={addBlockedKeyword} className="od-field">
              <label htmlFor="blocked-keyword-input" className="od-label">
                Termos protegidos em títulos de janela
              </label>
              <div className="od-row-gap">
                <input
                  id="blocked-keyword-input"
                  className="od-input"
                  style={{ flex: 1 }}
                  placeholder="Ex.: Nubank, Checkout, Folha..."
                  value={newKeyword}
                  onChange={(e) => setNewKeyword(e.target.value)}
                />
                <button type="submit" className="od-btn od-btn-sm">
                  Adicionar
                </button>
              </div>
            </form>
            <div className="od-row-gap" style={{ marginTop: 10 }}>
              {config.safety.blockedTitleKeywords.map((kw) => (
                <button
                  key={kw}
                  type="button"
                  className="od-chip-btn"
                  aria-label={`Remover termo ${kw} da lista de bloqueio`}
                  onClick={() => removeBlockedKeyword(kw)}
                >
                  {kw} ×
                </button>
              ))}
            </div>
          </div>
        </div>
      </section>

      <section className="od-panel" aria-labelledby="guardrails-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="guardrails-heading" className="od-section-title">
              Guardrails de Execução
            </h2>
            <p className="od-section-desc">
              Controles que garantem supervisão humana real em ações críticas.
            </p>
          </div>
        </div>

        <div className="od-toggle-row">
          <div>
            <label htmlFor="guard-shell" className="od-label">
              Confirmar comandos de Terminal e AppleScript
            </label>
            <p className="od-hint" style={{ margin: '2px 0 0' }}>
              Abre um diálogo nativo antes de executar comandos shell ou scripts no macOS.
            </p>
          </div>
          <input
            id="guard-shell"
            type="checkbox"
            className="od-checkbox"
            checked={config.safety.requireApprovalForShell}
            onChange={(e) => updateSafety({ requireApprovalForShell: e.target.checked })}
          />
        </div>

        <div className="od-toggle-row">
          <div>
            <label htmlFor="guard-destructive" className="od-label">
              Confirmar cliques destrutivos (Excluir, Apagar, Lixeira)
            </label>
            <p className="od-hint" style={{ margin: '2px 0 0' }}>
              Pausa antes de acionar botões ou atalhos como Cmd+Delete.
            </p>
          </div>
          <input
            id="guard-destructive"
            type="checkbox"
            className="od-checkbox"
            checked={config.safety.requireApprovalForDestructive}
            onChange={(e) =>
              updateSafety({ requireApprovalForDestructive: e.target.checked })
            }
          />
        </div>

        <div className="od-toggle-row">
          <div>
            <label htmlFor="guard-external" className="od-label">
              Confirmar envios externos e pagamentos (Enviar, Publicar, Pagar)
            </label>
            <p className="od-hint" style={{ margin: '2px 0 0' }}>
              Evita envio acidental de mensagens, e-mails ou compras sem sua revisão.
            </p>
          </div>
          <input
            id="guard-external"
            type="checkbox"
            className="od-checkbox"
            checked={config.safety.requireApprovalForExternalSend}
            onChange={(e) =>
              updateSafety({ requireApprovalForExternalSend: e.target.checked })
            }
          />
        </div>

        <div className="od-toggle-row">
          <div>
            <label htmlFor="guard-injection" className="od-label">
              Scanner de Prompt Injection na tela
            </label>
            <p className="od-hint" style={{ margin: '2px 0 0' }}>
              Detecta e sinaliza textos maliciosos escondidos em sites ou e-mails antes de agir.
            </p>
          </div>
          <input
            id="guard-injection"
            type="checkbox"
            className="od-checkbox"
            checked={config.safety.scanPromptInjection}
            onChange={(e) => updateSafety({ scanPromptInjection: e.target.checked })}
          />
        </div>

        <div className="od-toggle-row">
          <div>
            <label htmlFor="guard-hybrid" className="od-label">
              Preferir automação híbrida (AppleScript / Shell / Accessibility)
            </label>
            <p className="od-hint" style={{ margin: '2px 0 0' }}>
              Resolve tarefas mais rápido e com menos tokens do que simular cliques em pixels.
            </p>
          </div>
          <input
            id="guard-hybrid"
            type="checkbox"
            className="od-checkbox"
            checked={config.safety.preferHybridTools}
            onChange={(e) => updateSafety({ preferHybridTools: e.target.checked })}
          />
        </div>
      </section>

      <section className="od-panel" aria-labelledby="audit-log-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="audit-log-heading" className="od-section-title">
              Auditoria Local ({auditLog.length})
            </h2>
            <p className="od-section-desc">
              Registro em JSONL salvo exclusivamente no seu Mac — nenhum vídeo ou áudio é retido.
            </p>
          </div>
          <div className="od-row-gap">
            <button type="button" className="od-btn od-btn-sm" onClick={onRefreshAudit}>
              Atualizar
            </button>
            <button
              type="button"
              className="od-btn od-btn-sm od-btn-ghost"
              disabled={auditLog.length === 0}
              onClick={onClearAudit}
            >
              Limpar registro
            </button>
          </div>
        </div>

        <div className="od-table-wrap">
          <table className="od-table">
            <caption className="visually-hidden">Registro local de ações executadas pelo OpenDive</caption>
            <thead>
              <tr>
                <th scope="col">Horário</th>
                <th scope="col">App</th>
                <th scope="col">Provedor</th>
                <th scope="col">Resumo</th>
                <th scope="col">Status</th>
              </tr>
            </thead>
            <tbody>
              {auditLog.length === 0 ? (
                <tr>
                  <td colSpan={5} style={{ color: 'var(--text-muted)' }}>
                    Nenhuma ação registrada ainda.
                  </td>
                </tr>
              ) : (
                auditLog.map((entry) => (
                  <tr key={entry.id}>
                    <td style={{ whiteSpace: 'nowrap' }}>
                      {new Date(entry.timestamp).toLocaleTimeString('pt-BR')}
                    </td>
                    <td>{entry.activeApp}</td>
                    <td className="od-input-mono">{entry.providerId}</td>
                    <td>{entry.summary}</td>
                    <td>
                      <span
                        className={`od-badge ${
                          entry.outcome.includes('blocked') || entry.outcome.includes('rejected')
                            ? 'od-badge-danger'
                            : 'od-badge-emerald'
                        }`}
                      >
                        {entry.outcome}
                      </span>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
