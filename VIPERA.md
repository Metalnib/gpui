# The `vipera` branch

This fork of [zed-industries/gpui](https://github.com/zed-industries/gpui) carries the GPUI that
Vipera builds on. Vipera is a native remote-control app for qBittorrent on macOS, Windows and
Linux, written in Rust on GPUI and [gpui-kit](https://github.com/longbridge/gpui-kit). Vipera itself is closed source for now;
this fork, and every patch on it, is public.

## Branches

| Branch | What it is |
|---|---|
| `main` | A mirror of upstream `main`. Never force-pushed, never patched. |
| `vipera` | One pinned upstream commit, plus our patches on top, one commit per issue. Vipera builds from a commit on this branch. |
| `pr/<topic>` | One branch per upstream pull request, cut from upstream `main`. |

## What `vipera` carries

The base is upstream `main` at `a923622d` (2026-12-20, "Look up simulated windows through `TestPlatform`", #893): its head on the
day of the first re-sync. The second re-sync (2026-12-27) moved gpui-kit and left this base where it is: upstream `main` now takes
`async-task` from git, which Vipera does not build from. The base moves once GPUI has a published release without that git source
and gpui-kit has been ported to it. Until then the only upstream change taken is zed-industries/gpui#744, at its final version. On
top of the base, in this order:

1. `build(gpui): crates.io-only dependencies and one zbus for Vipera`. Vipera takes this repository as a git dependency, and Cargo
   resolves the git sources of a git dependency's workspace too. So the git sources go: `zed-font-kit =0.14.1-zed`, `zed-xim
   =0.3.0` (the published release of the same source, with the fixed `xim-ctext`) and `wasm_thread 0.3.3` come from crates.io.
   `ashpd 0.13`, `notify-rust ~4.18` and `oo7 0.6` keep the Linux build on one zbus (5.x, the one `accesskit_unix` uses), and the
   Linux platform's portal and power-profile code follows their APIs. It is fork-only: upstream publishes crates.io manifests at
   release time and needs none of it.

Patches that fix a bug or add a feature come next, each offered upstream as a pull request (an issue or a Discussion first, as
CONTRIBUTING.md asks). Each commit message says why the change exists and where upstream it went.

## Re-syncing

`main` follows upstream. `vipera` moves on purpose: every two weeks, and earlier once two of our fixes or features have merged
upstream. The next re-sync is due 2027-01-10. Before a re-sync rewrites `vipera`, its head is tagged `vipera-YYYY-MM-DD`, so
commits that Vipera once pinned stay reachable. A re-sync rebases the patches onto a new upstream commit, drops each one that upstream now has, and Vipera then pins
the new head. When `vipera` carries nothing but the build commit and upstream has released what we need, Vipera goes back to the
crates.io release and this branch stops.
