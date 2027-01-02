export type AgentMode = 'guide' | 'copilot' | 'autopilot';

export type AuthMethod = 'api_key' | 'subscription_cli' | 'local_server';

export type ProviderKind =
  | 'claude_code_cli'
  | 'codex_cli'
  | 'gemini_cli'
  | 'gemini_api'
  | 'anthropic_api'
  | 'open_ai_api'
  | 'open_router_api'
  | 'ollama_local';

export interface ProviderProfile {
  id: string;
  name: string;
  kind: ProviderKind;
  authMethod: AuthMethod;
  model: string;
  fastModel?: string | null;
  baseUrl?: string | null;
  cliBinary?: string | null;
  enabled: boolean;
  supportsVision: boolean;
  description: string;
  hasApiKey: boolean;
}

export interface ModelOption {
  id: string;
  name: string;
}

/** Um fato curto que a pessoa pediu, conferido pelo motor com a página. */
export interface Answer {
  headline: string;
  detail: string;
  source: string;
}

export interface ModelList {
  models: ModelOption[];
  /** Verdadeiro quando a lista veio agora do programa ou do serviço da pessoa. */
  live: boolean;
  problem?: string | null;
  /** O que o OpenDive sugere. `fast` vazio é usar o principal em tudo. */
  recommended?: { main: string; fast: string | null } | null;
}

export interface SafetyPolicy {
  blockedApps: string[];
  blockedTitleKeywords: string[];
  requireApprovalForShell: boolean;
  requireApprovalForDestructive: boolean;
  requireApprovalForExternalSend: boolean;
  scanPromptInjection: boolean;
  maxStepsPerTask: number;
  actionDelayMs: number;
  preferHybridTools: boolean;
}

export interface AppConfig {
  activeProviderId: string;
  fallbackProviderId?: string | null;
  /** De versões antigas. Hoje cada IA diz se tem um modelo para passos simples. */
  smartRoutingEnabled: boolean;
  mode: AgentMode;
  globalShortcut: string;
  voiceLanguage: string;
  providers: ProviderProfile[];
  safety: SafetyPolicy;
  jev: JevSettings;
  /** As tarefas seguem atrás do que a pessoa está usando. */
  behind: boolean;
  /** A setinha que mostra onde uma tarefa de trás está agindo. */
  pointer: boolean;
}

/** O ajudante que só escolhe o próximo botão. Desligado até a pessoa ligar. */
export interface JevSettings {
  enabled: boolean;
  hasApiKey: boolean;
}

export interface PermissionStatus {
  platform: string;
  isNativeMacos: boolean;
  screenRecording: boolean;
  accessibility: boolean;
  automationAppleEvents: boolean;
  microphone: boolean;
  /** Falso quando outro app já usa o atalho de parar tudo. */
  emergencyShortcut: boolean;
  /** Aberto de dentro do instalador, que some ao ser ejetado. */
  outsideApplications?: boolean;
}

export interface CliBridgeStatus {
  providerId: string;
  kind: ProviderKind;
  binary: string;
  installed: boolean;
  version?: string | null;
  /** A cópia mais nova deste Mac não serve para os modelos atuais. */
  outdated?: boolean;
  updateCommand?: string | null;
  loginCommand: string;
  installHint: string;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface UiElement {
  id: string;
  role: string;
  title: string;
  value?: string | null;
  bounds: Rect;
}

export interface ScreenContext {
  timestamp: string;
  activeApp: string;
  bundleId: string;
  windowTitle: string;
  screenWidth: number;
  screenHeight: number;
  scaleFactor: number;
  elements: UiElement[];
  screenshotBase64?: string | null;
  screenshotMime?: string | null;
}

export type AnnotationShape = 'circle' | 'box' | 'arrow' | 'callout';

export interface OverlayAnnotation {
  id: string;
  shape: AnnotationShape;
  x: number;
  y: number;
  width?: number | null;
  height?: number | null;
  label: string;
  color?: string | null;
  stepNumber?: number | null;
}

export type AgentAction =
  | {
      type: 'click';
      x: number;
      y: number;
      button?: string;
      clicks?: number;
      target_label?: string | null;
    }
  | { type: 'type_text'; text: string; press_enter?: boolean }
  | { type: 'press_hotkey'; keys: string[] }
  | { type: 'scroll'; x: number; y: number; delta_x: number; delta_y: number }
  | { type: 'open_app'; app_name: string }
  | { type: 'open_url'; url: string; app_name?: string | null }
  | { type: 'look' }
  | { type: 'run_applescript'; script: string; summary: string }
  | { type: 'run_shell'; command: string; summary: string }
  | { type: 'annotate_overlay'; annotations: OverlayAnnotation[]; message: string }
  | { type: 'clear_overlay' }
  | { type: 'wait'; ms: number }
  | { type: 'ask_user'; question: string }
  | { type: 'done'; summary: string };

export interface ApprovalRequest {
  requestId: string;
  reason: string;
  /** Só em 'low' o conteúdo exato pode ficar recolhido. */
  riskLevel: string;
  /** Decidido pelo motor a partir da ação, nunca pelo que a IA diz dela. */
  irreversible: boolean;
  /** O app, o documento e a pergunta do macOS, lidos da tela e nunca da IA. */
  app: string;
  object: string | null;
  askedOnScreen: string | null;
  /** A ação já pode ser feita, mas o app só a aceita na frente: o pedido é da tela. */
  needsScreen?: boolean;
  actionSummary: string;
  action: AgentAction;
}

export interface AuditEntry {
  id: string;
  timestamp: string;
  providerId: string;
  mode: AgentMode;
  activeApp: string;
  summary: string;
  outcome: string;
  riskFlag?: string | null;
  timing?: { lookMs: number; thinkMs: number; actMs: number } | null;
  /** O agente que pediu. Vazio quando foi a própria pessoa. */
  requestedBy?: string | null;
}

/** Um agente quer entrar, ou voltar a pedir depois que a pessoa parou uma tarefa dele. */
export interface Knock {
  id: string;
  /** Como ele mesmo se apresenta: um rótulo, não uma prova. */
  name: string;
  again: boolean;
}

export interface AgentCard {
  id: string;
  name: string;
  since: string;
  lastSeen: string | null;
  paused: boolean;
}

export interface AgentsView {
  agents: AgentCard[];
  knock: Knock | null;
  /** O programa que os agentes abrem para chegar aqui. Vazio enquanto o app não está em Aplicativos. */
  program: string | null;
}

export type SessionEvent =
  | {
      kind: 'started';
      session_id: string;
      goal: string;
      mode: AgentMode;
      provider_name: string;
      /** O agente que pediu a tarefa. Vazio quando foi a própria pessoa. */
      requested_by?: string | null;
    }
  | {
      kind: 'perceived';
      step: number;
      active_app: string;
      window_title: string;
      elements_count: number;
      injection_warnings: string[];
      /** Não houve imagem da tela porque um app protegido está visível. */
      picture_withheld?: boolean;
      /** A janela em que o OpenDive está trabalhando, para a barra sair da frente. */
      work_frame?: { x: number; y: number; width: number; height: number };
      /** A tela está com a pessoa, e a tarefa segue atrás. */
      behind?: boolean;
    }
  /** A tarefa terminou em um app que não está na frente. */
  | { kind: 'worked_behind'; app: string }
  | {
      kind: 'planned';
      step: number;
      thought: string;
      action_summary: string;
      action: AgentAction;
      /** Quem escolheu este botão foi o Jev, e não a IA principal. */
      by_jev?: boolean;
    }
  /** A frase da IA, reenviada inteira cada vez que cresce. */
  | { kind: 'saying'; turn: number; text: string }
  | { kind: 'approval_needed'; request: ApprovalRequest }
  | { kind: 'executed'; step: number; action_summary: string; output: string }
  /** A ação não funcionou e o motor vai tentar de outro jeito. */
  | { kind: 'failed'; step: number; message: string }
  | {
      kind: 'overlay_updated';
      annotations: OverlayAnnotation[];
      message?: string | null;
    }
  | { kind: 'blocked'; reason: string }
  | { kind: 'stopped'; reason: string }
  | { kind: 'completed'; summary: string; steps: number; answer?: Answer | null }
  | { kind: 'error'; message: string };

export type SettingsSection = 'ai' | 'permissions' | 'agents' | 'safety' | 'history' | 'general';
export type ThemePreference = 'system' | 'light' | 'dark';
