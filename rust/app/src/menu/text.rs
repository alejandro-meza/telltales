//! Texts of the menu in English and Spanish, and the language setting.
//!
//! Only the menu is translated. Section names, option values and everything the
//! subcommands print stay in English: people type them and scripts read them.
use crate::storage::atomic;
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Es,
}

impl Lang {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "es" => Some(Self::Es),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Es => "Español",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::En => Self::Es,
            Self::Es => Self::En,
        }
    }

    /// `text` in this language. `{0}`, `{1}` stand for `values`.
    pub fn t(self, text: &str, values: &[&str]) -> String {
        let translated = SPANISH.iter().find(|(en, _)| *en == text);
        debug_assert!(translated.is_some(), "missing translation: {text}");
        let mut out = match (self, translated) {
            (Self::Es, Some((_, es))) => (*es).to_owned(),
            _ => text.to_owned(),
        };
        for (index, value) in values.iter().enumerate() {
            out = out.replace(&format!("{{{index}}}"), value);
        }
        out
    }
}

/// `TELLTALES_LANG`, when it names a known language.
pub fn override_lang() -> Option<Lang> {
    Lang::from_code(&env::var("TELLTALES_LANG").ok()?)
}

pub fn current() -> Lang {
    override_lang()
        .or_else(|| load(&settings_path()?))
        .unwrap_or_default()
}

pub fn save(lang: Lang) -> Result<(), String> {
    let path = settings_path().ok_or("home directory unavailable")?;
    store(&path, lang)
}

fn settings_path() -> Option<PathBuf> {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))?;
    Some(base.join("telltales").join("config.json"))
}

fn load(path: &Path) -> Option<Lang> {
    let settings: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    Lang::from_code(settings["language"].as_str()?)
}

/// Keep every other key, and refuse to replace a file we cannot read.
fn store(path: &Path, lang: Lang) -> Result<(), String> {
    let mut settings = match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => json!({}),
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let entries = settings
        .as_object_mut()
        .ok_or_else(|| format!("{} is not a JSON object", path.display()))?;
    entries.insert("language".into(), lang.code().into());
    atomic(path, format!("{settings:#}\n").as_bytes())
}

const SPANISH: &[(&str, &str)] = &[
    // Home
    ("Start here", "Para empezar"),
    ("Customize", "Personalizar"),
    ("Setup", "Configuración"),
    ("Install", "Instalar"),
    ("Update", "Actualizar"),
    ("Sections", "Secciones"),
    ("Options", "Opciones"),
    ("Inventory", "Inventario"),
    ("Uninstall", "Desinstalar"),
    ("Status and files", "Estado y archivos"),
    ("Switch tool", "Cambiar de programa"),
    ("Language", "Idioma"),
    ("Quit", "Salir"),
    ("Registered", "Registrado"),
    (
        "Registered, but turned off in Codex",
        "Registrado, pero apagado en Codex",
    ),
    (
        "Registered by another version",
        "Registrado por otra versión",
    ),
    ("Not registered yet", "Sin registrar"),
    (
        "Another tool is registered",
        "Hay otra herramienta registrada",
    ),
    ("Cannot read the settings", "No se pueden leer los ajustes"),
    ("Project", "Proyecto"),
    ("Preview · sample data", "Vista previa · datos de ejemplo"),
    (
        "Preview · Codex decides the final look",
        "Vista previa · el aspecto final lo decide Codex",
    ),
    ("Show telltales in {0}", "Mostrar telltales en {0}"),
    ("Point {0} to this copy", "Usar esta copia en {0}"),
    ("{0} of {1} on", "{0} de {1} activas"),
    (
        "Which file decides each value",
        "Qué archivo decide cada valor",
    ),
    ("Take it out of {0}", "Quitarlo de {0}"),
    (
        "MCP servers and agents in the footer",
        "Servidores MCP y agentes en el pie",
    ),
    // Tools
    ("Claude Code", "Claude Code"),
    ("Codex CLI · custom footer", "Codex CLI · pie propio"),
    (
        "Codex CLI · built-in items",
        "Codex CLI · ítems incorporados",
    ),
    ("Codex CLI", "Codex CLI"),
    (
        "Bars, plugins and skills, 16 sections",
        "Barras, plugins y skills, 16",
    ),
    (
        "Bars, goal and agents, 11 sections",
        "Barras, objetivo y agentes, 11",
    ),
    (
        "Fixed preset, nothing to configure",
        "Fijo, sin nada que configurar",
    ),
    (
        "which one do you want to configure?",
        "¿cuál querés configurar?",
    ),
    ("Status line", "Línea de estado"),
    ("Custom footer", "Pie propio"),
    ("Built-in items", "Ítems incorporados"),
    ("registered", "registrado"),
    ("not registered", "sin registrar"),
    // Editing
    ("Save to", "Guardar en"),
    ("project", "proyecto"),
    ("global", "global"),
    ("default", "por defecto"),
    ("executable", "ejecutable"),
    ("still on", "sigue activa"),
    ("still off", "sigue apagada"),
    ("on", "activa"),
    ("off", "apagada"),
    ("Identity", "Identidad"),
    ("Session", "Sesión"),
    ("Time", "Tiempo"),
    ("Plugins", "Plugins"),
    ("Codex", "Codex"),
    ("Choose with ← →", "Elegí con ← →"),
    ("Nothing to save.", "Nada que guardar."),
    ("Saved 1 change to {0}", "1 cambio guardado en {0}"),
    ("Saved {1} changes to {0}", "{1} cambios guardados en {0}"),
    (
        "{0} is still {1}: {2} wins over this file",
        "{0} sigue {1}: {2} manda sobre este archivo",
    ),
    (
        "Nothing was saved. Your changes are still here.",
        "No se guardó nada. Tus cambios siguen acá.",
    ),
    ("You have 1 unsaved change", "Hay 1 cambio sin guardar"),
    (
        "You have {0} unsaved changes",
        "Hay {0} cambios sin guardar",
    ),
    ("Keep editing", "Seguir editando"),
    ("Discard", "Descartar"),
    // Sections and options
    (
        "what the last delegated job did",
        "cómo terminó la última tarea delegada",
    ),
    (
        "user@host and the project path",
        "usuario@equipo y la ruta del proyecto",
    ),
    ("the active model", "el modelo activo"),
    ("how full the context window is", "cuánto contexto se usó"),
    (
        "5-hour and weekly quota, on Pro and Max plans",
        "cuota de 5 horas y semanal, en los planes Pro y Max",
    ),
    ("quota left in each window", "cuota de cada período"),
    (
        "whether the saved session state is still fresh",
        "si el estado guardado de la sesión sigue vigente",
    ),
    (
        "skills available: global, local and from plugins",
        "skills disponibles: globales, locales y de plugins",
    ),
    (
        "how long the session has been open",
        "cuánto hace que se abrió la sesión",
    ),
    (
        "whether Jev can be asked, and its last decision",
        "si se puede consultar a Jev, y su última decisión",
    ),
    (
        "the thread goal and its token budget",
        "el objetivo del hilo y su presupuesto de tokens",
    ),
    (
        "total tokens used by the thread",
        "tokens usados por el hilo en total",
    ),
    ("state of each MCP server", "estado de cada servidor MCP"),
    (
        "child threads by model and state",
        "hilos hijos por modelo y estado",
    ),
    (
        "Use as many rows as the terminal needs.",
        "Usa las filas que necesite la terminal.",
    ),
    ("Keep everything on one row.", "Deja todo en una fila."),
    (
        "Keep the project root as you move between folders.",
        "Mantiene la raíz del proyecto aunque cambies de carpeta.",
    ),
    ("Follow the current folder.", "Sigue la carpeta actual."),
    (
        "Leave out plugins that are disabled in this project.",
        "Oculta los plugins deshabilitados en este proyecto.",
    ),
    ("Show them in grey.", "Los muestra en gris."),
    // Inventory
    ("this project", "este proyecto"),
    ("all projects", "todos"),
    ("follow all", "según todos"),
    (
        "Codex is asked in the background as you work.",
        "Consulta a Codex en segundo plano mientras trabajás.",
    ),
    (
        "No background questions to Codex.",
        "No consulta a Codex en segundo plano.",
    ),
    (
        "This project follows the setting for all projects.",
        "Este proyecto sigue el ajuste de todos.",
    ),
    (
        "Asking Codex, this can take a few seconds…",
        "Consultando a Codex, puede tardar unos segundos…",
    ),
    ("Inventory updated", "Inventario actualizado"),
    // Plans and files
    ("What will change", "Qué va a cambiar"),
    ("File", "Archivo"),
    ("Adds", "Agrega"),
    ("Keeps", "Conserva"),
    ("Removes", "Quita"),
    ("Now", "Ahora"),
    (
        "every other setting in the file",
        "el resto de los ajustes del archivo",
    ),
    ("your sections and options", "tus secciones y opciones"),
    (
        "Nothing is written until you confirm",
        "No se escribe nada hasta que confirmes",
    ),
    ("Cancel", "Cancelar"),
    ("Back", "Volver"),
    ("Registered in {0}", "Registrado en {0}"),
    ("Removed from {0}", "Quitado de {0}"),
    (
        "In Codex, open /statusline and choose Telltales.",
        "En Codex, abrí /statusline y elegí Telltales.",
    ),
    (
        "Another tool owns this status line. Nothing will be changed.",
        "Esta línea es de otra herramienta. No se va a cambiar nada.",
    ),
    (
        "To replace it on purpose:",
        "Para reemplazarla a propósito:",
    ),
    (
        "Fix the file and try again. Nothing was changed.",
        "Corregí el archivo y probá de nuevo. No se cambió nada.",
    ),
    ("Registration", "Registro"),
    (
        "Configuration · the lower one wins",
        "Configuración · manda la de más abajo",
    ),
    ("built in", "incorporado"),
    ("not set", "sin definir"),
    ("cannot be read, ignored", "no se puede leer, se ignora"),
    // Keys
    ("move", "mover"),
    ("open", "abrir"),
    ("quit", "salir"),
    ("back", "volver"),
    ("Space", "Espacio"),
    ("on/off", "marcar"),
    ("project/global", "destino"),
    ("save", "guardar"),
    ("save {0}", "guardar {0}"),
    ("change", "cambiar"),
    ("choose", "elegir"),
    ("confirm", "confirmar"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_are_unique_and_keep_their_placeholders() {
        for (index, (en, es)) in SPANISH.iter().enumerate() {
            assert!(
                !SPANISH[..index].iter().any(|(other, _)| other == en),
                "{en}"
            );
            for slot in ["{0}", "{1}", "{2}"] {
                assert_eq!(en.contains(slot), es.contains(slot), "{en}");
            }
        }
        assert_eq!(Lang::Es.t("{0} of {1} on", &["3", "16"]), "3 de 16 activas");
    }

    #[test]
    fn the_choice_is_kept_beside_other_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("telltales/config.json");
        assert_eq!(load(&path), None);
        store(&path, Lang::Es).unwrap();
        assert_eq!(load(&path), Some(Lang::Es));
        fs::write(&path, r#"{"other": 1, "language": "es"}"#).unwrap();
        store(&path, Lang::En).unwrap();
        let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved, json!({"other": 1, "language": "en"}));
        fs::write(&path, "{").unwrap();
        assert!(store(&path, Lang::Es).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
    }
}
