import { useState, type ReactNode } from 'react';

interface SettingRowProps {
  htmlFor?: string;
  title: string;
  detail?: string;
  children: ReactNode;
}

export function SettingRow({ htmlFor, title, detail, children }: SettingRowProps) {
  return (
    <div className="row">
      <div className="row-text">
        {htmlFor ? <label htmlFor={htmlFor}>{title}</label> : <span>{title}</span>}
        {detail && <small>{detail}</small>}
      </div>
      {children}
    </div>
  );
}

interface SwitchProps {
  id: string;
  title: string;
  detail?: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}

export function Switch({ id, title, detail, checked, disabled, onChange }: SwitchProps) {
  return (
    <SettingRow htmlFor={id} title={title} detail={detail}>
      <input
        id={id}
        type="checkbox"
        role="switch"
        className="switch"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
    </SettingRow>
  );
}

interface KeyFieldProps {
  id: string;
  label: string;
  hasKey?: boolean;
  /** Uma chave vazia remove a que estava salva. */
  onSaveKey: (key: string) => Promise<void>;
}

/** A chave só passa por aqui na ida: depois de salva, ela não volta para a tela. */
export function KeyField({ id, label, hasKey, onSaveKey }: KeyFieldProps) {
  const [key, setKey] = useState('');
  return (
    <form
      className="field"
      onSubmit={async (e) => {
        e.preventDefault();
        if (!key.trim()) return;
        await onSaveKey(key.trim());
        setKey('');
      }}
    >
      <label htmlFor={`key-${id}`}>{label}</label>
      <div className="field-row">
        <input
          id={`key-${id}`}
          type="password"
          autoComplete="off"
          placeholder={hasKey ? 'Salva. Cole outra para trocar' : 'Cole a chave aqui'}
          value={key}
          onChange={(e) => setKey(e.target.value)}
        />
        <button type="submit" className="btn btn-small" disabled={!key.trim()}>
          Salvar chave
        </button>
        {hasKey && (
          <button type="button" className="link" onClick={() => void onSaveKey('')}>
            Remover
          </button>
        )}
      </div>
      <small>Fica guardada nas Chaves do macOS.</small>
    </form>
  );
}
