import type { ReactNode } from 'react';
import type { SettingsSection } from '../../types/opendive';
import { IconBack, IconBrain, IconClock, IconGear, IconKey, IconPlug, IconShield } from '../Icons';

export const SECTIONS: { id: SettingsSection; label: string; icon: () => React.JSX.Element }[] = [
  { id: 'ai', label: 'IA', icon: IconBrain },
  { id: 'permissions', label: 'Permissões', icon: IconKey },
  { id: 'safety', label: 'Proteção', icon: IconShield },
  { id: 'agents', label: 'Agentes', icon: IconPlug },
  { id: 'history', label: 'Histórico', icon: IconClock },
  { id: 'general', label: 'Geral', icon: IconGear },
];

interface SettingsProps {
  section: SettingsSection;
  onSectionChange: (section: SettingsSection) => void;
  onBack: () => void;
  children: ReactNode;
}

export function Settings({ section, onSectionChange, onBack, children }: SettingsProps) {
  return (
    <div className="settings">
      <aside data-tauri-drag-region>
        <button type="button" className="back" onClick={onBack}>
          <IconBack />
          Voltar à barra
        </button>
        <nav aria-label="Ajustes">
          <ul>
            {SECTIONS.map((s) => (
              <li key={s.id}>
                <button
                  type="button"
                  aria-current={s.id === section ? 'page' : undefined}
                  onClick={() => onSectionChange(s.id)}
                >
                  <s.icon />
                  {s.label}
                </button>
              </li>
            ))}
          </ul>
        </nav>
      </aside>
      <main key={section}>
        <h1 data-tauri-drag-region>{SECTIONS.find((s) => s.id === section)?.label}</h1>
        {children}
      </main>
    </div>
  );
}
