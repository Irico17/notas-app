# GitHub sync ("nube de conocimiento")

Notas can keep a vault, or any folder inside it, in a GitHub repository, so the same notes
follow you across computers and keep their full history.

## How it works

- Each connected folder is an ordinary Git repository (`.git/` inside the folder). Notas drives
  the **system `git`** (no bundled Git library) and, to create repositories, the
  **[GitHub CLI](https://cli.github.com)** (`gh`). All commands run without a console window,
  with timeouts, and never wait for input (`GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`).
- **Connect a folder**: right-click a vault in the sidebar, or a note → *Sincronizar su
  carpeta…*. In the sheet you can pick another subfolder of the vault, then:
  - **Crear repositorio nuevo**: `git init` (branch `main`) if needed, a `.gitignore` if the
    folder has none, a first commit, then
    `gh repo create <name> --private|--public --source <folder> --remote origin --push`.
    Repositories are **private by default**.
  - **Conectar con repositorio existente**: a URL or `owner/repo` (with `gh` or a token the sheet
    lists your repositories). The remote history is merged with the local files
    (`--allow-unrelated-histories`); same-name files with different content are kept both.
- **A sync** = `git add -A` → commit `Notas: sincronización YYYY-MM-DD HH:mm` (only when
  something changed) → `git fetch` → merge `origin/<branch>` (never rebase) → `git push`. If
  someone pushed in between, it fetches and merges again (up to 3 times).
- **When**: every 5 / 15 / 30 / 60 minutes or manual only (per folder), a few seconds after the
  app starts (*Sincronizar al abrir*), when the window gets focus and the last sync is older than
  the interval, from the sheet, from Settings › Sincronización and from the tray (*Sincronizar
  ahora*, all folders). A background thread decides when; two syncs of the same folder never
  overlap; the open note's pending autosave is written first; after a pull the list and the open
  note reload (the same external-change detection used for edits made by other apps).
- **Feedback**: a cloud icon next to each vault in the sidebar (synced, syncing, changes waiting,
  error; not connected shows on hover). Toasts only for errors (an automatic sync shows each new
  kind of error once) and conflicts; success is quiet.
- **Disconnect** forgets the folder in Notas. The repository, its `.git/` and the remote are not
  touched.

## Conflict policy: nothing is ever lost

When the same file changed on both sides, the merge is resolved like this:

| Local | Remote | Result |
|---|---|---|
| changed | changed | local version stays in place; remote version saved beside it as `<name> (conflicto YYYY-MM-DD HHmm).md` |
| deleted | changed | remote version saved as `<name> (conflicto …).md` |
| changed | deleted | local version kept |

Binary files (images, audio) follow the same rule with their own extension. The resolution is
committed and pushed, so every computer ends up with both copies; merge them by hand and delete
the copy when you are done. Changes to different parts of a note merge normally.

Situations Notas will not touch and reports instead: a detached HEAD, a merge or rebase already
in progress, a folder inside another repository or containing one (nested repositories).
Authentication failures and being offline are reported in plain words; automatic syncs retry at
the next interval.

## Accounts and credentials

- **GitHub CLI** (recommended): install it and run `gh auth login`. Notas uses it to create
  repositories and as Git's credential helper for github.com, only for its own git processes
  (your global Git config is not changed).
- **Token** (alternative): Settings › Sincronización › *Token de GitHub*. Use a fine-grained
  personal access token with *Contents: read and write* and *Administration: read and write*
  (to create repositories). It is stored in the OS credential store (service `notas-app`, user
  `github-token`), never in `settings.json`. Git receives it only through environment variables
  (`GIT_CONFIG_*` → `http.https://github.com/.extraheader`), never in the command line or the
  remote URL.
- Connecting an existing repository only needs whatever Git already uses (Git Credential
  Manager, SSH keys…).
- Commits use your Git identity; on a machine without one, `<gh user>@users.noreply.github.com`
  (or `Notas <notas@localhost>`). Hooks configured on the machine (for example secret scanners)
  run as usual.

## Privacy

Notes are pushed to GitHub **only for the folders you connect**, only to the repository you
choose, and new repositories are private unless you switch *Privado* off. Nothing else leaves
your computer. The default `.gitignore` keeps out `.obsidian/workspace*.json`, `.obsidian/cache`,
`.trash/`, `.DS_Store`, `Thumbs.db`, `desktop.ini` and temporary files.

## Settings

`settings.json` → `sync`: a list of
`{ "folder": "<absolute path>", "interval_min": 15, "sync_on_start": true, "last_sync_ms": 0 }`
(`interval_min: 0` = manual). Notas also keeps `last_sync_ms` in `.git/notas-sync.json`.
