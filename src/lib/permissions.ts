import type { PermissionStatus } from '../types/opendive';

export type PermissionKey = 'screen_recording' | 'accessibility' | 'automation';

export interface PermissionItem {
  key: PermissionKey;
  title: string;
  detail: string;
  granted: boolean;
  /** Já foi pedida, mas o macOS só aplica a de tela depois de reabrir o app. */
  needsReopen: boolean;
}

/** `asked` guarda o que já foi pedido desde que o app abriu. */
export function permissionItems(
  permissions: PermissionStatus | null,
  asked: ReadonlySet<string>
): PermissionItem[] {
  const screen = permissions?.screenRecording ?? false;
  const needsReopen = !screen && asked.has('screen_recording');
  return [
    {
      key: 'screen_recording',
      title: 'Ver a tela',
      detail: needsReopen
        ? 'Ligue o OpenDive em Gravação de Tela e reabra o app. Se ele não estiver na lista, adicione com o botão +.'
        : 'Gravação de Tela. Só olha durante uma tarefa sua.',
      granted: screen,
      needsReopen,
    },
    {
      key: 'accessibility',
      title: 'Clicar e digitar',
      detail: 'Acessibilidade. Também lê o nome dos botões.',
      granted: permissions?.accessibility ?? false,
      needsReopen: false,
    },
    {
      key: 'automation',
      title: 'Conversar com outros apps',
      detail: 'Automação. Finder, Safari, Mail e outros.',
      granted: permissions?.automationAppleEvents ?? false,
      needsReopen: false,
    },
  ];
}
