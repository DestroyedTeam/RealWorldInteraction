# Host Integrations (Cross-Harness MCP Setup)

`rwi-mcp` is a platform-neutral, host-neutral Rust MCP stdio gateway (`AI Host -> rwi-mcp -> mTLS device RPC -> rwi-agent -> native OS driver`). It does **not** require Codex.

## Stable User-Wide Installation Layout

Keep the compiled `rwi-mcp` binary, `profile.json`, and paired client mTLS identity outside source checkouts/worktrees (for example `~/Library/Application Support/RealWorldInteraction/client-v1/` on macOS).

## Non-Codex Hosts (T3 Code / Antigravity, Claude Code, OpenCode, Cursor, Zed)

Generate a portable `mcpServers` JSON snippet without Codex-specific plugin metadata or `RWI_MCP_BINARY_SHA256` drift:

```sh
python3 tools/package_rwi_plugin.py \
  --format mcp-json \
  --binary "$HOME/Library/Application Support/RealWorldInteraction/client-v1/bin/rwi-mcp" \
  --profile "$HOME/Library/Application Support/RealWorldInteraction/client-v1/profile.json" \
  --output /absolute/path/to/rwi-mcp-entry.json
```

Merge the generated `mcpServers.real_world_interaction` entry into your Host's user-level MCP configuration file (preserving unrelated MCP servers).

The shared platform skills (`real-world-interaction`, `rwi-macos`, `rwi-windows`) live under `integrations/codex/plugin/real-world-interaction/skills/` and can be loaded directly by any skill-capable Host.

## Codex Plugin Integration

See [integrations/codex/README.md](codex/README.md) for the Codex plugin bundle workflow (`--format codex-plugin`, the default).
