import type { ReactNode } from 'react';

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
  onChange: (checked: boolean) => void;
}

export function Switch({ id, title, detail, checked, onChange }: SwitchProps) {
  return (
    <SettingRow htmlFor={id} title={title} detail={detail}>
      <input
        id={id}
        type="checkbox"
        role="switch"
        className="switch"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
    </SettingRow>
  );
}
