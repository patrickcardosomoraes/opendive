import { useCallback, useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react';
import { ApprovalCard } from './components/ApprovalCard';
import { KnockCard } from './components/KnockCard';
import { Bar } from './components/Bar';
import { Notes } from './components/Notes';
import { Teaching } from './components/Teaching';
import { Welcome } from './components/Welcome';
import { AgentSettings } from './components/settings/AgentSettings';
import { AiSettings } from './components/settings/AiSettings';
import { GeneralSettings } from './components/settings/GeneralSettings';
import { HistorySettings } from './components/settings/HistorySettings';
import { PermissionSettings } from './components/settings/PermissionSettings';
import { SafetySettings } from './components/settings/SafetySettings';
import { Settings } from './components/settings/Settings';
import { activeProvider, aiCopy, aiReadiness } from './lib/ai';
import { doingNow, exchangesOf } from './lib/notes';
import { useTeach } from './lib/recipes';
import { conversationReducer, EMPTY_CONVERSATION, isActive } from './lib/session';
import * as bridge from './lib/tauriBridge';
import { closeSettingsFrame, followBlocks, hideBar, openSettingsFrame, settle, workOn } from './lib/windowFrame';
import type {
  AgentMode,
  AppConfig,
  AgentsView,
  AuditEntry,
  CliBridgeStatus,
  PermissionStatus,
  SettingsSection,
  ThemePreference,
} from './types/opendive';

const THEME_KEY = 'opendive.theme';
const DOUBLE_ESC_MS = 600;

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

  const [emptyField, setEmptyField] = useState(false);
  const [agents, setAgents] = useState<AgentsView>({ agents: [], knock: null, program: null });

  const stageRef = useRef<HTMLDivElement>(null);
  const lastEsc = useRef(0);
  const active = isActive(chat.status);
  const teach = useTeach();
  const { stage } = teach;
  const repeating = stage.at === 'repeating';

  useEffect(() => {
    if (theme === 'system') delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = theme;
    localStorage.setItem(THEME_KEY, theme);
    void bridge.setLook(theme);
  }, [theme]);

  const refreshHistory = useCallback(async () => setHistory(await bridge.getAuditLog(50)), []);
  const refreshAgents = useCallback(async () => setAgents(await bridge.getAgents()), []);
  const refreshClis = useCallback(async () => setClis(await bridge.detectCliBridges()), []);
  const refreshPermissions = useCallback(
    async () => setPermissions(await bridge.checkPermissions()),
    []
  );

  useEffect(() => {
    bridge.getConfig().then(setConfig, (err) => setBootError(errorText(err)));
    // Cada leitura é independente: uma falha aqui não pode impedir a barra de abrir.
    void Promise.allSettled([refreshClis(), refreshHistory(), refreshAgents()]);
  }, [refreshClis, refreshHistory, refreshAgents]);

  // Quem volta do painel do macOS acabou de mudar uma permissão.
  useEffect(() => {
    const onFocus = () => {
      void refreshPermissions();
      // Um monitor pode ter saído ou mudado de tamanho.
      void settle();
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
        // Uma pergunta não pode ficar escondida atrás dos ajustes.
        if (ev.kind === 'approval_needed') setSettings(null);
        if (ev.kind === 'perceived' && ev.work_frame) workOn(ev.work_frame);
        if (['completed', 'stopped', 'blocked', 'error'].includes(ev.kind)) workOn(null);
        if (ev.kind === 'overlay_updated') setHasMarks(ev.annotations.length > 0);
        if (ev.kind === 'stopped') void clearMarks();
        if (['completed', 'stopped', 'blocked', 'error'].includes(ev.kind)) void refreshHistory();
      })
      .then(keep);
    void bridge.subscribeBarRescued(() => void settle()).then(keep);
    void bridge
      .subscribeKnocks((knock) => {
        if (cancelled) return;
        setSettings(null);
        setAgents((now) => ({ ...now, knock }));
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

  const answerKnock = useCallback(
    async (id: string, yes: boolean) => {
      setAgents((now) => ({ ...now, knock: null }));
      await bridge.answerAgent(id, yes);
      await refreshAgents();
    },
    [refreshAgents]
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (chat.status === 'approval' && chat.approval) {
        void decide(chat.approval.requestId, false);
      } else if (active || repeating) {
        const now = Date.now();
        if (now - lastEsc.current <= DOUBLE_ESC_MS) void bridge.stopAgent();
        lastEsc.current = now;
      } else if (stage.at === 'teaching') {
        // Esc pode fazer parte da tarefa que a pessoa está mostrando.
      } else if (agents.knock) {
        void answerKnock(agents.knock.id, false);
      } else if (settings) {
        setSettings(null);
      } else {
        void hideBar();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [active, chat.status, chat.approval, settings, decide, repeating, stage.at, agents.knock, answerKnock]);

  useLayoutEffect(() => {
    if (settings) {
      void openSettingsFrame();
      return closeSettingsFrame;
    }
    void settle();
    if (stageRef.current) return followBlocks(stageRef.current);
  }, [settings, config === null]);
  // A cada tarefa, a barra confere se ainda está na área livre: o Dock pode ter mudado de lado.
  useEffect(() => void settle(), [active, repeating]);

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
    const answering = chat.status === 'question';
    if (stage.at !== 'closed') teach.close();
    dispatch({ kind: 'person_said', text });
    if (hasMarks) await clearMarks();
    try {
      // Se a tarefa acabou nesse meio tempo, a mensagem vira o próximo pedido.
      if (active && (await bridge.steerAgent(text))) return;
      await bridge.startAgentTask(text, answering);
    } catch (err) {
      dispatch({ kind: 'start_failed', message: errorText(err) });
    }
  };

  if (bootError || !config) {
    return (
      <div className="stage" ref={stageRef}>
        <p data-block className="bar booting" role={bootError ? 'alert' : 'status'}>
          {bootError ? `O OpenDive não conseguiu abrir: ${bootError}` : 'Abrindo o OpenDive'}
        </p>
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
      <div className="stage" data-settings>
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
          {settings === 'agents' && (
            <AgentSettings
              view={agents}
              onOpen={refreshAgents}
              onDisconnect={async (id) => {
                await bridge.disconnectAgent(id);
                await refreshAgents();
              }}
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
  // Fechada a última nota, volta a aparecer o que ainda falta configurar.
  const noNotes = !active && exchangesOf(chat).every((e) => chat.closed.includes(e.id));
  const changeMode = (mode: AgentMode) => void saveConfig({ ...config, mode });

  return (
    <div className="stage" ref={stageRef}>
      <Bar
        mode={config.mode}
        voiceLanguage={config.voiceLanguage}
        focusSignal={focusSignal}
        draft={draft}
        aiName={aiName}
        aiReady={aiReady}
        answering={chat.status === 'question'}
        working={active || repeating}
        waiting={chat.status === 'approval' || (repeating && stage.paused !== null)}
        phase={
          stage.at === 'teaching'
            ? stage.acts.length === 0
              ? 'Mostre a tarefa'
              : stage.acts.length === 1 ? '1 passo' : `${stage.acts.length} passos`
            : repeating
              ? stage.paused
                ? 'Esperando você'
                : stage.total > 1 ? `Repetindo ${stage.index + 1} de ${stage.total}` : stage.now
              : doingNow(chat)
        }
        teaching={stage.at === 'teaching' ? { onFinish: teach.finish, onCancel: teach.cancel, ending: stage.ending } : null}
        repeating={repeating}
        onTeach={teach.openList}
        stopShortcut={stopShortcut}
        canStartOver={chat.items.length > 0}
        onStop={() => void bridge.stopAgent()}
        onModeChange={changeMode}
        onSubmit={send}
        onStartOver={startOver}
        onOpenAi={() => setSettings('ai')}
        onOpenSettings={() => setSettings('general')}
        onHide={() => void hideBar()}
        onEmptyChange={setEmptyField}
      />
      {/* Fora da lista de notas, que rola: o pedido de autorização nunca sai da vista. */}
      {chat.status === 'approval' && chat.approval && (
        <ApprovalCard
          key={chat.approval.requestId}
          request={chat.approval}
          requestedBy={chat.requestedBy}
          onDecision={decide}
        />
      )}
      {chat.status !== 'approval' && agents.knock && (
        <KnockCard key={agents.knock.id} knock={agents.knock} onAnswer={answerKnock} />
      )}
      {stage.at !== 'closed' || teach.problem ? (
        <Teaching teach={teach} />
      ) : noNotes ? (
        <Welcome
          suggest={emptyField && chat.items.length === 0}
          aiReady={aiReady}
          aiName={aiName}
          permissions={permissions}
          onOpenAi={() => setSettings('ai')}
          asked={askedPermissions}
          onOpenPane={openPane}
          onReopen={reopen}
          onInstall={install}
          onTeach={teach.openList}
          onPickIdea={(text, mode) => {
            if (mode !== config.mode) changeMode(mode);
            setDraft((d) => ({ text, id: d.id + 1 }));
          }}
        />
      ) : (
        <Notes
          chat={chat}
          hasMarks={hasMarks}
          onClose={(id) => dispatch({ kind: 'note_closed', id })}
          onClearMarks={clearMarks}
          onFix={setSettings}
          onRetry={send}
          onShow={() => void bridge.showLastApp().catch((err) => dispatch({ kind: 'start_failed', message: String(err) }))}
        />
      )}
      {!bridge.isTauriRuntime() && (
        <p className="demo">Demonstração no navegador: nada acontece no seu computador.</p>
      )}
    </div>
  );
}

export default App;
