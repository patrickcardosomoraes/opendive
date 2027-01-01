import { useState } from 'react';
import { checkJevKey } from '../../lib/tauriBridge';
import type { AppConfig } from '../../types/opendive';
import { KeyField, Switch } from './parts';

interface JevSettingsProps {
  config: AppConfig;
  onSave: (next: AppConfig) => Promise<void>;
  onSaveKey: (providerId: string, key: string) => Promise<void>;
}

/** O Jev só escolhe o próximo botão. Quem planeja, escreve e responde continua sendo a IA principal. */
export function JevSettings({ config, onSave, onSaveKey }: JevSettingsProps) {
  const { enabled, hasApiKey } = config.jev;
  const [told, setTold] = useState<{ text: string; ok: boolean } | null>(null);

  const saveKey = async (key: string) => {
    setTold(null);
    try {
      await onSaveKey('jev', key);
      if (!key) return;
      setTold({ text: 'Conferindo a chave…', ok: true });
      await checkJevKey();
      setTold({ text: 'A chave funciona. Agora é só ligar.', ok: true });
    } catch (err) {
      setTold({ text: err instanceof Error ? err.message : String(err), ok: false });
    }
  };

  return (
    <fieldset className="group">
      <legend>Jev, para clicar mais rápido</legend>
      <Switch
        id="jev-on"
        title="Deixar o Jev escolher o próximo botão"
        detail={hasApiKey ? 'Na dúvida, quem decide é a IA principal. As autorizações continuam iguais.' : 'Cole a sua chave primeiro.'}
        checked={enabled}
        disabled={!hasApiKey}
        onChange={(on) => void onSave({ ...config, jev: { ...config.jev, enabled: on } })}
      />
      <KeyField id="jev" label="Chave do Jev" hasKey={hasApiKey} onSaveKey={saveKey} />
      {told && (
        <p className="models-note" role={told.ok ? 'status' : 'alert'}>
          {told.text}
        </p>
      )}
      <p className="models-note">
        Com o Jev ligado, vão para a TypeSafe, que faz o Jev: o seu pedido, os passos já feitos, o nome do app e os nomes dos botões e das
        seções dos Ajustes do Sistema que estão na tela. Não vão a imagem da
        tela, o texto das páginas nem o que você digita nos apps. A cobrança é por uso, na sua conta de lá.
      </p>
    </fieldset>
  );
}
