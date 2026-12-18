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

## En otra computadora (clone from GitHub)

On a second computer, or right after installing Notas, bring an existing repository with
**Clonar desde GitHub…**: in the sidebar under the vaults, on the welcome card of the first
run, below an empty notes list, or in Settings › Sincronización. The sheet asks for:

- **Repositorio**: a URL or `owner/repo`; with `gh` or a token the sheet lists your
  repositories (searchable).
- **Ubicación** (default: `Documents`) and **Nombre de la carpeta** (prefilled with the
  repository name). The folder may already exist only if it is empty, and it cannot be inside
  another Git repository.
- **Usar como**: *Solo carpeta de notas*, or *Bóveda de Obsidian* (only when Obsidian is
  installed): the folder gets a `.obsidian/app.json` (`{}`) if it has no `.obsidian/` yet and is
  added to Obsidian's vault list; optionally *Abrir en Obsidian ahora*.
- **Sincronizar automáticamente** (manual / 5 / 15 / 30 / 60 min, default 15) and **Abrir en
  Notas** (default on: it becomes the current vault).

`git clone --progress` runs without a console window and without prompts, with the same GitHub
credentials as syncing (gh or token, environment only), a 30-minute limit and a **Cancelar**
button; the sheet shows the phase and percentage. If the clone fails or is cancelled, the folder
is removed (or emptied, if it existed before). Errors are explained in place (Git missing,
not signed in / no access → `gh auth login` or a token, offline). On success the folder is added
to the synced folders and a toast says how many notes arrived. A synced folder that Obsidian
does not list also shows in the sidebar.

### Obsidian's vault list

Obsidian keeps its vaults in `obsidian.json` (`%APPDATA%\obsidian`, `~/Library/Application
Support/obsidian`, `~/.config/obsidian`): `{"vaults": {"<16 hex id>": {"path": …, "ts": …}}, …}`.
Notas adds an entry (random id, absolute path, timestamp) and keeps every other key (their order
may change); a folder already listed (path compared without case on Windows/macOS) is left
alone, the file is written atomically, and a file that is not valid JSON is never replaced.

- Obsidian **closed**: the entry is read when Obsidian starts; *Abrir en Obsidian* uses
  `obsidian://open?vault=<id>`.
- Obsidian **open**: it keeps the list in memory and writes the file back later, so the entry can
  be lost, and `obsidian://open?path=…` does **not** open folders it does not know yet (it shows
  "Vault not found"; Obsidian's URI docs only describe paths inside known vaults, and forum
  reports from 2026 confirm the error). Notas writes the entry anyway, opens Obsidian's vault
  manager (`obsidian://choose-vault`) instead, and tells you to reopen Obsidian or use *Open
  folder as vault*.

Installed means `Obsidian.exe` in `%LOCALAPPDATA%\Programs\Obsidian` (or Program Files) or an
`obsidian://` handler in the registry; `/Applications/Obsidian.app` on macOS; on Linux the usual
binary, Snap, Flatpak or AppImage locations (best effort).

For connected folders the sync sheet shows **Obsidian**: *Abrir en Obsidian* when the folder is
a registered vault, *Registrar en Obsidian* otherwise.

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

Environment overrides (tests, portable use): `NOTAS_CONFIG_DIR` (settings, logs and, when set,
the WebView2 profile), `NOTAS_OBSIDIAN_CONFIG` (path of `obsidian.json`), `NOTAS_NOTES_DIR`
(the own notes folder, whose parent is the default clone location) and
`NOTAS_OBSIDIAN_INSTALLED=0|1`.
