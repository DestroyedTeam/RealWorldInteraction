# Real World Interaction — release bundle install guide

> 开发候选产物（未签名 / 未公证 / 非正式 Release）。安装脚本只校验并复制文件到当前用户目录，
> 不会提权、不会修改系统隐私权限 / 防火墙 / 服务、不会创建配对身份或改写 Host 配置。

This archive is a **development candidate**, not a signed or notarized release.
It was produced by `tools/package_rwi_release.py` (CI workflow
`release-artifacts.yml`) from the commit recorded in `MANIFEST.json`. No Git tag
or GitHub Release is created by that pipeline.

## Contents

| Path | Purpose |
| --- | --- |
| `bin/rwi-mcp[.exe]` | Platform-neutral MCP gateway (runs on the AI Host machine) |
| `bin/rwi-agent.exe` (Windows) / `RWI Agent.app` (macOS) | Headless device agent (runs on the controlled device) |
| `bin/rwi-link-provision`, `bin/rwi-link-renew`, `bin/rwi-agent-package` (macOS) | Pairing identity provisioning, renewal and Windows import-bundle creation on the Unix pairing host |
| `install-macos.sh` / `install-windows.ps1` | Per-user installer templates (verify + copy only) |
| `templates/*.plist.template` (macOS) | LaunchAgent template; never loaded automatically |
| `integrations/codex/…`, `tools/package_rwi_plugin.py` | Codex plugin + Skills, and the MCP registration helper |
| `MANIFEST.json`, `SHA256SUMS`, `THIRD_PARTY_NOTICES.md` | Per-file SHA-256 inventory (with archive sidecar `.sha256`) and third-party crate license summary (including `jpeg-encoder` MIT/Apache-2.0) |

## Verify the download

```sh
shasum -a 256 -c rwi-<version>-<target>.tar.gz.sha256        # macOS
```

```powershell
(Get-FileHash rwi-<version>-<target>.zip -Algorithm SHA256).Hash.ToLower()  # compare with .sha256
```

## macOS (Apple silicon, `aarch64-apple-darwin`)

```sh
tar -xzf rwi-<version>-aarch64-apple-darwin.tar.gz
cd rwi-<version>-aarch64-apple-darwin
./install-macos.sh --dry-run      # verify only
./install-macos.sh                # installs under ~/Library/Application Support/RealWorldInteraction
```

Then follow the printed steps: sign `RWI Agent.app` with your stable certificate
(`tools/sign_rwi_macos_app.sh`, ad-hoc signing is refused so privacy grants stay
bound to one identity), provision a private pairing profile, adapt and load the
LaunchAgent template yourself, grant Accessibility / Screen Recording / Input
Monitoring when macOS asks, and register `rwi-mcp` with your Host.

## Windows (`x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc`)

Pick the archive matching the device CPU (`[Environment]::Is64BitOperatingSystem`,
`$env:PROCESSOR_ARCHITECTURE` = `AMD64` or `ARM64`).

```powershell
Expand-Archive rwi-<version>-<target>.zip -DestinationPath .
cd rwi-<version>-<target>
# Only after the archive checksum matched: the script is unsigned and carries Mark-of-the-Web.
Unblock-File .\install-windows.ps1
.\install-windows.ps1 -DryRun     # verify only
.\install-windows.ps1             # installs under %LOCALAPPDATA%\RealWorldInteraction
```

If your organization's execution policy forbids local unsigned scripts, follow
that policy (sign the script or perform the documented copy steps manually)
rather than overriding it.

Then import the private bundle produced on the Unix pairing host
(`rwi-agent.exe --import-bundle-transfer …`), validate the config
(`--check-config`), start the agent in the target user's interactive session and
register the gateway with your Host. The agent must run in the same
session/desktop it controls; a service session cannot drive the user desktop.

## Upgrade and rollback

Re-run the installer with `--replace` / `-Replace`. Both installers copy the new
files into a staging directory first before moving the previous `bin/` to
`<prefix>/rollback/<UTC time>/`. On macOS, the previous `RWI Agent.app` is
archived as `<prefix>/rollback/<UTC time>/RWI-Agent-app.tar.gz` (and the loose
`.app` removed) so macOS LaunchServices does not accumulate duplicate privacy
entries, and `<prefix>/logs` is pre-created for the LaunchAgent template. Stop
the running agent before replacing it and restart it yourself afterwards.
Pairing profiles, private configs, journals and Host MCP entries are never
touched by the installer.

## After installing

Start a fresh Host task and call `computer.targets`; the paired device should be
listed with its native identity. A listed tool is not proof that native input,
capture or a business goal works — verify those separately.
