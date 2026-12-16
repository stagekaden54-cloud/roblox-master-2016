# studWorks

**studWorks** is an independent client project. It is not an official Roblox product, is not affiliated with or endorsed by Roblox, and should not be described as Roblox's current proprietary source code simply because some repository or folder names still contain the word "Roblox" or refer to an older client era.

The Windows client executable name is **`StudWorks.exe`**.

## Development context

- Repository: `stagekaden54-cloud/roblox-master-2016`
- A successful Windows **Debug** build has already been completed through GitHub Actions (Win32 x86 on windows-2022).
- Development is driven primarily through GitHub and GitHub Actions (including from mobile). Prefer CI workflows when a local Windows PC is not available.

## Toolchain

| Environment | Toolset | VMProtect |
|-------------|---------|-----------|
| GitHub-hosted CI | **v143** override (smoke / raw link) | Off |
| Windows PC (shipping shape) | **v110** as in the project file | On, when contribs are present |

Modern toolsets (v142/v143) are possible for building and testing. A PC with v110 + VMProtect remains the intended protected release path.

## Production roadmap

1. Audit Release dependencies.
2. Validate Release configurations.
3. Maintain a Windows Release CI workflow (raw binary first).
4. Keep successful Debug workflows intact.
5. Smoke-test `StudWorks.exe` on a clean Windows machine.
6. studWorks-specific packaging (not blind legacy upload steps).
7. Compatibility, stability, and security checks before a release candidate.
8. On a Windows PC: enable VMProtect post-build when ready.

## Technical cautions

- Windows client configs: Debug, Release, and NoOpt (Win32).
- Release post-build still contains legacy names and VMProtect steps — inspect before enabling on a PC.
- Product output name: **`StudWorks.exe`** (not `RobloxPlayerBeta*` / `BLOCK16Client*`).
- Prerequisite checker: `scripts/Check-WindowsClientPrerequisites.ps1`.
- Do not remove or bypass protection only to force a green build; explain trade-offs.
- Never paste secrets, signing keys, or tokens into chat; use CI secrets when required.
- Do not run unknown binaries from dependency archives without inspection.

## How to work on this repo

1. Treat **studWorks** as the product identity.
2. Inspect actual files and branch state before editing.
3. Prefer small, reviewable changes.
4. Preserve working Debug CI while evolving Release.
5. Do not claim success without logs or artifacts.
6. Windows x86 is the first production target; other platforms may follow.
