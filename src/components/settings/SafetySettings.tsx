import { useState } from 'react';
import type { AppConfig, SafetyPolicy } from '../../types/opendive';
import { SettingRow, Switch } from './parts';

interface SafetySettingsProps {
  config: AppConfig;
  onSave: (next: AppConfig) => Promise<void>;
}

type ListKey = 'blockedApps' | 'blockedTitleKeywords';

export function SafetySettings({ config, onSave }: SafetySettingsProps) {
  const { safety } = config;
  const [removed, setRemoved] = useState<{ key: ListKey; item: string } | null>(null);
  const update = (patch: Partial<SafetyPolicy>) =>
    onSave({ ...config, safety: { ...safety, ...patch } });

  const add = (key: ListKey, item: string) => {
    if (!safety[key].includes(item)) void update({ [key]: [...safety[key], item] });
    setRemoved(null);
  };
  const remove = (key: ListKey, item: string) => {
    void update({ [key]: safety[key].filter((i) => i !== item) });
    setRemoved({ key, item });
  };

  return (
    <>
      <p className="lead">Estas regras valem nos três modos, inclusive quando o OpenDive faz sozinho.</p>

      <div className="group">
        <h3>Nunca olhar para</h3>
        <ProtectedList
          id="blocked-apps"
          label="Aplicativos"
          placeholder="Nome do app"
          items={safety.blockedApps}
          onAdd={(v) => add('blockedApps', v)}
          onRemove={(v) => remove('blockedApps', v)}
        />
        <ProtectedList
          id="blocked-titles"
          label="Janelas com estas palavras no título"
          placeholder="Uma palavra do título"
          items={safety.blockedTitleKeywords}
          onAdd={(v) => add('blockedTitleKeywords', v)}
          onRemove={(v) => remove('blockedTitleKeywords', v)}
        />
        {removed && (
          <p className="undo" role="status">
            {removed.item} deixou de ser protegido.
            <button type="button" className="link" onClick={() => add(removed.key, removed.item)}>
              Desfazer
            </button>
          </p>
        )}
      </div>

      <div className="group">
        <h3>Sempre perguntar antes de</h3>
        <Switch
          id="ask-shell"
          title="Rodar comandos e scripts"
          detail="Desligado, só passa direto o que apenas lista informações, como ls e du."
          checked={safety.requireApprovalForShell}
          onChange={(v) => update({ requireApprovalForShell: v })}
        />
        <Switch
          id="ask-destructive"
          title="Apagar"
          detail="Botões como Excluir e Lixeira, e o atalho ⌘⌫."
          checked={safety.requireApprovalForDestructive}
          onChange={(v) => update({ requireApprovalForDestructive: v })}
        />
        <Switch
          id="ask-send"
          title="Enviar, publicar ou pagar"
          detail="Inclui apertar Enter em apps de conversa e e-mail."
          checked={safety.requireApprovalForExternalSend}
          onChange={(v) => update({ requireApprovalForExternalSend: v })}
        />
      </div>

      <div className="group">
        <h3>Durante a tarefa</h3>
        <Switch
          id="scan-injection"
          title="Avisar sobre textos que tentam enganar a IA"
          detail="Quando encontra uma ordem escondida na tela, pergunta antes de cada ação."
          checked={safety.scanPromptInjection}
          onChange={(v) => update({ scanPromptInjection: v })}
        />
        <SettingRow
          htmlFor="max-steps"
          title="Parar depois de"
          detail="Evita que uma tarefa confusa continue sem fim."
        >
          <select
            id="max-steps"
            value={safety.maxStepsPerTask}
            onChange={(e) => update({ maxStepsPerTask: Number(e.target.value) })}
          >
            {[...new Set([5, 10, 15, 25, 40, safety.maxStepsPerTask])]
              .sort((a, b) => a - b)
              .map((n) => (
                <option key={n} value={n}>
                  {n} passos
                </option>
              ))}
          </select>
        </SettingRow>
      </div>
    </>
  );
}

interface ProtectedListProps {
  id: string;
  label: string;
  placeholder: string;
  items: string[];
  onAdd: (item: string) => void;
  onRemove: (item: string) => void;
}

function ProtectedList({ id, label, placeholder, items, onAdd, onRemove }: ProtectedListProps) {
  const [draft, setDraft] = useState('');
  return (
    <form
      className="protected"
      onSubmit={(e) => {
        e.preventDefault();
        if (!draft.trim()) return;
        onAdd(draft.trim());
        setDraft('');
      }}
    >
      <label htmlFor={id}>{label}</label>
      <ul>
        {items.map((item) => (
          <li key={item}>
            {item}
            <button type="button" aria-label={`Deixar de proteger ${item}`} onClick={() => onRemove(item)}>
              ×
            </button>
          </li>
        ))}
        <li className="protected-add">
          <input
            id={id}
            value={draft}
            placeholder={placeholder}
            onChange={(e) => setDraft(e.target.value)}
          />
          {draft.trim() && (
            <button type="submit" className="link">
              Proteger
            </button>
          )}
        </li>
      </ul>
    </form>
  );
}
