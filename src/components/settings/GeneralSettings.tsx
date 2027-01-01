import type { AppConfig, ThemePreference } from '../../types/opendive';
import { SettingRow, Switch } from './parts';

interface GeneralSettingsProps {
  config: AppConfig;
  theme: ThemePreference;
  stopShortcut: boolean;
  onThemeChange: (theme: ThemePreference) => void;
  onSave: (next: AppConfig) => Promise<void>;
}

const THEMES: { id: ThemePreference; label: string }[] = [
  { id: 'system', label: 'Do sistema' },
  { id: 'light', label: 'Claro' },
  { id: 'dark', label: 'Escuro' },
];

export function GeneralSettings({
  config,
  theme,
  stopShortcut,
  onThemeChange,
  onSave,
}: GeneralSettingsProps) {
  return (
    <>
      <div className="group">
        <SettingRow title="Aparência">
          <div className="modes" role="radiogroup" aria-label="Aparência">
            {THEMES.map((t) => (
              <label key={t.id} className="mode">
                <input
                  type="radio"
                  name="theme"
                  className="sr-only"
                  checked={theme === t.id}
                  onChange={() => onThemeChange(t.id)}
                />
                {t.label}
              </label>
            ))}
          </div>
        </SettingRow>
        <SettingRow htmlFor="voice-language" title="Idioma da voz">
          <select
            id="voice-language"
            value={config.voiceLanguage}
            onChange={(e) => onSave({ ...config, voiceLanguage: e.target.value })}
          >
            <option value="pt-BR">Português (Brasil)</option>
            <option value="en-US">Inglês (EUA)</option>
            <option value="es-ES">Espanhol</option>
          </select>
        </SettingRow>
        <Switch
          id="hybrid"
          title="Preferir o caminho mais curto"
          detail="Usa scripts e o Terminal quando são mais rápidos que clicar."
          checked={config.safety.preferHybridTools}
          onChange={(v) => onSave({ ...config, safety: { ...config.safety, preferHybridTools: v } })}
        />
      </div>
      <div className="group">
        <h3>Atalhos</h3>
        <SettingRow title="Chamar o OpenDive" detail="De qualquer app.">
          <kbd>⌘⇧Espaço</kbd>
        </SettingRow>
        <SettingRow
          title="Parar tudo"
          detail={
            stopShortcut
              ? 'De qualquer app, mesmo no meio de uma ação.'
              : 'Outro app já usa este atalho. Pare pelo botão da barra ou libere o atalho lá.'
          }
        >
          {stopShortcut ? <kbd>⌘⇧Esc</kbd> : <span className="state" data-ready={false}>Indisponível</span>}
        </SettingRow>
        <SettingRow title="Parar ou recusar" detail="Com o OpenDive na frente. Para parar, duas vezes.">
          <kbd>Esc</kbd>
        </SettingRow>
      </div>
    </>
  );
}
