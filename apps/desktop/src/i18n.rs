//! Interface strings (Spanish first, English). `tr(lang, key)`; `trf` fills `{}` in order.

use std::collections::HashMap;
use std::sync::OnceLock;

use chrono::{Datelike, NaiveDate, NaiveDateTime, Weekday};
use notas_core::Lang;

#[rustfmt::skip]
static TABLE: &[(&str, &str, &str)] = &[
    // shell
    ("sidebar", "Barra lateral", "Sidebar"),
    ("vaults", "Bóvedas", "Vaults"),
    ("views", "Vistas", "Views"),
    ("own_folder", "Carpeta propia", "Own folder"),
    ("choose_folder", "Elegir carpeta…", "Choose folder…"),
    ("choose_folder_title", "Elige la carpeta de tus notas", "Choose your notes folder"),
    ("view_all", "Todas", "All"),
    ("view_inbox", "Bandeja", "Inbox"),
    ("view_daily", "Diario", "Daily"),
    ("view_pinned", "Fijadas", "Pinned"),
    ("notes_title", "Notas", "Notes"),
    ("settings", "Configuración", "Settings"),
    ("new_note", "Nueva nota", "New note"),
    ("new_note_hint", "Nueva nota (Ctrl+N)", "New note (Ctrl+N)"),
    ("search_in", "Buscar en {}", "Search in {}"),
    ("clear_search", "Borrar búsqueda", "Clear search"),
    ("today", "Hoy", "Today"),
    ("yesterday", "Ayer", "Yesterday"),
    ("results", "Resultados", "Results"),
    ("loading_notes", "Cargando notas…", "Loading notes…"),
    ("pinned", "Fijadas", "Pinned"),
    ("no_text", "Sin texto adicional", "No additional text"),
    ("empty_all_title", "Aún no hay notas", "No notes yet"),
    ("empty_all_sub", "Escribe en el editor y pulsa Ctrl+Enter para guardar. Desde cualquier app, abre Notas con {}.", "Type in the editor and press Ctrl+Enter to save. From any app, open Notas with {}."),
    ("empty_inbox_title", "La bandeja está vacía", "The inbox is empty"),
    ("empty_inbox_sub", "Elige «Bandeja» como destino (Alt+3) para juntar ideas sueltas en un solo archivo.", "Pick “Inbox” as the destination (Alt+3) to collect loose ideas in one file."),
    ("empty_daily_title", "Sin notas diarias", "No daily notes"),
    ("empty_daily_sub", "Elige «Diario» (Alt+2) y cada captura se añade a la nota de hoy con su hora.", "Pick “Daily” (Alt+2) and each capture is added to today’s note with its time."),
    ("empty_pinned_title", "Nada fijado", "Nothing pinned"),
    ("empty_pinned_sub", "Haz clic derecho en una nota y elige «Fijar» para tenerla siempre arriba.", "Right-click a note and choose “Pin” to keep it at the top."),
    ("empty_search_title", "Sin resultados", "No results"),
    ("empty_search_sub", "Prueba con otras palabras o una etiqueta, por ejemplo #idea.", "Try other words or a tag, for example #idea."),
    ("pin", "Fijar", "Pin"),
    ("unpin", "Desfijar", "Unpin"),
    ("open_in_obsidian", "Abrir en Obsidian", "Open in Obsidian"),
    ("reveal", "Mostrar en la carpeta", "Show in folder"),
    ("delete_note", "Eliminar nota", "Delete note"),
    ("note_menu", "Nota", "Note"),
    // editor
    ("toggle_sidebar", "Mostrar u ocultar la barra lateral (Ctrl+\\)", "Show or hide the sidebar (Ctrl+\\)"),
    ("back_to_list", "Volver a la lista", "Back to the list"),
    ("dest_hint", "Dónde se guarda (Alt+1…4)", "Where it is saved (Alt+1…4)"),
    ("save_in", "Guardar en", "Save to"),
    ("dest_new", "Nota nueva", "New note"),
    ("dest_new_desc", "Un archivo nuevo con el título", "A new file named after the title"),
    ("dest_daily", "Diario", "Daily"),
    ("dest_daily_desc", "Se añade a la nota de hoy, con la hora", "Added to today’s note, with the time"),
    ("dest_inbox", "Bandeja", "Inbox"),
    ("dest_inbox_desc", "Se añade al archivo de la bandeja", "Added to the inbox file"),
    ("dest_append", "Añadir a…", "Append to…"),
    ("dest_append_desc", "Al final de una nota que elijas", "At the end of a note you choose"),
    ("dest_append_to", "Añadir a {}", "Append to {}"),
    ("append_pick", "Añadir a una nota", "Append to a note"),
    ("append_search", "Buscar nota…", "Find a note…"),
    ("no_matches", "Ninguna nota coincide", "No matching notes"),
    ("title", "Título", "Title"),
    ("title_ph", "Título (opcional)", "Title (optional)"),
    ("title_ph_edit", "Nombre de la nota", "Note name"),
    ("add_tag", "+ etiqueta", "+ tag"),
    ("remove_tag", "Quitar #{}", "Remove #{}"),
    ("ph_compose", "Escribe o dicta…  Ctrl+Enter guarda.  # títulos, - [ ] tareas, ``` código, [[enlaces]]", "Type or dictate…  Ctrl+Enter saves.  # headings, - [ ] tasks, ``` code, [[links]]"),
    ("ph_edit", "Escribe tu nota…", "Write your note…"),
    ("dictate", "Dictar", "Dictate"),
    ("dictate_hint", "Dictado local en vivo (Ctrl+Shift+Espacio)", "Live local dictation (Ctrl+Shift+Space)"),
    ("listening", "Escuchando", "Listening"),
    ("listening_t", "Escuchando {}", "Listening {}"),
    ("mic_starting", "Abriendo micrófono…", "Opening microphone…"),
    ("mic_stopping", "Terminando…", "Finishing…"),
    ("recording_audio", "Grabando audio", "Recording audio"),
    ("stop", "Detener", "Stop"),
    ("list", "Lista", "List"),
    ("list_hint", "Convertir la línea en tarea (Ctrl+L)", "Turn the line into a task (Ctrl+L)"),
    ("image", "Imagen", "Image"),
    ("image_hint", "Insertar una imagen", "Insert an image"),
    ("pick_image", "Elige una imagen", "Choose an image"),
    ("images", "Imágenes", "Images"),
    ("ai", "IA", "AI"),
    ("ai_hint", "Acciones de IA (Ctrl+J)", "AI actions (Ctrl+J)"),
    ("save", "Guardar", "Save"),
    ("save_to", "Guardar en {} (Ctrl+Enter)", "Save to {} (Ctrl+Enter)"),
    ("saved", "Guardado", "Saved"),
    ("saving", "Guardando…", "Saving…"),
    ("save_error", "No se pudo guardar", "Could not save"),
    // toasts
    ("nothing_to_save", "Escribe algo antes de guardar", "Write something before saving"),
    ("no_vault", "No hay una carpeta de notas abierta", "No notes folder is open"),
    ("saved_as", "Guardada como «{}»", "Saved as “{}”"),
    ("saved_in", "Guardada en {}", "Saved to {}"),
    ("open", "Abrir", "Open"),
    ("save_failed", "No se pudo guardar: {}", "Could not save: {}"),
    ("read_failed", "No se pudo abrir la nota: {}", "Could not open the note: {}"),
    ("list_failed", "No se pudo leer la carpeta: {}", "Could not read the folder: {}"),
    ("vault_open_failed", "No se pudo abrir la carpeta: {}", "Could not open the folder: {}"),
    ("rename_failed", "No se pudo renombrar: {}", "Could not rename: {}"),
    ("moved_to_trash", "«{}» se movió a la papelera", "“{}” moved to the trash"),
    ("trash_failed", "No se pudo eliminar: {}", "Could not delete: {}"),
    ("undo", "Deshacer", "Undo"),
    ("restored", "Nota restaurada", "Note restored"),
    ("restore_failed", "No se pudo restaurar: {}", "Could not restore: {}"),
    ("not_obsidian", "Esta carpeta no es una bóveda de Obsidian", "This folder is not an Obsidian vault"),
    ("link_missing", "No existe la nota «{}»", "There is no note “{}”"),
    ("attach_failed", "No se pudo guardar el adjunto: {}", "Could not save the attachment: {}"),
    ("copied", "Copiado", "Copied"),
    ("dismiss", "Cerrar aviso", "Dismiss"),
    ("keep_mine", "Mantener mío", "Keep mine"),
    ("load_disk", "Cargar del disco", "Load from disk"),
    ("discard_mine", "Descartar mis cambios", "Discard my changes"),
    ("conflict_changed", "«{}» cambió fuera de Notas y tienes cambios sin guardar.", "“{}” changed outside Notas and you have unsaved changes."),
    ("conflict_missing", "«{}» se eliminó o movió fuera de Notas y tienes cambios sin guardar.", "“{}” was deleted or moved outside Notas and you have unsaved changes."),
    ("conflict_word", "conflicto", "conflict"),
    ("note_gone", "«{}» ya no está en la carpeta (se eliminó o movió fuera de Notas).", "“{}” is no longer in the folder (deleted or moved outside Notas)."),
    ("renamed_to", "Ya existía una nota con ese nombre; se guardó como «{}»", "A note with that name already existed; saved as “{}”"),
    ("save_conflict", "Cambió en el disco", "Changed on disk"),
    ("tags", "Etiquetas", "Tags"),
    ("add_tag_hint", "Escribe y pulsa Enter, espacio o coma", "Type and press Enter, space or comma"),
    ("voice_no_mic", "No se encontró un micrófono. Conecta uno o elígelo en Configuración › Voz.", "No microphone found. Connect one or choose it in Settings › Voice."),
    ("voice_model_error", "No se pudo cargar el modelo de voz: {}", "Could not load the voice model: {}"),
    ("voice_error", "Error de dictado: {}", "Dictation error: {}"),
    ("mic_busy_obsidian", "El micrófono lo está usando el dictado de Obsidian", "The microphone is in use by Obsidian dictation"),
    ("voice_note_name", "Nota de voz", "Voice note"),
    ("model_ready", "Modelo de voz listo. Ya puedes dictar sin internet.", "Voice model ready. You can now dictate offline."),
    // model card
    ("model_title", "Modelo de voz local", "Local voice model"),
    ("model_sub", "Parakeet TDT 0.6B v3 · ~670 MB. Se descarga una sola vez; el dictado funciona sin internet y tu voz nunca sale del equipo.", "Parakeet TDT 0.6B v3 · ~670 MB. Downloaded once; dictation works offline and your voice never leaves this computer."),
    ("mb_of_mb", "{} MB de {} MB", "{} MB of {} MB"),
    ("download", "Descargar", "Download"),
    ("retry", "Reintentar", "Retry"),
    ("not_now", "Ahora no", "Not now"),
    ("cancel", "Cancelar", "Cancel"),
    ("close", "Cerrar", "Close"),
    ("model_failed", "La descarga falló: {}", "The download failed: {}"),
    // AI
    ("ai_menu_title", "IA · selección o nota entera", "AI · selection or whole note"),
    ("ai_improve", "Mejorar redacción", "Improve writing"),
    ("ai_fix", "Corregir ortografía", "Fix spelling"),
    ("ai_summarize", "Resumir", "Summarize"),
    ("ai_tasks", "Extraer tareas", "Extract tasks"),
    ("ai_format", "Dar formato", "Format"),
    ("ai_translate", "Traducir", "Translate"),
    ("ai_translate_menu", "Traducir…", "Translate…"),
    ("ai_continue", "Continuar", "Continue"),
    ("ai_title_tags", "Título y etiquetas", "Title and tags"),
    ("ai_ask", "Preguntar", "Ask"),
    ("ai_ask_menu", "Preguntar…", "Ask…"),
    ("ai_ask_title", "¿Qué quieres hacer con la nota?", "What should AI do with the note?"),
    ("ai_ask_ph", "Ej.: conviértela en una lista de tareas", "E.g. turn it into a checklist"),
    ("ai_translate_title", "Traducir a", "Translate to"),
    ("ai_translate_ph", "Automático (español ↔ inglés)", "Automatic (Spanish ↔ English)"),
    ("ai_run", "Enviar", "Send"),
    ("ai_thinking", "Pensando…", "Thinking…"),
    ("ai_error", "La IA no pudo responder", "AI could not answer"),
    ("ai_on_selection", "sobre la selección", "on the selection"),
    ("ai_on_note", "sobre toda la nota", "on the whole note"),
    ("ai_empty", "La nota está vacía", "The note is empty"),
    ("ai_off_hint", "Activa la IA en Configuración › IA", "Turn on AI in Settings › AI"),
    ("replace", "Reemplazar", "Replace"),
    ("insert_below", "Insertar debajo", "Insert below"),
    ("copy", "Copiar", "Copy"),
    ("apply", "Aplicar", "Apply"),
    // tray
    ("tray_new", "Nueva nota", "New note"),
    ("tray_notes", "Mis notas", "My notes"),
    ("tray_dictate", "Dictar", "Dictate"),
    ("tray_quit", "Salir", "Quit"),
    // settings
    ("tab_general", "General", "General"),
    ("tab_appearance", "Apariencia", "Appearance"),
    ("tab_notes", "Notas", "Notes"),
    ("tab_voice", "Voz", "Voice"),
    ("tab_ai", "IA", "AI"),
    ("tab_about", "Acerca de", "About"),
    ("section_language", "Idioma", "Language"),
    ("language", "Idioma de la interfaz", "Interface language"),
    ("language_hint", "Los nombres de archivo y fechas nuevas también lo siguen.", "New file names and dates follow it too."),
    ("lang_auto", "Automático (sistema)", "Automatic (system)"),
    ("section_window", "Ventana", "Window"),
    ("hotkey", "Atajo global", "Global shortcut"),
    ("hotkey_hint", "Muestra u oculta Notas desde cualquier app. Haz clic para cambiarlo.", "Shows or hides Notas from any app. Click to change it."),
    ("hotkey_capture_hint", "Pulsa la combinación nueva (Esc cancela).", "Press the new combination (Esc cancels)."),
    ("hotkey_press", "Pulsa el atajo…", "Press the shortcut…"),
    ("hotkey_need_modifier", "Usa Ctrl, Alt o Win/⌘ junto con una tecla.", "Use Ctrl, Alt or Win/⌘ together with a key."),
    ("hotkey_invalid", "Esa combinación no se puede usar como atajo.", "That combination can’t be used as a shortcut."),
    ("hotkey_conflict", "{} ya lo usa otra aplicación. Prueba otra combinación.", "{} is already used by another app. Try another combination."),
    ("hotkey_set", "Atajo cambiado a {}", "Shortcut changed to {}"),
    ("reset", "Restablecer", "Reset"),
    ("close_to_tray", "Cerrar a la bandeja del sistema", "Close to the system tray"),
    ("close_to_tray_hint", "Al cerrar la ventana Notas sigue disponible con el atajo.", "Closing the window keeps Notas available through the shortcut."),
    ("start_with_system", "Iniciar con el sistema", "Start with the system"),
    ("start_with_system_hint", "Se abre oculto en la bandeja al iniciar sesión.", "Opens hidden in the tray when you sign in."),
    ("autostart_failed", "No se pudo cambiar el inicio automático: {}", "Could not change start with the system: {}"),
    ("after_save", "Después de guardar", "After saving"),
    ("after_save_hint", "Qué hacer tras Ctrl+Enter.", "What happens after Ctrl+Enter."),
    ("after_save_stay", "Seguir aquí", "Stay"),
    ("after_save_hide", "Ocultar ventana", "Hide window"),
    ("section_shortcuts", "Atajos de teclado", "Keyboard shortcuts"),
    ("sc_new", "Nueva nota", "New note"),
    ("sc_save", "Guardar la captura", "Save the capture"),
    ("sc_dest", "Elegir destino", "Choose destination"),
    ("sc_search", "Buscar", "Search"),
    ("sc_ai", "Menú de IA", "AI menu"),
    ("sc_dictate", "Empezar o detener el dictado", "Start or stop dictation"),
    ("sc_theme", "Cambiar de tema", "Switch theme"),
    ("sc_sidebar", "Mostrar u ocultar la barra lateral", "Show or hide the sidebar"),
    ("sc_task", "Convertir la línea en tarea", "Task on the line"),
    ("sc_table", "Insertar una tabla", "Insert a table"),
    ("sc_esc", "Cerrar menús, detener dictado, ocultar", "Close menus, stop dictation, hide"),
    ("theme", "Tema", "Theme"),
    ("theme_habitual", "Lo habitual", "Habitual"),
    ("theme_habitual_desc", "Limpio, como Apple Notes", "Clean, like Apple Notes"),
    ("theme_ficha", "Ficha", "Ficha"),
    ("theme_ficha_desc", "Papel y tinta, fichas de estudio", "Paper and ink, index cards"),
    ("theme_bitacora", "Bitácora", "Logbook"),
    ("theme_bitacora_desc", "Cuaderno de laboratorio con horas", "Lab notebook with times"),
    ("appearance", "Apariencia", "Appearance"),
    ("appearance_hint", "Claro, oscuro o el del sistema.", "Light, dark or the system’s."),
    ("appearance_system", "Sistema", "System"),
    ("appearance_light", "Claro", "Light"),
    ("appearance_dark", "Oscuro", "Dark"),
    ("section_vault", "Bóveda", "Vault"),
    ("vault_folder", "Carpeta de notas", "Notes folder"),
    ("choose", "Elegir…", "Choose…"),
    ("obsidian_detected", "Bóveda de Obsidian: se respetan sus notas diarias ({}) y su carpeta de adjuntos.", "Obsidian vault: its daily notes ({}) and attachments folder are respected."),
    ("section_capture", "Capturas", "Captures"),
    ("inbox_file", "Archivo de la bandeja", "Inbox file"),
    ("inbox_file_hint", "Vacío = el predeterminado.", "Empty = the default."),
    ("notes_folder", "Carpeta para notas nuevas", "Folder for new notes"),
    ("notes_folder_hint", "Relativa a la bóveda. Vacío = la raíz.", "Relative to the vault. Empty = the root."),
    ("vault_root", "Raíz de la bóveda", "Vault root"),
    ("default_dest", "Destino por defecto", "Default destination"),
    ("default_dest_hint", "Con el que empieza cada captura.", "What each capture starts with."),
    ("section_model", "Modelo", "Model"),
    ("model_installed", "Instalado · {} MB en disco. Funciona sin internet.", "Installed · {} MB on disk. Works offline."),
    ("model_removed", "Modelo de voz eliminado", "Voice model removed"),
    ("model_remove_failed", "No se pudo eliminar el modelo: {}", "Could not remove the model: {}"),
    ("remove", "Eliminar", "Remove"),
    ("section_mic", "Micrófono", "Microphone"),
    ("microphone", "Micrófono", "Microphone"),
    ("microphone_hint", "El que se usa para dictar.", "The one used for dictation."),
    ("mic_default", "Predeterminado del sistema", "System default"),
    ("mic_test", "Probar micrófono", "Test microphone"),
    ("mic_test_hint", "Habla y mira el nivel y el texto.", "Speak and watch the level and the text."),
    ("mic_test_speak", "Habla ahora…", "Speak now…"),
    ("test", "Probar", "Test"),
    ("keep_audio", "Guardar el audio del dictado", "Keep the dictation audio"),
    ("keep_audio_hint", "Adjunta un .wav a la nota además del texto (nota de voz).", "Attaches a .wav to the note besides the text (voice note)."),
    ("section_obsidian", "Obsidian", "Obsidian"),
    ("bridge", "Permitir dictado desde Obsidian", "Allow dictation from Obsidian"),
    ("bridge_hint", "El complemento de Notas para Obsidian usa este modelo local mientras la app está abierta. Solo conexiones locales con clave.", "The Notas plugin uses this local model while the app is open. Local, token-protected connections only."),
    ("section_ai", "Inteligencia artificial", "Artificial intelligence"),
    ("ai_provider", "Proveedor", "Provider"),
    ("ai_provider_hint", "Claude Code usa tu suscripción; la API usa tu clave.", "Claude Code uses your subscription; the API uses your key."),
    ("ai_off", "Desactivada", "Off"),
    ("ai_claude_code", "Claude Code", "Claude Code"),
    ("ai_api", "API", "API"),
    ("cc_found", "Claude Code está instalado (comando «claude»).", "The Claude Code CLI was found."),
    ("cc_missing", "No se encontró el comando «claude». Instala Claude Code e inicia sesión.", "The “claude” command was not found. Install Claude Code and sign in."),
    ("ai_model", "Modelo", "Model"),
    ("ai_model_hint", "Opus es el más capaz; Haiku el más rápido.", "Opus is the most capable; Haiku the fastest."),
    ("api_key", "Clave de la API", "API key"),
    ("api_key_hint", "Se guarda en el llavero del sistema, nunca en archivos.", "Stored in the system keychain, never in files."),
    ("api_key_saved", "Guardada en el llavero del sistema.", "Saved in the system keychain."),
    ("saved_key", "Guardada", "Saved"),
    ("delete_key", "Borrar clave", "Delete key"),
    ("ai_test", "Conexión", "Connection"),
    ("ai_test_hint", "Envía una petición mínima.", "Sends a tiny request."),
    ("ai_testing", "Probando…", "Testing…"),
    ("ai_test_ok", "Funciona: «{}»", "Works: “{}”"),
    ("test_connection", "Probar conexión", "Test connection"),
    ("ai_privacy", "La IA es opcional. Solo cuando la usas, el texto de la nota (o la selección) se envía a Anthropic.", "AI is optional. Only when you use it is the note text (or selection) sent to Anthropic."),
    ("version", "Versión {}", "Version {}"),
    ("privacy", "Privacidad", "Privacy"),
    ("privacy_text", "Tus notas son archivos Markdown normales en tu carpeta. El dictado se procesa en este equipo, sin internet. Nada sale de tu equipo salvo que actives la IA o sincronices una carpeta con GitHub. Notas consulta a GitHub si hay una versión nueva (una petición, como máximo cada 24 horas, desactivable en Ajustes); no envía datos tuyos ni telemetría.", "Your notes are plain Markdown files in your folder. Dictation runs on this computer, offline. Nothing leaves your computer unless you turn on AI or sync a folder with GitHub. Notas asks GitHub whether a new version exists (one request, at most every 24 hours, can be turned off in Settings); it sends no data about you and has no telemetry."),
    ("licenses", "Licencias", "Licenses"),
    ("licenses_text", "Notas es software libre (MIT o Apache-2.0). Usa Parakeet TDT (CC-BY-4.0, NVIDIA), Silero VAD (MIT), ONNX Runtime (MIT), CodeMirror (MIT) y Dioxus (MIT/Apache-2.0).", "Notas is free software (MIT or Apache-2.0). It uses Parakeet TDT (CC-BY-4.0, NVIDIA), Silero VAD (MIT), ONNX Runtime (MIT), CodeMirror (MIT) and Dioxus (MIT/Apache-2.0)."),
    ("third_party", "Licencias de terceros", "Third-party licenses"),
    ("source_code", "Código fuente", "Source code"),
    ("open_logs", "Abrir registro", "Open log"),
    // GitHub sync
    ("tray_sync", "Sincronizar ahora", "Sync now"),
    ("tray_update", "Hay una actualización: Notas {}", "Update available: Notas {}"),
    // updates
    ("update_title", "Notas {} disponible", "Notas {} available"),
    ("update_sub", "Tienes la versión {}.", "You have version {}."),
    ("update_notes", "Ver novedades", "What's new"),
    ("update_install", "Descargar e instalar", "Download and install"),
    ("update_open", "Abrir la descarga", "Open download page"),
    ("update_skip", "Omitir esta versión", "Skip this version"),
    ("update_later", "Más tarde", "Later"),
    ("update_downloading", "Descargando… {}", "Downloading… {}"),
    ("update_verifying", "Verificando la descarga…", "Verifying the download…"),
    ("update_failed", "No se pudo descargar o verificar la actualización. Puedes descargarla desde la página de la versión.", "Could not download or verify the update. You can get it from the release page."),
    ("section_updates", "Actualizaciones", "Updates"),
    ("check_updates", "Buscar actualizaciones", "Check for updates"),
    ("check_updates_hint", "Una consulta a GitHub como máximo cada 24 horas. No se envía nada tuyo.", "One request to GitHub at most every 24 hours. Nothing about you is sent."),
    ("check_now", "Buscar ahora", "Check now"),
    ("checking", "Buscando…", "Checking…"),
    ("last_checked", "Última búsqueda: {}", "Last checked: {}"),
    ("never_checked", "Aún no se ha buscado.", "Not checked yet."),
    ("up_to_date", "Tienes la última versión.", "You have the latest version."),
    ("check_failed", "No se pudo comprobar (sin conexión o GitHub no responde).", "Could not check (offline or GitHub is not responding)."),
    ("update_available_about", "Hay una versión nueva: {}", "A new version is available: {}"),
    ("tab_sync", "Sincronización", "Sync"),
    ("sync_title", "Sincronizar con GitHub", "Sync with GitHub"),
    // note history
    ("history_title", "Historial de versiones", "Version history"),
    ("history_loading", "Leyendo el historial…", "Reading the history…"),
    ("history_loading_version", "Cargando la versión…", "Loading the version…"),
    ("history_not_repo", "Esta nota no está en un repositorio Git, así que no hay versiones guardadas. Sincroniza su carpeta con GitHub y cada sincronización guardará una versión.", "This note is not in a Git repository, so there are no saved versions. Sync its folder with GitHub and every sync will keep a version."),
    ("history_open_sync", "Sincronizar con GitHub…", "Sync with GitHub…"),
    ("history_none", "Esta nota aún no tiene versiones guardadas. Aparecerán tras la próxima sincronización.", "This note has no saved versions yet. They will show up after the next sync."),
    ("history_error", "No se pudo leer el historial: {}", "Could not read the history: {}"),
    ("history_changes", "Cambios desde esta versión hasta la actual", "Changes from this version to the current one"),
    ("history_same", "Igual que la versión actual", "Same as the current version"),
    ("history_restore", "Restaurar esta versión", "Restore this version"),
    ("history_copy", "Copiar", "Copy"),
    ("history_copied", "Versión copiada al portapapeles", "Version copied to the clipboard"),
    ("history_restored", "Versión del {} restaurada. {} para deshacer.", "Version from {} restored. {} to undo."),
    ("sync_folder", "Carpeta", "Folder"),
    ("sync_pick_sub", "Elegir subcarpeta…", "Choose subfolder…"),
    ("sync_pick_title", "Elige la carpeta que quieres sincronizar", "Choose the folder to sync"),
    ("sync_pick_outside", "Elige una carpeta dentro de la bóveda.", "Choose a folder inside the vault."),
    ("sync_git_missing", "Para sincronizar hace falta Git instalado en este equipo.", "Syncing needs Git installed on this computer."),
    ("sync_install_git", "Descargar Git", "Get Git"),
    ("sync_get_gh", "Instalar GitHub CLI", "Get GitHub CLI"),
    ("sync_use_token", "Usar un token", "Use a token"),
    ("sync_reading", "Leyendo la carpeta…", "Reading the folder…"),
    ("sync_checking_account", "Comprobando tu cuenta de GitHub…", "Checking your GitHub account…"),
    ("sync_status", "Estado", "Status"),
    ("sync_repo", "Repositorio", "Repository"),
    ("sync_branch", "Rama", "Branch"),
    ("sync_changes", "Cambios", "Changes"),
    ("sync_last", "Última sincronización", "Last sync"),
    ("sync_up_to_date", "Al día", "Up to date"),
    ("sync_dirty", "Modificados: {}", "Changed: {}"),
    ("sync_ahead", "Por subir: {}", "To push: {}"),
    ("sync_behind", "Por bajar: {}", "To pull: {}"),
    ("sync_running", "Sincronizando…", "Syncing…"),
    ("sync_never", "Nunca", "Never"),
    ("sync_just_now", "Ahora mismo", "Just now"),
    ("sync_min_ago", "Hace {} min", "{} min ago"),
    ("sync_today_at", "Hoy, {}", "Today, {}"),
    ("sync_conflict_label", "Copias por conflicto", "Conflict copies"),
    ("sync_now", "Sincronizar ahora", "Sync now"),
    ("sync_auto", "Automático", "Automatic"),
    ("sync_interval", "Frecuencia", "Frequency"),
    ("sync_interval_hint", "Sube tus cambios y baja los de otros equipos cada cierto tiempo.", "Pushes your changes and pulls the ones from other computers every so often."),
    ("sync_manual", "Manual", "Manual"),
    ("sync_5", "Cada 5 min", "Every 5 min"),
    ("sync_15", "Cada 15 min", "Every 15 min"),
    ("sync_30", "Cada 30 min", "Every 30 min"),
    ("sync_60", "Cada hora", "Every hour"),
    ("sync_every", "Cada {} min", "Every {} min"),
    ("sync_on_start", "Sincronizar al abrir", "Sync on start"),
    ("sync_on_start_hint", "Unos segundos después de abrir Notas.", "A few seconds after Notas starts."),
    ("sync_disconnect", "Desconectar", "Disconnect"),
    ("sync_disconnect_hint", "Deja de sincronizar. La carpeta, el repositorio y su historial no se borran.", "Stops syncing. The folder, the repository and its history are not deleted."),
    ("sync_create", "Crear repositorio nuevo", "Create a new repository"),
    ("sync_repo_name", "Nombre", "Name"),
    ("sync_repo_name_hint", "Se crea en tu cuenta de GitHub.", "Created in your GitHub account."),
    ("sync_repo_name_bad", "Usa letras, números, guiones, puntos o guiones bajos.", "Use letters, numbers, hyphens, dots or underscores."),
    ("sync_private", "Privado", "Private"),
    ("sync_private_hint", "Solo tú (y quien invites) puede verlo.", "Only you (and people you invite) can see it."),
    ("sync_public_hint", "Cualquiera en internet podrá leer estas notas.", "Anyone on the internet will be able to read these notes."),
    ("sync_description", "Descripción", "Description"),
    ("sync_optional", "Opcional", "Optional"),
    ("sync_create_btn", "Crear y subir", "Create and push"),
    ("sync_creating", "Creando…", "Creating…"),
    ("sync_connect", "Conectar con repositorio existente", "Connect an existing repository"),
    ("sync_remote", "Repositorio", "Repository"),
    ("sync_remote_hint", "URL o usuario/repositorio. Si ya tiene notas, se juntan con las tuyas sin borrar nada.", "URL or owner/repository. If it already has notes, they are merged with yours without deleting anything."),
    ("sync_connect_btn", "Conectar", "Connect"),
    ("sync_connecting", "Conectando…", "Connecting…"),
    ("sync_list_repos", "Ver mis repositorios", "Show my repositories"),
    ("sync_filter", "Filtrar repositorios", "Filter repositories"),
    ("sync_no_repos", "Ningún repositorio coincide.", "No repository matches."),
    ("sync_private_short", "privado", "private"),
    ("sync_public_short", "público", "public"),
    ("sync_account_gh", "Se usará tu cuenta de GitHub CLI ({}).", "Your GitHub CLI account ({}) will be used."),
    ("sync_account_token", "Se usará el token de GitHub guardado en este equipo.", "The GitHub token saved on this computer will be used."),
    ("sync_account_none", "Para crear repositorios instala GitHub CLI y ejecuta «gh auth login», o guarda un token. Para conectar uno existente basta con Git.", "To create repositories install GitHub CLI and run “gh auth login”, or save a token. Connecting an existing one only needs Git."),
    ("sync_privacy", "Solo se suben a GitHub las carpetas que conectas. Los repositorios nuevos son privados salvo que elijas lo contrario.", "Only the folders you connect are pushed to GitHub. New repositories are private unless you choose otherwise."),
    ("sync_created", "Repositorio creado: {}", "Repository created: {}"),
    ("sync_connected", "Carpeta conectada y sincronizada.", "Folder connected and synced."),
    ("sync_disconnected", "La carpeta ya no se sincroniza.", "The folder no longer syncs."),
    ("sync_conflicts", "Hubo cambios en los dos lados; la otra versión se guardó al lado: {}. No se perdió nada.", "Both sides changed; the other version was saved next to yours: {}. Nothing was lost."),
    ("sync_failed", "No se pudo sincronizar {}: {}", "Could not sync {}: {}"),
    ("sync_folders", "Carpetas sincronizadas", "Synced folders"),
    ("sync_none", "Ninguna carpeta se sincroniza todavía. Haz clic derecho en una bóveda o una nota y elige «Sincronizar con GitHub».", "No folder syncs yet. Right-click a vault or a note and choose “Sync with GitHub”."),
    ("sync_open", "Abrir…", "Open…"),
    ("sync_account", "Cuenta de GitHub", "GitHub account"),
    ("sync_gh_ok", "Conectado como {}.", "Signed in as {}."),
    ("sync_gh_missing", "No está instalado o no has iniciado sesión (gh auth login).", "Not installed or not signed in (gh auth login)."),
    ("sync_recheck", "Volver a comprobar", "Check again"),
    ("sync_token", "Token de GitHub", "GitHub token"),
    ("sync_token_hint", "Alternativa a GitHub CLI: un token de acceso fine-grained con permisos de contenido (lectura y escritura) y administración. Se guarda en el almacén de credenciales del sistema.", "Alternative to GitHub CLI: a fine-grained access token with contents (read and write) and administration permissions. It is kept in the system credential store."),
    ("sync_token_saved", "Guardado en el almacén de credenciales del sistema.", "Saved in the system credential store."),
    ("sync_token_ok", "Token válido de {}. Guardado.", "Valid token for {}. Saved."),
    ("sync_token_save", "Guardar token", "Save token"),
    ("sync_token_checking", "Comprobando…", "Checking…"),
    ("sync_token_delete", "Borrar token", "Delete token"),
    ("sync_token_create", "Crear un token en GitHub", "Create a token on GitHub"),
    ("sync_help_title", "Cómo funciona", "How it works"),
    ("sync_help", "Cada carpeta conectada es un repositorio Git. Al sincronizar, Notas guarda tus cambios en un commit, baja los de otros equipos y sube los tuyos. Usa el Git de tu equipo y tu sesión de GitHub CLI.", "Each connected folder is a Git repository. When syncing, Notas commits your changes, pulls the ones from other computers and pushes yours. It uses your computer's Git and your GitHub CLI session."),
    ("sync_help_conflicts", "Si una nota cambió en los dos lados, tu versión se queda en su sitio y la otra se guarda al lado como «nombre (conflicto fecha).md». Nunca se pierde nada.", "If a note changed on both sides, your version stays in place and the other one is saved next to it as “name (conflict date).md”. Nothing is ever lost."),
    ("sync_ind_off", "Sin sincronizar. Clic para conectar con GitHub", "Not synced. Click to connect to GitHub"),
    ("sync_ind_ok", "Sincronizada con GitHub", "Synced with GitHub"),
    ("sync_ind_busy", "Sincronizando…", "Syncing…"),
    ("sync_ind_pending", "Hay cambios por sincronizar", "Changes waiting to sync"),
    ("sync_ind_error", "Error al sincronizar", "Sync error"),
    ("sync_note_folder", "Sincronizar su carpeta…", "Sync its folder…"),
    // clone from GitHub
    ("clone_from_github", "Clonar desde GitHub…", "Clone from GitHub…"),
    ("clone_side", "Clonar de GitHub…", "Clone from GitHub…"),
    ("clone_title", "Clonar desde GitHub", "Clone from GitHub"),
    ("clone_intro", "Trae a esta computadora un repositorio de notas que ya tienes en GitHub. Queda conectado y se sincroniza como cualquier carpeta.", "Bring a notes repository you already have on GitHub to this computer. It stays connected and syncs like any other folder."),
    ("clone_repo", "Repositorio", "Repository"),
    ("clone_remote_hint", "URL o usuario/repositorio.", "URL or owner/repository."),
    ("clone_dest", "Destino", "Destination"),
    ("clone_parent", "Ubicación", "Location"),
    ("clone_parent_hint", "Carpeta donde se creará la copia.", "Folder where the copy is created."),
    ("clone_pick_title", "Elige dónde guardar el repositorio", "Choose where to put the repository"),
    ("clone_name", "Nombre de la carpeta", "Folder name"),
    ("clone_name_bad", "Nombre no válido: no uses / \\ : * ? \" < > |", "Invalid name: do not use / \\ : * ? \" < > |"),
    ("clone_use_as", "Usar como", "Use as"),
    ("clone_as_folder", "Solo carpeta de notas", "Notes folder only"),
    ("clone_as_folder_hint", "Notas la abre como una carpeta normal.", "Notas opens it as a plain folder."),
    ("clone_as_obsidian", "Bóveda de Obsidian", "Obsidian vault"),
    ("clone_as_obsidian_hint", "Además la añade a la lista de bóvedas de Obsidian.", "Also adds it to Obsidian's vault list."),
    ("clone_obsidian_missing", "Obsidian no está instalado en esta computadora.", "Obsidian is not installed on this computer."),
    ("clone_get_obsidian", "Descargar Obsidian", "Get Obsidian"),
    ("clone_open_obsidian", "Abrir en Obsidian ahora", "Open in Obsidian now"),
    ("clone_open_obsidian_hint", "Al terminar, abre la bóveda en Obsidian.", "When done, opens the vault in Obsidian."),
    ("clone_obsidian_running", "Obsidian está abierto. Si la bóveda no aparece en su lista, ciérralo y vuelve a abrirlo, o usa «Abrir carpeta como bóveda» en Obsidian.", "Obsidian is open. If the vault does not show up in its list, quit and reopen it, or use “Open folder as vault” in Obsidian."),
    ("clone_after", "Después de clonar", "After cloning"),
    ("clone_auto", "Sincronizar automáticamente", "Sync automatically"),
    ("clone_auto_hint", "Sube y baja cambios cada cierto tiempo.", "Pushes and pulls changes every so often."),
    ("clone_open_here", "Abrir en Notas", "Open in Notas"),
    ("clone_open_here_hint", "La usa como bóveda actual.", "Makes it the current vault."),
    ("clone_btn", "Clonar", "Clone"),
    ("clone_phase_connect", "Conectando…", "Connecting…"),
    ("clone_phase_prepare", "Preparando…", "Preparing…"),
    ("clone_phase_receive", "Descargando", "Downloading"),
    ("clone_phase_resolve", "Procesando", "Processing"),
    ("clone_phase_checkout", "Escribiendo archivos", "Writing files"),
    ("clone_progress_pct", "{} {} %", "{} {}%"),
    ("clone_auth_guide", "Para repositorios privados inicia sesión con GitHub CLI (ejecuta gh auth login en una terminal) o guarda un token en Configuración › Sincronización.", "For private repositories sign in with GitHub CLI (run gh auth login in a terminal) or save a token in Settings › Sync."),
    ("clone_done", "Clonado: {} notas.", "Cloned: {} notes."),
    ("clone_privacy", "Solo se descarga el repositorio que elijas. A partir de ahí, los cambios de esta carpeta se suben a ese repositorio.", "Only the repository you choose is downloaded. From then on, changes in this folder are pushed to that repository."),
    ("obsidian_label", "Obsidian", "Obsidian"),
    ("obsidian_open", "Abrir en Obsidian", "Open in Obsidian"),
    ("obsidian_register", "Registrar en Obsidian", "Add to Obsidian"),
    ("obsidian_registered", "Añadida a las bóvedas de Obsidian.", "Added to Obsidian's vaults."),
    ("obsidian_registered_running", "Obsidian está abierto: si no la ves en su lista, ciérralo y vuelve a abrirlo.", "Obsidian is open: if you do not see it in its list, quit and reopen it."),
    ("obsidian_register_failed", "No se pudo registrar en Obsidian: {}", "Could not add it to Obsidian: {}"),
    ("obsidian_is_vault", "Bóveda de Obsidian", "Obsidian vault"),
    ("obsidian_not_vault", "No está en la lista de Obsidian", "Not in Obsidian's list"),
    // welcome (first run)
    ("welcome_title", "Te damos la bienvenida a Notas", "Welcome to Notas"),
    ("welcome_text", "Tus notas se guardan en {}. ¿Ya tienes notas en otra carpeta o en GitHub?", "Your notes are saved in {}. Already have notes in another folder or on GitHub?"),
    ("welcome_dismiss", "Empezar aquí", "Start here"),
    ("empty_elsewhere", "¿Tus notas están en otro sitio?", "Are your notes somewhere else?"),
    ("view_on_github", "Ver en GitHub", "View on GitHub"),
];

fn map() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static MAP: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    MAP.get_or_init(|| TABLE.iter().map(|(k, es, en)| (*k, (*es, *en))).collect())
}

/// Translated string; unknown keys return a static placeholder and are logged once.
pub fn tr(lang: Lang, key: &str) -> &'static str {
    match map().get(key) {
        Some((es, en)) => match lang {
            Lang::Es => es,
            Lang::En => en,
        },
        None => {
            log::warn!("i18n: missing key {key}");
            "…"
        }
    }
}

/// Like [`tr`] with `{}` placeholders filled in order.
pub fn trf(lang: Lang, key: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut parts = tr(lang, key).split("{}");
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for (i, p) in parts.enumerate() {
        out.push_str(args.get(i).copied().unwrap_or(""));
        out.push_str(p);
    }
    out
}

const WEEKDAYS_ES: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];
const WEEKDAYS_EN: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS_ES: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];
const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// "Lunes" / "Monday".
pub fn weekday(lang: Lang, d: Weekday) -> String {
    let i = d.num_days_from_monday() as usize;
    match lang {
        Lang::Es => cap(WEEKDAYS_ES[i]),
        Lang::En => WEEKDAYS_EN[i].to_string(),
    }
}

/// "lun" / "Mon".
pub fn weekday_short(lang: Lang, d: Weekday) -> String {
    let i = d.num_days_from_monday() as usize;
    match lang {
        Lang::Es => cap(&WEEKDAYS_ES[i].chars().take(3).collect::<String>()),
        Lang::En => WEEKDAYS_EN[i][..3].to_string(),
    }
}

/// "12 de diciembre" / "December 12".
pub fn day_month(lang: Lang, d: NaiveDate) -> String {
    let m = d.month0() as usize;
    match lang {
        Lang::Es => format!("{} de {}", d.day(), MONTHS_ES[m]),
        Lang::En => format!("{} {}", MONTHS_EN[m], d.day()),
    }
}

/// "12/11/25" / "11/12/25".
pub fn short_date(lang: Lang, d: NaiveDate) -> String {
    match lang {
        Lang::Es => d.format("%d/%m/%y").to_string(),
        Lang::En => d.format("%m/%d/%y").to_string(),
    }
}

/// "miércoles, 16 de diciembre de 2026, 15:40" / "Wednesday, December 16, 2026, 15:40".
pub fn long_datetime(lang: Lang, dt: NaiveDateTime) -> String {
    let d = dt.date();
    let w = d.weekday().num_days_from_monday() as usize;
    let m = d.month0() as usize;
    let time = dt.format("%H:%M");
    match lang {
        Lang::Es => format!(
            "{}, {} de {} de {}, {}",
            WEEKDAYS_ES[w],
            d.day(),
            MONTHS_ES[m],
            d.year(),
            time
        ),
        Lang::En => format!(
            "{}, {} {}, {}, {}",
            WEEKDAYS_EN[w],
            MONTHS_EN[m],
            d.day(),
            d.year(),
            time
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_format() {
        assert_eq!(tr(Lang::Es, "today"), "Hoy");
        assert_eq!(trf(Lang::En, "mb_of_mb", &["1", "2"]), "1 MB of 2 MB");
        let mut seen = std::collections::HashSet::new();
        for (k, es, en) in TABLE {
            assert!(seen.insert(*k), "duplicate key {k}");
            assert_eq!(
                es.matches("{}").count(),
                en.matches("{}").count(),
                "placeholders differ in {k}"
            );
        }
        let dt = NaiveDate::from_ymd_opt(2026, 12, 16)
            .unwrap()
            .and_hms_opt(15, 40, 0)
            .unwrap();
        assert_eq!(
            long_datetime(Lang::Es, dt),
            "miércoles, 16 de diciembre de 2026, 15:40"
        );
    }
}
