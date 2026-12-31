import { useCallback, useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react';
import { Chat } from './components/Chat';
import { Composer } from './components/Composer';
import { IconNew, Mark } from './components/Icons';
import { Welcome } from './components/Welcome';
import { AiSettings } from './components/settings/AiSettings';
import { GeneralSettings } from './components/settings/GeneralSettings';
import { HistorySettings } from './components/settings/HistorySettings';
import { PermissionSettings } from './components/settings/PermissionSettings';
import { SafetySettings } from './components/settings/SafetySettings';
import { Settings } from './components/settings/Settings';
import { activeProvider, aiCopy, aiReadiness } from './lib/ai';
import {
  conversationReducer,
  EMPTY_CONVERSATION,
  isActive,
  type SessionStatus,
} from './lib/session';
import * as bridge from './lib/tauriBridge';
import { closeSettingsFrame, fitBar, hideBar, holdToWindow, openSettingsFrame, workOn } from './lib/windowFrame';
import type {
  AgentMode,
  AppConfig,
  AuditEntry,
  CliBridgeStatus,
  PermissionStatus,
  SettingsSection,
  ThemePreference,
} from './types/opendive';

const THEME_KEY = 'opendive.theme';
const DOUBLE_ESC_MS = 600;

const HEADLINE: Partial<Record<SessionStatus, string>> = {
  running: 'Trabalhando',
  approval: 'Sua vez',
  question: 'Sua vez',
};

function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function readTheme(): ThemePreference {
  const saved = localStorage.getItem(THEME_KEY);
  return saved === 'light' || saved === 'dark' ? saved : 'system';
}

export function App() {
  const [settings, setSettings] = useState<SettingsSection | null>(null);
  const [theme, setTheme] = useState<ThemePreference>(readTheme);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [permissions, setPermissions] = useState<PermissionStatus | null>(null);
  const [askedPermissions, setAskedPermissions] = useState<ReadonlySet<string>>(new Set());
  const [clis, setClis] = useState<CliBridgeStatus[] | null>(null);
  const [history, setHistory] = useState<AuditEntry[]>([]);
  const [chat, dispatch] = useReducer(conversationReducer, EMPTY_CONVERSATION);
  const [hasMarks, setHasMarks] = useState(false);
  const [focusSignal, setFocusSignal] = useState(0);
  const [draft, setDraft] = useState({ text: '', id: 0 });
  const [bootError, setBootError] = useState<string | null>(null);

  const barRef = useRef<HTMLDivElement>(null);
  const lastEsc = useRef(0);
  const active = isActive(chat.status);

  useEffect(() => {
    if (theme === 'system') delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = theme;
    localStorage.setItem(THEME_KEY, theme);
  }, [theme]);

  const refreshHistory = useCallback(async () => setHistory(await bridge.getAuditLog(50)), []);
  const refreshClis = useCallback(async () => setClis(await bridge.detectCliBridges()), []);
  const refreshPermissions = useCallback(
    async () => setPermissions(await bridge.checkPermissions()),
    []
  );

  useEffect(() => {
    bridge.getConfig().then(setConfig, (err) => setBootError(errorText(err)));
    // Cada leitura é independente: uma falha aqui não pode impedir a barra de abrir.
    void Promise.allSettled([refreshClis(), refreshHistory()]);
  }, [refreshClis, refreshHistory]);

  // Quem volta do painel do macOS acabou de mudar uma permissão.
  useEffect(() => {
    const onFocus = () => {
      void refreshPermissions();
      // A IA já fica aberta enquanto a pessoa escreve.
      void bridge.prepareAi();
    };
    onFocus();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [refreshPermissions]);

  const clearMarks = useCallback(async () => {
    setHasMarks(false);
    await bridge.clearOverlay();
  }, []);

  useEffect(() => {
    let cancelled = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (cancelled ? stop() : stops.push(stop));

    void bridge
      .subscribeSessionEvents((ev) => {
        if (cancelled) return;
        dispatch(ev);
        if (ev.kind === 'perceived' && ev.work_frame) workOn(ev.work_frame);
        if (['completed', 'stopped', 'blocked', 'error'].includes(ev.kind)) workOn(null);
        if (ev.kind === 'overlay_updated') setHasMarks(ev.annotations.length > 0);
        if (ev.kind === 'stopped') void clearMarks();
        if (['completed', 'stopped', 'blocked', 'error'].includes(ev.kind)) void refreshHistory();
      })
      .then(keep);
    void bridge
      .subscribeFocusCommandBar(() => {
        if (cancelled) return;
        setSettings(null);
        setFocusSignal((n) => n + 1);
      })
      .then(keep);

    return () => {
      cancelled = true;
      stops.forEach((stop) => stop());
    };
  }, [refreshHistory, clearMarks]);

  const decide = useCallback(async (requestId: string, approved: boolean) => {
    dispatch({ kind: 'approval_answered', approved });
    await bridge.resolveApproval(requestId, approved);
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (chat.status === 'approval' && chat.approval) {
        void decide(chat.approval.requestId, false);
      } else if (active) {
        const now = Date.now();
        if (now - lastEsc.current <= DOUBLE_ESC_MS) void bridge.stopAgent();
        lastEsc.current = now;
      } else if (settings) {
        setSettings(null);
      } else {
        void hideBar();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [active, chat.status, chat.approval, settings, decide]);

  // A janela acompanha o tamanho do que está na barra.
  useLayoutEffect(() => {
    if (settings) {
      void openSettingsFrame();
      return closeSettingsFrame;
    }
    const bar = barRef.current;
    if (!bar) return;
    const fit = () => void fitBar(holdToWindow(bar));
    fit();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(fit);
    observer.observe(bar);
    window.addEventListener('resize', fit);
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', fit);
    };
  }, [settings, config === null]);

  const saveConfig = async (next: AppConfig) => setConfig(await bridge.saveConfig(next));
  const saveKey = async (id: string, key: string) => setConfig(await bridge.saveApiKey(id, key));
  const openPane = (pane: string) => {
    setAskedPermissions((prev) => new Set(prev).add(pane));
    void bridge.openPermissionSettings(pane).then(refreshPermissions, refreshPermissions);
  };
  const reopen = () =>
    void bridge.reopenApp().catch((err) => {
      setSettings(null);
      dispatch({ kind: 'start_failed', message: errorText(err) });
    });

  const install = () =>
    void bridge.installApp().catch((err) => dispatch({ kind: 'start_failed', message: errorText(err) }));

  const send = async (text: string) => {
    dispatch({ kind: 'person_said', text });
    if (hasMarks) await clearMarks();
    try {
      // Se a tarefa acabou nesse meio tempo, a mensagem vira o próximo pedido.
      if (active && (await bridge.steerAgent(text))) return;
      await bridge.startAgentTask(text);
    } catch (err) {
      dispatch({ kind: 'start_failed', message: errorText(err) });
    }
  };

  if (bootError || !config) {
    return (
      <div className="stage">
        <div className="bar" ref={barRef}>
          <p className="booting" role={bootError ? 'alert' : 'status'}>
            {bootError ? `O OpenDive não conseguiu abrir: ${bootError}` : 'Abrindo o OpenDive'}
          </p>
        </div>
      </div>
    );
  }

  const stopShortcut = permissions?.emergencyShortcut ?? true;
  const provider = activeProvider(config);
  const aiName = provider ? aiCopy(provider).name : 'IA';
  // Enquanto a busca pelos CLIs não termina, não acusa que falta instalar.
  const aiReady = provider ? clis === null || aiReadiness(provider, clis).ready : false;

  if (settings) {
    return (
      <div className="stage">
        <Settings
          section={settings}
          onSectionChange={setSettings}
          onBack={() => setSettings(null)}
        >
          {settings === 'ai' && (
            <AiSettings
              config={config}
              clis={clis ?? []}
              onRefreshClis={refreshClis}
              onSave={saveConfig}
              onSaveKey={saveKey}
            />
          )}
          {settings === 'permissions' && (
            <PermissionSettings
              permissions={permissions}
              asked={askedPermissions}
              onOpenPane={openPane}
              onReopen={reopen}
            />
          )}
          {settings === 'safety' && <SafetySettings config={config} onSave={saveConfig} />}
          {settings === 'history' && (
            <HistorySettings
              entries={history}
              onClear={async () => {
                await bridge.clearAuditLog();
                await refreshHistory();
              }}
            />
          )}
          {settings === 'general' && (
            <GeneralSettings
              config={config}
              theme={theme}
              stopShortcut={stopShortcut}
              onThemeChange={setTheme}
              onSave={saveConfig}
            />
          )}
        </Settings>
      </div>
    );
  }

  const startOver = () => {
    dispatch({ kind: 'cleared' });
    void bridge.newConversation();
    if (hasMarks) void clearMarks();
    setFocusSignal((n) => n + 1);
  };
  const changeMode = (mode: AgentMode) => void saveConfig({ ...config, mode });

  return (
    <div className="stage">
      <div className="bar" ref={barRef} data-status={chat.status}>
        <span className="handle" title="Arraste para mover" />
        <div className="bar-head">
          <Mark size={22} live={chat.status === 'running'} />
          <span role="status">{HEADLINE[chat.status] ?? 'OpenDive'}</span>
          {chat.items.length > 0 && !active && (
            <button
              type="button"
              className="quiet"
              onClick={startOver}
              aria-label="Nova conversa"
              title="Nova conversa"
            >
              <IconNew />
            </button>
          )}
        </div>
        {chat.items.length === 0 ? (
          <Welcome
            aiReady={aiReady}
            aiName={aiName}
            permissions={permissions}
            onOpenAi={() => setSettings('ai')}
            asked={askedPermissions}
            onOpenPane={openPane}
            onReopen={reopen}
            onInstall={install}
            onPickIdea={(text, mode) => {
              if (mode !== config.mode) changeMode(mode);
              setDraft((d) => ({ text, id: d.id + 1 }));
            }}
          />
        ) : (
          <Chat
            chat={chat}
            hasMarks={hasMarks}
            onDecision={decide}
            onClearMarks={clearMarks}
            onFix={setSettings}
          />
        )}
        <Composer
          mode={config.mode}
          voiceLanguage={config.voiceLanguage}
          focusSignal={focusSignal}
          draft={draft}
          aiName={aiName}
          aiReady={aiReady}
          answering={chat.status === 'question'}
          working={active}
          stopShortcut={stopShortcut}
          onStop={() => void bridge.stopAgent()}
          onModeChange={changeMode}
          onSubmit={send}
          onOpenAi={() => setSettings('ai')}
          onOpenSettings={() => setSettings('general')}
          onHide={() => void hideBar()}
        />
        {!bridge.isTauriRuntime() && (
          <p className="demo">Demonstração no navegador: nada acontece no seu computador.</p>
        )}
      </div>
    </div>
  );
}

export default App;
