import { useEffect, useState } from 'react';
import { aiCopy, aiReadiness } from '../../lib/ai';
import { listModels } from '../../lib/tauriBridge';
import type { AppConfig, AuthMethod, CliBridgeStatus, ModelList, ProviderProfile } from '../../types/opendive';
import { ModelPicker } from './ModelPicker';
import { SettingRow } from './parts';

interface AiSettingsProps {
  config: AppConfig;
  clis: CliBridgeStatus[];
  onRefreshClis: () => Promise<void>;
  onSave: (next: AppConfig) => Promise<void>;
  onSaveKey: (providerId: string, key: string) => Promise<void>;
}

const GROUPS: { method: AuthMethod; title: string }[] = [
  { method: 'subscription_cli', title: 'Com a assinatura que você já paga' },
  { method: 'api_key', title: 'Com chave de API, paga por uso' },
  { method: 'local_server', title: 'No seu Mac' },
];

export function AiSettings({ config, clis, onRefreshClis, onSave, onSaveKey }: AiSettingsProps) {
  const saveProvider = (id: string, patch: Partial<ProviderProfile>) =>
    onSave({
      ...config,
      providers: config.providers.map((p) => (p.id === id ? { ...p, ...patch } : p)),
    });

  const inUse = config.providers.find((p) => p.id === config.activeProviderId);

  return (
    <>
      <p className="lead">
        Escolha quem pensa pelo OpenDive. {inUse && <strong>Em uso agora: {aiCopy(inUse).name}, com <span className="nowrap">{inUse.model}</span>.</strong>}
      </p>
      {GROUPS.map((group) => (
        <fieldset key={group.method} className="group">
          <legend>{group.title}</legend>
          {config.providers
            .filter((p) => p.authMethod === group.method)
            .map((provider) => (
              <AiRow
                key={provider.id}
                provider={provider}
                clis={clis}
                active={config.activeProviderId === provider.id}
                onActivate={() => onSave({ ...config, activeProviderId: provider.id })}
                onChange={(patch) => saveProvider(provider.id, patch)}
                onRefreshClis={onRefreshClis}
                onSaveKey={(key) => onSaveKey(provider.id, key)}
              />
            ))}
        </fieldset>
      ))}

      <div className="group">
        <SettingRow
          htmlFor="fallback"
          title="Se a principal falhar"
          detail="Quando a cota acaba ou a conexão cai, o OpenDive segue com esta."
        >
          <select
            id="fallback"
            value={config.fallbackProviderId ?? ''}
            onChange={(e) => onSave({ ...config, fallbackProviderId: e.target.value || null })}
          >
            <option value="">Parar e avisar</option>
            {config.providers
              .filter((p) => p.id !== config.activeProviderId)
              .map((p) => (
                <option key={p.id} value={p.id}>
                  {aiCopy(p).name}, {aiCopy(p).via.toLowerCase()}
                </option>
              ))}
          </select>
        </SettingRow>
      </div>
    </>
  );
}

interface AiRowProps {
  provider: ProviderProfile;
  clis: CliBridgeStatus[];
  active: boolean;
  onActivate: () => void;
  onChange: (patch: Partial<ProviderProfile>) => void;
  onRefreshClis: () => Promise<void>;
  onSaveKey: (key: string) => Promise<void>;
}

function AiRow(props: AiRowProps) {
  const { provider, clis, active } = props;
  const [open, setOpen] = useState(false);
  const [key, setKey] = useState('');
  const copy = aiCopy(provider);
  const readiness = aiReadiness(provider, clis);
  const cli = clis.find((c) => c.providerId === provider.id);
  const detailsId = `ai-${provider.id}`;
  const expanded = open || (active && !readiness.ready);

  return (
    <div className="ai-row" data-active={active}>
      <div className="ai-row-head">
        <label className="ai-pick">
          <input type="radio" name="active-ai" checked={active} onChange={props.onActivate} />
          <span>
            <strong>{copy.name}</strong>
            <small>{copy.via}</small>
          </span>
        </label>
        <span className="state" data-ready={readiness.ready || !active}>
          {readiness.label}
        </span>
        <button
          type="button"
          className="link"
          aria-expanded={expanded}
          aria-controls={detailsId}
          aria-label={`Configurar ${copy.name}, ${copy.via}`}
          onClick={() => setOpen(!expanded)}
        >
          Configurar
        </button>
      </div>

      {expanded && (
        <div id={detailsId} className="ai-details">
          {cli && !cli.installed && (
            <>
              <Command text="1. Instale pelo Terminal" command={cli.installHint} />
              <Command text="2. Entre na sua conta" command={cli.loginCommand} />
              <button type="button" className="btn btn-small" onClick={() => void props.onRefreshClis()}>
                Já instalei, procurar de novo
              </button>
            </>
          )}
          {cli?.installed && cli.outdated && (
            <>
              <Command
                text={`Atualize pelo Terminal${cli.version ? `. A versão deste Mac é a ${cli.version}` : ''}`}
                command={cli.updateCommand ?? cli.installHint}
              />
              <button type="button" className="btn btn-small" onClick={() => void props.onRefreshClis()}>
                Já atualizei, procurar de novo
              </button>
            </>
          )}
          {provider.authMethod === 'api_key' && (
            <form
              className="field"
              onSubmit={async (e) => {
                e.preventDefault();
                if (!key.trim()) return;
                await props.onSaveKey(key.trim());
                setKey('');
              }}
            >
              <label htmlFor={`key-${provider.id}`}>Chave de API</label>
              <div className="field-row">
                <input
                  id={`key-${provider.id}`}
                  type="password"
                  autoComplete="off"
                  placeholder={provider.hasApiKey ? 'Salva. Cole outra para trocar' : 'Cole a chave aqui'}
                  value={key}
                  onChange={(e) => setKey(e.target.value)}
                />
                <button type="submit" className="btn btn-small" disabled={!key.trim()}>
                  Salvar chave
                </button>
                {provider.hasApiKey && (
                  <button type="button" className="link" onClick={() => void props.onSaveKey('')}>
                    Remover
                  </button>
                )}
              </div>
              <small>Fica guardada nas Chaves do macOS.</small>
            </form>
          )}
          {provider.authMethod === 'local_server' && (
            <SavedField
              id={`url-${provider.id}`}
              label="Endereço do servidor"
              value={provider.baseUrl ?? ''}
              onSave={(baseUrl) => props.onChange({ baseUrl })}
            />
          )}
          <Models
            provider={provider}
            programVersion={cli?.version ?? null}
            outdated={cli?.outdated ?? false}
            onChange={props.onChange}
          />
          {cli?.installed && (
            <Command text="Se a IA pedir login, rode no Terminal" command={cli.loginCommand} />
          )}
        </div>
      )}
    </div>
  );
}

interface ModelsProps {
  provider: ProviderProfile;
  /** Muda quando a pessoa instala ou atualiza o programa. */
  programVersion: string | null;
  outdated: boolean;
  onChange: (patch: Partial<ProviderProfile>) => void;
}

function Models({ provider, programVersion, outdated, onChange }: ModelsProps) {
  const [list, setList] = useState<ModelList | null>(null);
  const { id, hasApiKey, baseUrl } = provider;

  // Uma chave nova, outro endereço ou o programa recém-instalado mudam a lista.
  useEffect(() => {
    let current = true;
    setList(null);
    listModels(id)
      .catch((): ModelList => ({ models: [], live: false, problem: 'Não consegui buscar a lista.' }))
      .then((found) => current && setList(found));
    return () => {
      current = false;
    };
  }, [id, hasApiKey, baseUrl, programVersion]);

  const models = list?.models ?? [];
  const unknown = list?.live
    ? [provider.model, provider.fastModel].find((m) => m && !models.some((x) => x.id === m))
    : undefined;

  return (
    <>
      <ModelPicker
        id={`model-${id}`}
        label="Modelo principal"
        detail="Assume os passos difíceis e o que não deu certo de primeira."
        value={provider.model}
        models={models}
        recommended={list?.recommended?.main}
        onPick={(model) => model && onChange({ model })}
      />
      <ModelPicker
        id={`fast-model-${id}`}
        label="Modelo dos passos simples"
        detail="Faz a maior parte do trabalho, mais rápido e gastando menos."
        value={provider.fastModel || null}
        models={models}
        emptyLabel="Usar o principal em tudo"
        recommended={list?.recommended?.fast}
        onPick={(fastModel) => onChange({ fastModel })}
      />
      <p className="models-note" role="status">
        {outdated ? 'Depois da atualização, a lista atual aparece aqui.' : modelsNote(provider, list, unknown)}
      </p>
    </>
  );
}

function modelsNote(provider: ProviderProfile, list: ModelList | null, unknown?: string | null): string {
  if (!list) return 'Buscando os modelos disponíveis…';
  if (unknown) return `“${unknown}” não está na lista atual. Se a IA recusar, escolha outro.`;
  if (provider.kind === 'gemini_cli') {
    return 'O Google trocou este programa pelo Antigravity nas contas pessoais. Se ele não responder, use o Gemini com chave de API.';
  }
  if (list.live) {
    return provider.authMethod === 'subscription_cli'
      ? 'Lista lida agora do programa instalado. Seu plano pode não ter todos.'
      : 'Lista lida agora do serviço.';
  }
  const known = list.models.length > 0 ? ' Por enquanto, estes são os que eu conheço.' : ' Você pode digitar o nome.';
  return `${list.problem ?? ''}${known}`.trim();
}

/** Salva ao sair do campo ou com Enter. Cada gravação consulta as Chaves do macOS, então não pode ser a cada tecla. */
function SavedField(props: { id: string; label: string; value: string; onSave: (v: string) => void }) {
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    const next = draft?.trim();
    if (next && next !== props.value) props.onSave(next);
    setDraft(null);
  };
  return (
    <div className="field">
      <label htmlFor={props.id}>{props.label}</label>
      <input
        id={props.id}
        className="mono"
        value={draft ?? props.value}
        spellCheck={false}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
      />
    </div>
  );
}

function Command({ text, command }: { text: string; command: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(command);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // Sem acesso à área de transferência, o comando continua visível para copiar à mão.
    }
  };
  return (
    <div className="command">
      <span>{text}</span>
      <code>{command}</code>
      <button type="button" className="link" onClick={copy}>
        {copied ? 'Copiado' : 'Copiar'}
      </button>
    </div>
  );
}
