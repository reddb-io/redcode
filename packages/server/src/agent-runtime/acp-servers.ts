import { readFile } from "node:fs/promises"
import { homedir } from "node:os"
import path from "node:path"
import type { Mcp } from "@opencode/schema/mcp"
import { object, type Frame } from "../harness-wire"

export type SelectedServer = { name: string; config: Mcp.ServerConfig }

/** An ACP agent owns the new transport. Do not forward Redcode's credentials or alter the working directory. */
export function acpServers(directory: string, selected: readonly SelectedServer[]): Frame[] {
  const unique = new Map(selected.map((server) => [server.name, server.config]))
  return Array.from(unique, ([name, config]): Frame => {
    if (config.disabled) throw new Error(`MCP server "${name}" is disabled`)
    if (config.type === "local") {
      const [command, ...args] = config.command
      if (!command?.trim() || (config.cwd && path.resolve(directory, config.cwd) !== path.resolve(directory)))
        throw new Error(`MCP server "${name}" needs a command that runs in this workspace`)
      if (Object.keys(config.environment ?? {}).length)
        throw new Error(`MCP server "${name}" has private environment settings. Configure it in the agent profile.`)
      return { name, command, args, env: [] }
    }
    const url = URL.parse(config.url)
    if (!url || !["http:", "https:"].includes(url.protocol) || url.username || url.password || url.search ||
        url.hash || config.oauth !== false || Object.keys(config.headers ?? {}).length)
      throw new Error(`MCP server "${name}" needs a private connection. Configure it in the agent profile.`)
    return { type: "http", name, url: config.url, headers: [] }
  })
}

export async function withoutProfileServers(servers: Frame[], home?: string) {
  if (!servers.length) return servers
  const config = path.join(home || path.join(homedir(), ".gemini"), "config", "mcp_config.json")
  const raw = await readFile(config, "utf8").catch((error: NodeJS.ErrnoException) => {
    if (error.code === "ENOENT") return ""
    throw new Error("Could not check the Antigravity MCP profile.")
  })
  if (!raw) return servers
  const profile = object(object(JSON.parse(raw)).mcpServers)
  return servers.filter(({ name }) =>
    typeof name === "string" && (!Object.hasOwn(profile, name) || object(profile[name]).disabled === true),
  )
}

export function sessionServers(servers: Frame[] = [], http = false) {
  if (!http && servers.some((server) => server.type === "http"))
    throw new Error("The selected ACP agent does not support HTTP MCP servers.")
  return servers
}
