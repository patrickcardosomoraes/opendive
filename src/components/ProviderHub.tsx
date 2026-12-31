import { useState } from 'react';
import type { AppConfig, CliBridgeStatus, ProviderProfile } from '../types/opendive';

interface ProviderHubProps {
  config: AppConfig;
  cliStatuses: CliBridgeStatus[];
  onRefreshClis: () => void;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onSaveApiKey: (providerId: string, apiKey: string) => Promise<void>;
}

export function ProviderHub({
  config,
  cliStatuses,
  onRefreshClis,
  onSaveConfig,
  onSaveApiKey,
}: ProviderHubProps) {
  const [keyDrafts, setKeyDrafts] = useState<Record<string, string>>({});
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  const subProviders = config.providers.filter((p) => p.authMethod === 'subscription_cli');
  const apiProviders = config.providers.filter((p) => p.authMethod === 'api_key');
  const localProviders = config.providers.filter((p) => p.authMethod === 'local_server');

  const activateProvider = async (providerId: string) => {
    await onSaveConfig({ ...config, activeProviderId: providerId });
    const name = config.providers.find((p) => p.id === providerId)?.name ?? providerId;
    setStatusMessage(`Provedor ativo alterado para ${name}.`);
  };

  const updateProviderField = async (
    providerId: string,
    patch: Partial<ProviderProfile>
  ) => {
    const next: AppConfig = {
      ...config,
      providers: config.providers.map((p) =>
        p.id === providerId ? { ...p, ...patch } : p
      ),
    };
    await onSaveConfig(next);
  };

  const handleSaveKey = async (providerId: string) => {
    const draft = (keyDrafts[providerId] ?? '').trim();
    if (!draft) return;
    await onSaveApiKey(providerId, draft);
    setKeyDrafts((prev) => ({ ...prev, [providerId]: '' }));
    setStatusMessage('Chave salva com segurança no Keychain do macOS.');
  };

  const handleRemoveKey = async (providerId: string) => {
    await onSaveApiKey(providerId, '');
    setStatusMessage('Chave removida.');
  };

  const copyCommand = async (cmd: string) => {
    try {
      await navigator.clipboard.writeText(cmd);
      setStatusMessage(`Comando copiado: ${cmd}`);
    } catch {
      setStatusMessage(`Execute no Terminal: ${cmd}`);
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
      {statusMessage && (
        <div role="status" aria-live="polite" className="od-badge od-badge-emerald">
          {statusMessage}
        </div>
      )}

      {/* 1. Subscriptions via Official CLIs */}
      <section className="od-panel" aria-labelledby="sub-providers-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="sub-providers-heading" className="od-section-title">
              Suas Assinaturas (via CLIs Oficiais)
            </h2>
            <p className="od-section-desc">
              Use suas assinaturas Claude Pro/Max, ChatGPT Plus/Pro ou Google AI diretamente através
              dos CLIs oficiais autenticados na sua conta — sem gambiarra de cookies nem cobrança dupla.
            </p>
          </div>
          <button type="button" className="od-btn od-btn-sm" onClick={onRefreshClis}>
            Detectar CLIs
          </button>
        </div>

        <div className="od-provider-grid">
          {subProviders.map((provider) => {
            const cli = cliStatuses.find((c) => c.providerId === provider.id);
            const isActive = config.activeProviderId === provider.id;

            return (
              <article
                key={provider.id}
                className="od-provider-card"
                data-active={isActive}
              >
                <div className="od-row-between">
                  <strong style={{ fontSize: 13.5 }}>{provider.name}</strong>
                  <span
                    className={`od-badge ${
                      cli?.installed ? 'od-badge-emerald' : 'od-badge-amber'
                    }`}
                  >
                    {cli?.installed ? 'CLI detectado' : 'Não instalado'}
                  </span>
                </div>

                <p className="od-section-desc" style={{ margin: 0 }}>
                  {provider.description}
                </p>

                <div className="od-field">
                  <label htmlFor={`model-${provider.id}`} className="od-label">
                    Modelo principal
                  </label>
                  <input
                    id={`model-${provider.id}`}
                    className="od-input od-input-mono"
                    value={provider.model}
                    onChange={(e) =>
                      updateProviderField(provider.id, { model: e.target.value })
                    }
                  />
                </div>

                {cli && (
                  <div className="od-event-code" style={{ marginTop: 0 }}>
                    {cli.installed
                      ? `${cli.version ?? cli.binary} · login: ${cli.loginCommand}`
                      : `Instale: ${cli.installHint}`}
                  </div>
                )}

                <div className="od-row-between" style={{ marginTop: 'auto' }}>
                  <button
                    type="button"
                    className="od-btn od-btn-sm"
                    onClick={() =>
                      copyCommand(cli?.installed ? cli.loginCommand : cli?.installHint ?? '')
                    }
                  >
                    {cli?.installed ? 'Copiar login' : 'Copiar instalação'}
                  </button>

                  <button
                    type="button"
                    className={`od-btn od-btn-sm ${isActive ? '' : 'od-btn-primary'}`}
                    disabled={isActive}
                    onClick={() => activateProvider(provider.id)}
                  >
                    {isActive ? 'Ativo' : 'Usar assinatura'}
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      </section>

      {/* 2. Direct APIs (BYOK) */}
      <section className="od-panel" aria-labelledby="api-providers-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="api-providers-heading" className="od-section-title">
              APIs Diretas (BYOK — Menor Latência &amp; Visão Nativa)
            </h2>
            <p className="od-section-desc">
              Ideal para controle rápido quadro a quadro. As chaves são armazenadas no Keychain do macOS.
            </p>
          </div>
        </div>

        <div className="od-provider-grid-2">
          {apiProviders.map((provider) => {
            const isActive = config.activeProviderId === provider.id;
            const draft = keyDrafts[provider.id] ?? '';

            return (
              <article
                key={provider.id}
                className="od-provider-card"
                data-active={isActive}
              >
                <div className="od-row-between">
                  <strong style={{ fontSize: 13.5 }}>{provider.name}</strong>
                  <span
                    className={`od-badge ${
                      provider.hasApiKey ? 'od-badge-emerald' : ''
                    }`}
                  >
                    {provider.hasApiKey ? 'Chave no Keychain' : 'Sem chave'}
                  </span>
                </div>

                <p className="od-section-desc" style={{ margin: 0 }}>
                  {provider.description}
                </p>

                <div className="od-field">
                  <label htmlFor={`model-${provider.id}`} className="od-label">
                    Modelo
                  </label>
                  <input
                    id={`model-${provider.id}`}
                    className="od-input od-input-mono"
                    value={provider.model}
                    onChange={(e) =>
                      updateProviderField(provider.id, { model: e.target.value })
                    }
                  />
                </div>

                <div className="od-field">
                  <label htmlFor={`key-${provider.id}`} className="od-label">
                    Chave de API
                  </label>
                  <div className="od-row-gap">
                    <input
                      id={`key-${provider.id}`}
                      type="password"
                      autoComplete="off"
                      className="od-input od-input-mono"
                      style={{ flex: 1, minWidth: 0 }}
                      placeholder={
                        provider.hasApiKey ? '••••••••••••••••' : 'Cole sua API key...'
                      }
                      value={draft}
                      onChange={(e) =>
                        setKeyDrafts((prev) => ({
                          ...prev,
                          [provider.id]: e.target.value,
                        }))
                      }
                    />
                    <button
                      type="button"
                      className="od-btn od-btn-sm"
                      disabled={!draft.trim()}
                      onClick={() => handleSaveKey(provider.id)}
                    >
                      Salvar
                    </button>
                  </div>
                </div>

                <div className="od-row-between" style={{ marginTop: 'auto' }}>
                  {provider.hasApiKey ? (
                    <button
                      type="button"
                      className="od-btn od-btn-sm od-btn-ghost"
                      onClick={() => handleRemoveKey(provider.id)}
                    >
                      Remover chave
                    </button>
                  ) : (
                    <span className="od-hint">Armazenamento local seguro</span>
                  )}

                  <button
                    type="button"
                    className={`od-btn od-btn-sm ${isActive ? '' : 'od-btn-primary'}`}
                    disabled={isActive}
                    onClick={() => activateProvider(provider.id)}
                  >
                    {isActive ? 'Ativo' : 'Ativar'}
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      </section>

      {/* 3. Local Models & Smart Routing */}
      <section className="od-panel" aria-labelledby="local-routing-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="local-routing-heading" className="od-section-title">
              Modelos Locais (Apple Silicon) &amp; Roteamento Inteligente
            </h2>
            <p className="od-section-desc">
              Execute modelos multimodais offline via Ollama/MLX ou configure fallback automático entre provedores.
            </p>
          </div>
        </div>

        {localProviders.map((provider) => {
          const isActive = config.activeProviderId === provider.id;
          return (
            <div
              key={provider.id}
              className="od-provider-card"
              data-active={isActive}
              style={{ marginBottom: 14 }}
            >
              <div className="od-row-between">
                <div>
                  <strong style={{ fontSize: 13.5 }}>{provider.name}</strong>
                  <p className="od-section-desc" style={{ margin: '2px 0 0' }}>
                    {provider.description}
                  </p>
                </div>
                <button
                  type="button"
                  className={`od-btn od-btn-sm ${isActive ? '' : 'od-btn-primary'}`}
                  disabled={isActive}
                  onClick={() => activateProvider(provider.id)}
                >
                  {isActive ? 'Ativo' : 'Usar Local'}
                </button>
              </div>
              <div className="od-provider-grid" style={{ marginTop: 6 }}>
                <div className="od-field">
                  <label htmlFor="local-endpoint" className="od-label">
                    Endpoint OpenAI-compatible
                  </label>
                  <input
                    id="local-endpoint"
                    className="od-input od-input-mono"
                    value={provider.baseUrl ?? ''}
                    onChange={(e) =>
                      updateProviderField(provider.id, { baseUrl: e.target.value })
                    }
                  />
                </div>
                <div className="od-field">
                  <label htmlFor="local-model" className="od-label">
                    Modelo local (visão)
                  </label>
                  <input
                    id="local-model"
                    className="od-input od-input-mono"
                    value={provider.model}
                    onChange={(e) =>
                      updateProviderField(provider.id, { model: e.target.value })
                    }
                  />
                </div>
              </div>
            </div>
          );
        })}

        <div className="od-toggle-row">
          <div>
            <label htmlFor="smart-routing-toggle" className="od-label">
              Roteamento rápido em passos simples
            </label>
            <p className="od-hint" style={{ margin: '2px 0 0' }}>
              Usa automaticamente o modelo rápido do provedor ativo para economizar cota e reduzir latência.
            </p>
          </div>
          <input
            id="smart-routing-toggle"
            type="checkbox"
            className="od-checkbox"
            checked={config.smartRoutingEnabled}
            onChange={(e) =>
              onSaveConfig({ ...config, smartRoutingEnabled: e.target.checked })
            }
          />
        </div>

        <div className="od-toggle-row">
          <div style={{ flex: 1 }}>
            <label htmlFor="fallback-provider-select" className="od-label">
              Provedor de Fallback automático
            </label>
            <p className="od-hint" style={{ margin: '2px 0 0' }}>
              Se a cota da assinatura ou API principal falhar, alterna automaticamente para este provedor.
            </p>
          </div>
          <select
            id="fallback-provider-select"
            className="od-select"
            value={config.fallbackProviderId ?? ''}
            onChange={(e) =>
              onSaveConfig({
                ...config,
                fallbackProviderId: e.target.value || null,
              })
            }
          >
            <option value="">Nenhum</option>
            {config.providers.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </div>
      </section>
    </div>
  );
}
