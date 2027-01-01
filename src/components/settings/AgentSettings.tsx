import { useEffect } from 'react';
import type { AgentCard, AgentsView } from '../../types/opendive';
import { Command, SettingRow } from './parts';

interface AgentSettingsProps {
  view: AgentsView;
  onOpen: () => Promise<void>;
  onDisconnect: (id: string) => Promise<void>;
}

function when(iso: string): string {
  const date = new Date(iso);
  const time = date.toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' });
  return date.toDateString() === new Date().toDateString()
    ? `hoje às ${time}`
    : `em ${date.toLocaleDateString('pt-BR', { day: 'numeric', month: 'long' })}`;
}

function about(agent: AgentCard): string {
  if (agent.paused) return 'Você parou a última tarefa dele. O próximo pedido espera o seu sim.';
  return agent.lastSeen ? `Último pedido ${when(agent.lastSeen)}` : `Conectado ${when(agent.since)}`;
}

/** O Terminal separa por espaços. */
const quoted = (path: string) => (/^[\w./-]+$/.test(path) ? path : `'${path.replace(/'/g, `'\\''`)}'`);

export function AgentSettings({ view, onOpen, onDisconnect }: AgentSettingsProps) {
  useEffect(() => void onOpen(), [onOpen]);
  const program = view.program && quoted(view.program);

  return (
    <>
      <p className="lead">
        Outros programas podem pedir tarefas ao OpenDive, e a barra mostra de quem é cada pedido. Nenhum deles se
        autoriza: o sim é sempre seu.
      </p>

      <div className="group">
        <h3>Conectados</h3>
        {view.agents.length === 0 && <p className="none-yet">Nenhum por enquanto.</p>}
        {view.agents.map((agent) => (
          <SettingRow key={agent.id} title={agent.name} detail={about(agent)}>
            <button
              type="button"
              className="btn btn-small"
              aria-label={`Desconectar ${agent.name}`}
              onClick={() => void onDisconnect(agent.id)}
            >
              Desconectar
            </button>
          </SettingRow>
        ))}
      </div>

      <div className="group connect">
        <h3>Conectar outro</h3>
        {program ? (
          <>
            <p>
              Cole o comando no Terminal. Quando o programa chamar o OpenDive pela primeira vez, a barra pergunta se
              você quer conectar.
            </p>
            <Command
              text="Claude Code"
              command={`claude mcp add --transport stdio --scope user opendive -- ${program}`}
            />
            <Command text="Codex" command={`codex mcp add opendive -- ${program}`} />
            <Command text="orbe e outros programas com MCP: use este endereço como comando" command={view.program!} />
          </>
        ) : (
          <p>Primeiro coloque o OpenDive na pasta Aplicativos e abra de lá. Os comandos aparecem aqui.</p>
        )}
      </div>
    </>
  );
}
