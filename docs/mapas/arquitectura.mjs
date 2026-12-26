// Mapa de arquitectura de telltales.
//

export default {
  out: "output/mapas/arquitectura-mapa.html",
  navLabel: "Arquitectura",

  title: "Cómo telltales arma la línea",
  eyebrow: "telltales · documentación de arquitectura",
  lead: `telltales es un <b>lector del estado ajeno</b>. Claude Code lo invoca en cada turno con un
    payload JSON por stdin y recibe la línea ya armada. Lo interesante no es el render: es de
    dónde sale cada dato. Cuatro de las dieciséis secciones se responden con el payload, y las otras doce
    salen a leer archivos que escribieron otras herramientas — la config de Claude Code, los jobs de
    los plugins de delegación, el estado de sesión del handoff kit, las skills instaladas y el transcript de la
    sesión. Del otro lado, Codex CLI no ejecuta comandos externos: el paquete le ofrece un preset
    de sus ítems nativos y, en modo experimental, un proveedor MCP que dibuja las mismas barras en
    su pie. Hay <b>dos implementaciones</b>: la de Python, que es la referencia, y un ejecutable
    Rust que reúne la línea, el proveedor y la gestión. Este mapa muestra ese cableado.`,
  chips: [
    "<b>16</b> secciones",
    "<b>7</b> fuentes en disco",
    "<b>2</b> anfitriones: Claude Code y Codex",
    "<b>2</b> implementaciones: Python y Rust",
    "<b>0</b> tracebacks tolerados",
  ],
  svgLabel:
    "Diagrama de flujo: Claude Code invoca la statusline, que resuelve su configuración en capas, " +
    "recorre dieciséis renderers y lee siete fuentes distintas en disco; en paralelo, el CLI de gestión " +
    "escribe el registro que hace que Claude Code la invoque. Abajo, Codex lee su config.toml y " +
    "consulta por MCP al proveedor experimental, que reusa las barras y colores de la statusline " +
    "importándolas de telltales.py. Al lado, el ejecutable Rust atiende a los dos anfitriones y " +
    "mantiene en segundo plano un inventario de skills, servidores MCP y subagentes.",
  minWidth: 1000,

  legend: [
    { cls: "client", name: "Anfitriones", desc: "Claude Code y Codex: invocan, entregan el estado y dibujan" },
    { cls: "control", name: "Render", desc: "telltales.py, los proveedores MCP y el ejecutable Rust — dibujan" },
    { cls: "policy", name: "CLI de gestión", desc: "telltales_cli y manage.rs — configuran, nunca dibujan" },
    { cls: "data", name: "Fuentes", desc: "lo que se lee del disco" },
    { cls: "proto", name: "Resiliencia", desc: "las redes que impiden que la línea se rompa" },
  ],
  hint: "Línea punteada = protegido por, no flujo de datos",

  origin:
    "escrito a partir de <code>telltales.py</code>, <code>telltales_cli/</code> y " +
    "<code>CHANGELOG.md</code> en 0.2.0; actualizado el 2026-12-26 a 0.5.0 con " +
    "<code>rust/app/src/</code>.",
  homeTitle: "Empezá por cualquier caja",
  homeIntro: `<p>Cada componente tiene su ficha: qué es, qué rol cumple, dónde verificarlo en el
    código y qué mirar con cuidado.</p>
    <p>Si venís sin contexto, el recorrido <b>Un turno</b> cuenta la historia principal de punta a
    punta. <b>El lazo del registro</b> explica la parte menos obvia: quién hace que Claude Code
    invoque este script. <b>El pie de Codex</b> muestra el camino paralelo del otro anfitrión y <b>El ejecutable Rust</b>,
    la implementación nativa.</p>`,

  notes: [
    {
      cls: "control",
      title: "Alcance de este mapa",
      body: `Muestra el flujo de datos en tiempo de ejecución. Deliberadamente no muestra el detalle
        del formateo (barras, colores, abreviación de rutas) ni la suite de tests: son ortogonales al
        cableado y lo taparían.`,
    },
    {
      cls: "proto",
      title: "La restricción que manda sobre todo el diseño",
      body: `Esto corre en <b>cada turno</b> de Claude Code. Una statusline que tira traceback es peor
        que una statusline en blanco, así que hay dos redes independientes y un job de CI que le tira
        stdin hostil. Toda decisión rara del diseño sale de acá.`,
    },
    {
      cls: "data",
      title: "Límite conocido, documentado",
      body: `Los plugins de delegación resuelven su raíz de estado desde <code>CODEX_PLUGIN_DATA</code>
        / <code>KIMI_PLUGIN_DATA</code>, exportadas por sus hooks <code>SessionStart</code>. Un job sin
        esas variables cae en un fallback en temp que telltales no ve: la sección queda idle aunque el
        job haya terminado.`,
    },
    {
      cls: "policy",
      title: "En Python, dependencias asimétricas",
      body: `<code>telltales.py</code> depende sólo de <code>rich</code> y se puede tirar en cualquier
        carpeta. El CLI suma typer, questionary y ruamel — y el script <b>nunca</b> los importa. Es lo
        que permite instalar el paquete con <code>uv tool</code> y que la statusline igual corra bajo
        el intérprete que Claude Code tenga a mano. El proveedor MCP de Codex es un tercer punto de
        entrada, <code>python -m telltales_cli.codex_statusline</code>: vive en el paquete y toma de
        <code>telltales.py</code> las barras y los colores.`,
    },
    {
      cls: "control",
      title: "Dos implementaciones, un contrato",
      body: `El ejecutable Rust lee los mismos archivos y respeta los mismos colores que Python.
        <code>rust/compare.py</code> ejecuta los dos y compara salida, código de salida y archivos.
        El objetivo del hilo, los tokens y el inventario existen <b>sólo en Rust</b>. Para no tapar el
        dibujo, las flechas de su <code>render</code> hacia cada fuente se omiten: son las mismas que
        salen de los renderers de Python.`,
    },
  ],

  mermaid: `---
config:
  theme: base
  themeVariables:
    fontFamily: "ui-sans-serif, system-ui, -apple-system, Segoe UI, Roboto, sans-serif"
    fontSize: 15px
    lineColor: "#5b6774"
    textColor: "#f7f9f9"
    titleColor: "#9aa8b5"
    nodeTextColor: "#f7f9f9"
    clusterBkg: "transparent"
    clusterBorder: "#39404a"
    edgeLabelBackground: "#16181c"
  flowchart:
    curve: basis
    nodeSpacing: 22
    rankSpacing: 60
    padding: 10
---
flowchart LR
    CC(("Claude Code"))

    subgraph LINEA["Statusline"]
        MAIN["main()"]
        CFG["load_config()"]
        BUILD["build_line()"]
        EMIT["emit()"]
        GUARD["Redes anti traceback"]
    end

    subgraph RENDER["Renderers"]
        RPAY["prompt · model<br/>context · rate_limits"]
        RDEL["codex · kimi · kilo<br/>api · cline<br/>lumo · pi · agy · jev"]
        RHAN["handoff"]
        RSKI["skills"]
        RDUR["duration"]
    end

    subgraph FUENTES["Fuentes en disco"]
        PAYLOAD[("payload stdin")]
        YAML[("telltales.yaml<br/>4 capas")]
        SETTINGS[("settings.json")]
        JOBS[("jobs y decisiones")]
        HANDOFF[(".handoff/claude-id.md")]
        SKILLS[("skills instaladas")]
        TRANS[("transcript jsonl")]
    end

    subgraph GESTION["CLI de gestión"]
        TELL["telltales"]
        CCFG["config.py"]
        CSET["settings.py"]
        CXSET["codex_settings.py"]
    end

    subgraph CODEXH["Codex"]
        CODEX(("Codex CLI"))
        CXTOML[("config.toml")]
        CXMCP["codex_statusline<br/>proveedor MCP"]
        CXDB[("bases locales<br/>de Codex")]
    end

    subgraph RUST["Ejecutable Rust"]
        RBIN["telltales<br/>main.rs"]
        RREN["render"]
        RPROV["codex-mcp"]
        RINV["inventory"]
        RMAN["gestión y menú"]
        RCACHE[("caché de inventario")]
    end

    CC -->|payload| MAIN
    CC -->|payload| RBIN
    RBIN --> RREN
    RBIN --> RPROV
    RBIN --> RINV
    RBIN --> RMAN
    RPROV -->|árbol de UI| CODEX
    CODEX -->|snapshot| RPROV
    CXMCP -->|árbol de UI| CODEX
    MAIN --> CFG
    CFG --> YAML
    MAIN --> BUILD
    BUILD --> RPAY
    BUILD --> RDEL
    BUILD --> RHAN
    BUILD --> RSKI
    BUILD --> RDUR
    RPAY --> PAYLOAD
    RDEL --> SETTINGS
    RDEL --> JOBS
    RHAN --> HANDOFF
    RHAN --> SETTINGS
    RSKI --> SKILLS
    RDUR --> TRANS
    BUILD --> EMIT
    EMIT -->|una línea| CC
    TELL --> CCFG
    TELL --> CSET
    CCFG --> YAML
    CSET --> SETTINGS
    SETTINGS -->|registra| CC
    MAIN -.-> GUARD
    BUILD -.-> GUARD
    TELL --> CXSET
    CXSET -->|tui.status_line| CXTOML
    CXTOML -->|preset y registro MCP| CODEX
    CODEX -->|snapshot| CXMCP
    RREN -->|una línea| CC
    RPROV -->|objetivo| CXDB
    RPROV --> RCACHE
    RPROV -->|refresco| RINV
    RINV -->|app-server| CODEX
    RINV --> CXDB
    RINV --> RCACHE
    RMAN --> SETTINGS
    RMAN --> CXTOML

    classDef client fill:#241b0e,stroke:#f59e0b,color:#fde68a;
    classDef control fill:#0e1b28,stroke:#1d9bf0,color:#cfe8fb;
    classDef policy fill:#1a1430,stroke:#a78bfa,color:#ddd6fe;
    classDef proto fill:#2a1215,stroke:#ef4444,color:#fecaca;
    classDef data fill:#0f1c12,stroke:#22c55e,color:#bbf7d0;
    class CC,CODEX client;
    class MAIN,CFG,BUILD,EMIT,RPAY,RDEL,RHAN,RSKI,RDUR,CXMCP,RBIN,RREN,RPROV,RINV control;
    class TELL,CCFG,CSET,CXSET,RMAN policy;
    class PAYLOAD,YAML,SETTINGS,JOBS,HANDOFF,SKILLS,TRANS,CXTOML,CXDB,RCACHE data;
    class GUARD proto;
`,

  nodes: {
    CC: {
      layer: "client",
      kicker: "Anfitrión",
      title: "Claude Code",
      role: `Invoca la statusline <b>en cada turno</b>, como <code>python3 /ruta/telltales.py</code> o
        <code>/ruta/telltales render</code> según cuál esté registrada,
        le pasa un JSON por stdin y dibuja lo que salga por stdout. Está fuera del sistema: telltales
        no lo controla, sólo responde.`,
      status: "borde del sistema",
      warn: `Que corra en cada turno es la restricción que explica el resto del diseño: latencia baja,
        cero excepciones, y nunca escribir en el camino de render.`,
    },
    MAIN: {
      layer: "control",
      kicker: "Statusline",
      title: "main()",
      role: `Punto de entrada. Parsea el JSON de stdin, resuelve las rutas de la sesión y delega.
        Un payload que no es un objeto se trata como vacío en vez de fallar.`,
      impl: "Python, sólo stdlib + rich",
      status: "estable",
      refs: ["telltales.py:1271 main()", "telltales.py:353 session_paths()"],
      change: `En 0.2.0 <code>session_paths</code> se movió acá desde el guard por sección, porque un
        <code>workspace</code> malformado costaba la línea entera en vez de sólo los campos que lo
        necesitan.`,
    },
    CFG: {
      layer: "control",
      kicker: "Statusline",
      title: "load_config()",
      role: `Resuelve la configuración <b>en capas</b>, de menor a mayor prioridad. Cada capa pisa
        sólo las claves que declara, así que un proyecto que apaga una sección conserva las
        preferencias globales para las otras quince.`,
      impl: "merge profundo sobre DEFAULTS",
      status: "estable",
      refs: [
        "telltales.py:191 load_config()",
        "telltales.py:145 _config_candidates()",
        "telltales.py:157 _deep_merge()",
      ],
      change: `Antes de 0.2.0 ganaba el primer archivo legible y reemplazaba todo. Un proyecto que
        apagaba una sección perdía las nueve preferencias globales.`,
      warn: `Tope de 64 KB por capa: la capa del proyecto se lee de un árbol que no es confiable sólo
        por estar abierto en el editor. Una capa ausente, malformada o más grande se saltea.`,
    },
    BUILD: {
      layer: "control",
      kicker: "Statusline",
      title: "build_line()",
      role: `Recorre las dieciséis secciones en orden fijo, saltea las apagadas, y une con
        <code>" | "</code> las que devolvieron algo. Cada renderer va dentro de su propio
        <code>try</code>.`,
      impl: "bucle sobre SECTIONS",
      status: "estable",
      refs: ["telltales.py:1173 build_line()", "telltales.py:1049 SECTIONS"],
    },
    EMIT: {
      layer: "control",
      kicker: "Statusline",
      title: "emit()",
      role: "Escribe la línea armada por stdout. Es el único punto de salida del script.",
      status: "estable",
      refs: ["telltales.py:301 emit()", "telltales.py:305 emit_lines()"],
    },
    RPAY: {
      layer: "control",
      kicker: "Renderers",
      title: "Las cuatro del payload",
      role: `<code>prompt</code>, <code>model</code>, <code>context</code> y
        <code>rate_limits</code>. Se responden enteras con lo que vino por stdin: no tocan el disco y
        no pueden quedar desactualizadas.`,
      status: "estable",
      refs: [
        "telltales.py:374 render_prompt()",
        "telltales.py:392 render_model()",
        "telltales.py:413 render_context()",
        "telltales.py:449 render_rate_limits()",
      ],
    },
    RDEL: {
      layer: "control",
      kicker: "Renderers",
      title: "codex · kimi · kilo · api · cline · lumo · pi · agy · jev",
      role: `Las secciones de los plugins de la flota. Miran dos cosas distintas: si el plugin está
        habilitado para este proyecto, y qué dejó en este workspace. Para codex, kimi, kilo, api, cline, lumo, pi y agy es el
        estado del último job; si el plugin no está habilitado, la sección no se dibuja (o se dibuja gris con <code>disabled: grey</code>); para jev, si su credencial está en el entorno y si la última decisión
        tiene el desenlace registrado. El color es todo el vocabulario — el tipo de job (rescue,
        review) se omite a propósito.`,
      impl: "reimplementa resolveStateDir de los plugins",
      status: "estable, con un límite conocido",
      refs: [
        "telltales.py:656 render_codex() / :660 render_kimi() / :664 render_kilo() / :668 render_api() / :672 render_cline() / :676 render_lumo() / :680 render_pi() / :684 render_agy()",
        "telltales.py:786 render_jev()",
        "telltales.py:553 state_dir_name()",
        "telltales.py:617 latest_job_status()",
        "telltales.py:755 jev_decision_state()",
      ],
      doc: ["integrations/delegation-plugins.md", "Integraciones · Plugins de delegación"],
      warn: `Como en toda la flota, el slug del directorio de estado sale del path <b>tal como llega</b>
        y solo el hash del canónico. Canonicalizar las dos mitades buscaría bajo el nombre del destino
        mientras el plugin escribe bajo el del symlink.`,
    },
    RHAN: {
      layer: "control",
      kicker: "Renderers",
      title: "handoff",
      role: `Informa la frescura del estado de <em>esta</em> sesión,
        <code>.handoff/claude-&lt;session_id&gt;.md</code>. Cruza la marca declarada en el cuerpo
        (nunca el mtime), el umbral de <code>.claude/handoff.json</code> y si los hooks del kit
        están efectivamente registrados en la cadena de <code>settings.json</code>.`,
      status: "estable",
      refs: [
        "telltales.py:950 render_handoff()",
        "telltales.py:905 handoff_state()",
        "telltales.py:876 handoff_state_path()",
        "telltales.py:851 _handoff_hooks_registered()",
      ],
    },
    RSKI: {
      layer: "control",
      kicker: "Renderers",
      title: "skills",
      role: `Cuenta las skills realmente cargadas en esta sesión, no las instaladas.
        <code>~/.claude/plugins/cache/</code> retiene todas las versiones instaladas alguna vez y no
        todo plugin instalado está habilitado: sólo cuenta el <code>installPath</code> de la versión
        activa de un plugin habilitado.`,
      status: "estable",
      refs: [
        "telltales.py:991 render_skills()",
        "telltales.py:959 plugin_skill_dirs()",
        "telltales.py:984 count_skills()",
      ],
    },
    RDUR: {
      layer: "control",
      kicker: "Renderers",
      title: "duration",
      role: `Cuánto lleva abierta la sesión. Sale del primer timestamp del transcript, no de un
        reloj propio: telltales no guarda estado entre invocaciones.`,
      status: "estable",
      refs: ["telltales.py:1031 render_duration()", "telltales.py:1014 session_start()"],
    },
    PAYLOAD: {
      layer: "data",
      kicker: "Fuente",
      title: "El payload de stdin",
      role: `JSON que entrega Claude Code: cwd, modelo, ventana de contexto, límites de uso, rutas
        del workspace y del transcript. Es la única fuente que llega empujada; el resto se sale a
        buscar.`,
      status: "contrato externo, puede cambiar",
      refs: ["examples/payloads/full.json", "examples/payloads/minimal.json"],
      warn: `Es entrada no confiable. El job <code>never-tracebacks</code> de CI le tira vacío,
        <code>not json</code>, <code>[]</code>, <code>null</code>, JSON truncado y un
        <code>workspace</code> que no es objeto: todo tiene que salir con exit 0 y sin stack trace.`,
    },
    YAML: {
      layer: "data",
      kicker: "Fuente",
      title: "telltales.yaml · 4 capas",
      role: `La configuración propia, de menor a mayor prioridad: el archivo hermano del script,
        <code>~/.claude/telltales.yaml</code>, <code>&lt;proyecto&gt;/.claude/telltales.yaml</code> y
        <code>$TELLTALES_CONFIG</code>. Un booleano por sección y las opciones <code>layout</code>,
        <code>path</code> y <code>disabled</code>.`,
      impl: "YAML; sin pyyaml quedan los defaults",
      status: "estable",
      refs: ["telltales.yaml", "telltales.py:46 DEFAULTS"],
      change: `La capa del proyecto llegó en 0.2.0. Keya contra <code>project_dir</code>, igual que
        toda sección con alcance de proyecto: bajar a un subdirectorio no cambia qué archivo aplica.`,
    },
    SETTINGS: {
      layer: "data",
      kicker: "Fuente",
      title: "settings.json de Claude Code",
      role: `La cadena de settings del anfitrión. telltales la lee para dos cosas: qué plugins están
        habilitados y si los hooks del handoff están registrados. Y es donde el CLI escribe el
        registro de la statusline — por eso este nodo cierra el lazo con el anfitrión.`,
      impl: "merge por capas, igual forma que la config propia",
      status: "estable",
      refs: ["telltales.py:475 SETTINGS_CHAIN", "telltales.py:496 enabled_plugins()"],
    },
    JOBS: {
      layer: "data",
      kicker: "Fuente",
      title: "Jobs y decisiones",
      role: `Lo que dejan los plugins en su directorio de datos, por workspace: codex, kimi, kilo, api, cline, lumo, pi y agy un
        <code>state.json</code> con sus jobs, del que telltales toma el más reciente; jev un
        <code>decisions.jsonl</code> append-only, que se lee desde el final hasta la última decisión.`,
      status: "escrito por otro proyecto",
      refs: [
        "telltales.py:597 DELEGATION_PLUGINS",
        "telltales.py:609 _job_sort_key()",
        "telltales.py:698 JEV_LOG_NAME",
      ],
      warn: `Si el hook <code>SessionStart</code> del plugin no exportó su variable de entorno, el job
        aterriza en un fallback en temp que telltales no puede ver y la sección queda idle.`,
    },
    HANDOFF: {
      layer: "data",
      kicker: "Fuente",
      title: ".handoff/claude-{id}.md",
      role: `El estado de sesión que mantiene el handoff kit, uno por sesión desde su v0.33.0.
        telltales sólo mira su frescura; no lo escribe. Ni el estado de otra sesión ni
        <code>.handoff/legacy.md</code> cuentan.`,
      status: "escrito por otro proyecto",
      refs: [".handoff/", ".claude/handoff.json"],
      warn: `Está en <code>.gitignore</code>: es material de trabajo, no del proyecto. La statusline
        tolera que no exista.`,
    },
    SKILLS: {
      layer: "data",
      kicker: "Fuente",
      title: "Skills instaladas",
      role: `<code>~/.claude/plugins/installed_plugins.json</code> más los directorios
        <code>skills/</code> de cada plugin activo. Se cuenta un <code>SKILL.md</code> por skill.`,
      status: "escrito por Claude Code",
      refs: ["telltales.py:959 plugin_skill_dirs()"],
    },
    TRANS: {
      layer: "data",
      kicker: "Fuente",
      title: "Transcript de la sesión",
      role: `El <code>.jsonl</code> de la conversación. Sólo se lee su primer registro, para saber
        cuándo arrancó la sesión.`,
      status: "escrito por Claude Code",
      refs: ["telltales.py:1014 session_start()"],
    },
    TELL: {
      layer: "policy",
      kicker: "CLI de gestión",
      title: "El comando telltales",
      role: `La otra mitad del paquete. <code>status</code> (que nombra <b>qué capa decidió</b> cada
        sección), <code>enable</code>/<code>disable</code>, <code>config</code>,
        <code>install</code>/<code>uninstall</code>, y un menú interactivo sin subcomando.
        <code>--plain</code> saca color e interactividad para agentes.`,
      impl: "Typer + Rich + questionary",
      status: "estable desde 0.2.0",
      refs: ["telltales_cli/cli.py", "telltales_cli/interactive.py"],
      change: `<b>Breaking en 0.2.0.</b> El entry point <code>telltales</code> pasó a ser este CLI, no
        la statusline. Claude Code invoca el script por ruta, que es lo que el README siempre
        documentó.`,
      warn: `El menú interactivo a propósito <b>no</b> escribe <code>settings.json</code>: imprime el
        comando y nada más. No es un descuido.`,
    },
    CCFG: {
      layer: "policy",
      kicker: "CLI de gestión",
      title: "config.py",
      role: `Lee las mismas cuatro capas que la statusline, pero además informa <b>la procedencia</b>:
        qué capa decidió cada sección. Es la única pregunta que la línea renderizada no puede
        responder.`,
      impl: "ruamel.yaml en modo round-trip",
      status: "estable",
      refs: ["telltales_cli/config.py:104 provenance()", "telltales_cli/config.py:149 set_section()"],
      warn: `ruamel y no PyYAML: cada sección del archivo lleva un comentario que la documenta, y un
        ciclo <code>safe_load</code>/<code>dump</code> los borra todos.`,
    },
    CSET: {
      layer: "policy",
      kicker: "CLI de gestión",
      title: "settings.py",
      role: `Lo único que el CLI escribe fuera de su propia config. Toca la clave
        <code>statusLine</code> y nada más, escribe atómico (temp, <code>fsync</code>,
        <code>os.replace</code>), preserva el modo del archivo y es idempotente.`,
      status: "estable",
      refs: ["telltales_cli/settings.py:103 write_atomic()", "telltales_cli/settings.py:138 plan_install()"],
      warn: `Se niega a pisar un <code>statusLine</code> ajeno sin <code>--force</code>, y
        <code>uninstall</code> deja en paz uno que no es nuestro. Ambos son dry-run salvo
        <code>--write</code>.`,
    },
    CODEX: {
      layer: "client",
      kicker: "Anfitrión",
      title: "Codex CLI",
      role: `El segundo anfitrión. A diferencia de Claude Code, <b>no ejecuta un comando externo</b>
        para su pie: lee de <code>tui.status_line</code> una lista de ítems que dibuja él mismo. Desde
        0.172.0 ofrece además, como experimento, un pie custom servido por un servidor MCP.`,
      status: "borde del sistema",
      doc: ["integrations/codex-native.md", "Integraciones · Codex"],
      warn: `El pie custom exige activar <b>Custom status line</b> en <code>/experimental</code>,
        reiniciar la TUI y elegir <b>Telltales</b> en <code>/statusline</code>. Son decisiones del
        usuario: telltales no las toma por él.`,
    },
    CXTOML: {
      layer: "data",
      kicker: "Fuente",
      title: "config.toml de Codex",
      role: `<code>~/.codex/config.toml</code>, o el <code>.codex/config.toml</code> de un proyecto
        confiable. Guarda el preset nativo en <code>tui.status_line</code>, el registro del servidor
        MCP y el proveedor elegido en <code>tui.status_line_provider</code>.`,
      status: "escrito por Codex y por el usuario",
      refs: ["telltales_cli/codex_settings.py:25 PROJECT_CONFIG_REL"],
      warn: `El CLI de Python sólo escribe <code>tui.status_line</code>. El de Rust también registra
        el servidor con <code>install --backend codex-mcp --write</code>. Elegir el proveedor queda
        siempre en manos del usuario.`,
    },
    CXSET: {
      layer: "policy",
      kicker: "CLI de gestión",
      title: "codex_settings.py",
      role: `El backend <code>codex-native</code> de <code>install</code>, <code>uninstall</code> y
        <code>status</code>. Escribe el preset de ítems nativos más parecido a la línea de Claude:
        host, directorio, modelo y razonamiento, contexto y las dos ventanas de cuota.`,
      impl: "tomlkit en modo round-trip",
      status: "estable desde 0.4.0",
      refs: [
        "telltales_cli/codex_settings.py:33 NATIVE_ITEMS",
        "telltales_cli/codex_settings.py:44 MANAGED_PRESETS",
        "telltales_cli/codex_settings.py:93 plan_install()",
        "telltales_cli/codex_settings.py:130 write_atomic()",
        "telltales_cli/cli.py:39 _backend()",
      ],
      doc: ["integrations/codex-native.md", "Integraciones · Codex"],
      warn: `Mismas reglas que <code>settings.py</code>: nada sin <code>--write</code>, una lista
        ajena no se pisa sin <code>--force</code> y nunca se borra. <code>MANAGED_PRESETS</code>
        reconoce los presets propios de versiones anteriores para poder actualizarlos.`,
    },
    CXMCP: {
      layer: "control",
      kicker: "Render · experimental",
      title: "codex_statusline",
      role: `Servidor MCP por stdio que Codex consulta una vez por segundo. Cada
        <code>resources/read</code> trae el snapshot del chat en su <code>_meta</code> y la respuesta
        es un árbol de UI en JSON: usuario, host y ruta, modelo y esfuerzo, barras de contexto y de
        las ventanas de 5 h y 7 días, frescura del HANDOFF y edad del hilo.`,
      impl: "Python stdlib, JSON-RPC línea por línea",
      status: "experimental; el proveedor Rust agrega objetivo, tokens e inventario",
      refs: [
        "telltales_cli/codex_statusline.py:209 render()",
        "telltales_cli/codex_statusline.py:251 _respond()",
        "telltales_cli/codex_statusline.py:317 main()",
        "telltales.py:247 bar_glyphs()",
        "tests/test_codex_statusline.py",
      ],
      doc: ["integrations/codex-native.md", "Integraciones · Codex"],
      change: `Llegó en 0.5.0. Los glifos de barra se movieron a
        <code>bar_glyphs()</code> para que las dos líneas dibujen exactamente la misma barra.`,
      warn: `Renderiza sólo el snapshot de la petición en curso: no guarda estado entre lecturas, así
        que cambiar de chat no mezcla datos. Un error o un timeout detiene el sondeo de Codex hasta
        que el usuario vuelva a elegir el proveedor.`,
    },
    CXDB: {
      layer: "data",
      kicker: "Fuente",
      title: "Bases locales de Codex",
      role: `SQLite bajo <code>$CODEX_HOME</code>. De <code>goals_1.sqlite</code> salen el estado y
        los contadores del objetivo del hilo; de <code>state_5.sqlite</code> y
        <code>thread_history_1.sqlite</code>, los subagentes directos y su último turno.`,
      status: "escrito por Codex, esquema no contractual",
      refs: [
        "rust/app/src/provider/goal.rs:13 section()",
        "rust/app/src/storage.rs:24 read_codex_db()",
      ],
      doc: ["integrations/codex-native.md", "Integraciones · Codex"],
      warn: `Los esquemas pueden cambiar. Si no son compatibles, el objetivo se omite y los subagentes
        se consultan por el app-server. Nunca se lee el texto del objetivo ni los mensajes.`,
    },
    RBIN: {
      layer: "control",
      kicker: "Ejecutable Rust",
      title: "telltales · main.rs",
      role: `Un solo archivo sin Python. Según el primer argumento reparte entre
        <code>render</code>, <code>codex-mcp</code>, <code>inventory</code> y la gestión.`,
      impl: "Rust 1.97 o posterior, SQLite incluida",
      status: "en uso desde 0.5.0; cierre formal del port pendiente",
      refs: ["rust/app/src/main.rs:52 native()", "rust/compare.py"],
      doc: ["../rust/README.md", "Rust · verificación y límites"],
      warn: `Comparte el nombre de comando con el CLI de Python: gana el que aparezca primero en
        <code>PATH</code>.`,
    },
    RREN: {
      layer: "control",
      kicker: "Ejecutable Rust",
      title: "render",
      role: `La statusline de Claude Code en Rust. Lee el payload de stdin y las mismas fuentes que
        los renderers de Python, y devuelve las mismas secciones y colores.`,
      status: "comparado con Python en CI",
      refs: ["rust/app/src/claude.rs:525 render()", "rust/app/src/claude/rig.rs"],
    },
    RPROV: {
      layer: "control",
      kicker: "Ejecutable Rust · experimental",
      title: "codex-mcp",
      role: `El proveedor MCP nativo. Además de lo que muestra el de Python, dibuja el objetivo del
        hilo, los tokens acumulados (apagados por defecto) y el inventario. Con
        <code>layout: auto</code> empieza por <code>usuario@host:ruta</code> y el modelo.`,
      impl: "JSON-RPC por stdio",
      status: "experimental",
      refs: [
        "rust/app/src/provider.rs:541 run()",
        "rust/app/src/provider/layout.rs:14 render()",
        "rust/app/src/provider/reload.rs",
      ],
      doc: ["integrations/codex-native.md", "Integraciones · Codex"],
      change: `En Linux detecta el reemplazo atómico del ejecutable en la misma ruta y se recarga sin
        cortar la conexión con Codex.`,
      warn: `Dibuja siempre desde la caché: nunca espera al app-server.`,
    },
    RINV: {
      layer: "control",
      kicker: "Ejecutable Rust",
      title: "inventory",
      role: `Reúne las skills habilitadas, los servidores MCP y los subagentes. Se puede pedir a mano
        o dejar que lo refresque un proceso de fondo cuando Codex consulta el pie.`,
      impl: "app-server efímero por stdio y lecturas SQLite",
      status: "refresco automático apagado por defecto",
      refs: [
        "rust/app/src/inventory.rs:94 run()",
        "rust/app/src/inventory/auto.rs:121 schedule()",
        "rust/app/src/inventory/delegations.rs",
      ],
      doc: ["integrations/codex-native.md", "Integraciones · Codex"],
      warn: `La consulta puede arrancar los servidores MCP configurados. El ajuste global sólo vale en
        proyectos marcados como confiables.`,
    },
    RCACHE: {
      layer: "data",
      kicker: "Fuente",
      title: "Caché de inventario",
      role: `Conteos, nombres de servidores y estados, sin mensajes. Vive en
        <code>$CODEX_HOME/telltales-inventory-auto/</code> o, si el proyecto se activó por su cuenta,
        en <code>.codex/telltales-inventory.json</code>.`,
      status: "la única fuente que escribe telltales; vence a los 5 minutos",
      refs: ["rust/app/src/inventory.rs:23 FRESH_SECS", "rust/app/src/inventory.rs:363 cached()"],
    },
    RMAN: {
      layer: "policy",
      kicker: "Ejecutable Rust",
      title: "Gestión y menú",
      role: `Los comandos del CLI de Python en versión nativa, más el backend
        <code>codex-mcp</code>: registra el proveedor y configura sus secciones.`,
      status: "comparado con Python en CI",
      refs: [
        "rust/app/src/manage.rs:109 run()",
        "rust/app/src/storage.rs:417 registration()",
        "rust/app/src/menu.rs",
      ],
      warn: `Mismas reglas: sin <code>--write</code> sólo muestra el plan, y una entrada ajena no se
        pisa sin <code>--force</code>.`,
    },
    GUARD: {
      layer: "proto",
      kicker: "Resiliencia",
      title: "Las dos redes",
      role: `Dos <code>try</code> independientes con responsabilidades distintas. El de
        <code>render_sections</code> aísla cada sección: una que falle cuesta su propio texto, no la línea.
        El de <code>main</code> es la red externa: pase lo que pase, exit 0 y sin stack trace.`,
      status: "verificado en CI",
      refs: ["telltales.py:1154 guard por sección", "telltales.py:1288 red externa"],
      doc: ["../.github/workflows/ci.yml", "CI · el job never-tracebacks"],
      change: `En 0.2.0 se descubrió que los errores de parseo de YAML no son <code>ValueError</code>,
        así que se escapaban del guard por archivo y sólo los agarraba la red externa — que blanqueaba
        la línea entera en vez de saltear una capa.`,
      warn: `Tragar todo tiene su precio: un bug real en una sección se ve como una sección ausente,
        sin ningún aviso. Es un intercambio deliberado.`,
    },
  },

  flows: {
    turno: {
      label: "Un turno",
      desc: "La historia principal, de punta a punta: del payload a la línea dibujada.",
      steps: [
        {
          edge: ["CC", "MAIN"],
          text: "Claude Code invoca el script y le entrega el payload JSON por stdin.",
        },
        { edge: ["MAIN", "CFG"], text: "Antes de nada, hay que saber qué secciones están prendidas." },
        {
          edge: ["CFG", "YAML"],
          text: "Se leen las cuatro capas y se mezclan: cada una pisa sólo lo que declara.",
        },
        { edge: ["MAIN", "BUILD"], text: "Con la config resuelta, arranca el recorrido de secciones." },
        { edge: ["BUILD", "RPAY"], text: "Las cuatro baratas primero: se responden con el payload." },
        { edge: ["RPAY", "PAYLOAD"], text: "Sin tocar el disco. Nada acá puede quedar desactualizado." },
        { edge: ["BUILD", "EMIT"], text: "Las secciones que devolvieron algo se unen con separadores." },
        { edge: ["EMIT", "CC"], text: "Una sola línea por stdout. El proceso termina y no deja estado." },
      ],
    },
    registro: {
      label: "El lazo del registro",
      desc: "Quién hace que Claude Code invoque este script. Es la parte menos obvia del diseño.",
      steps: [
        { edge: ["TELL", "CSET"], text: "La persona corre `telltales install --write`." },
        {
          edge: ["CSET", "SETTINGS"],
          text: "Se escribe sólo la clave statusLine, atómico, sin tocar el resto del documento.",
        },
        {
          edge: ["SETTINGS", "CC"],
          text: "Claude Code lee ese settings.json al arrancar y ya sabe qué comando correr.",
        },
        {
          edge: ["CC", "MAIN"],
          text: "Desde el turno siguiente, invoca la statusline. El lazo queda cerrado.",
        },
      ],
    },
    delegacion: {
      label: "Un job de delegación",
      desc: "Cómo se resuelve el estado de codex, kimi, kilo, api, cline, lumo, pi y agy, y dónde está el límite conocido.",
      steps: [
        { edge: ["BUILD", "RDEL"], text: "Le toca el turno a las secciones de delegación." },
        {
          edge: ["RDEL", "SETTINGS"],
          text: "Primero: ¿está el plugin habilitado para este proyecto? Si no, la sección se oculta, o sale gris con disabled: grey.",
        },
        {
          edge: ["RDEL", "JOBS"],
          text: "Después se busca el job más reciente del workspace y se muestra sólo su estado. Si el hook del plugin no exportó su variable de entorno, este directorio no existe y la sección queda idle.",
        },
      ],
    },
    codex: {
      label: "El pie de Codex",
      desc: "El otro anfitrión: un preset nativo estable y un proveedor MCP experimental.",
      steps: [
        {
          edge: ["TELL", "CXSET"],
          text: "`telltales install --backend codex-native --write` elige el backend de Codex.",
        },
        {
          edge: ["CXSET", "CXTOML"],
          text: "Se escribe sólo tui.status_line, atómico y sin tocar comentarios ni ajustes ajenos.",
        },
        {
          edge: ["CXTOML", "CODEX"],
          text: "Codex lee el preset y dibuja sus propios ítems. Si está registrado el servidor MCP y eligió Telltales en /statusline, usa el proveedor.",
        },
        {
          edge: ["CODEX", "CXMCP"],
          text: "Cada segundo, Codex pide el recurso del pie y adjunta el snapshot del chat actual.",
        },
        {
          edge: ["CXMCP", "CODEX"],
          text: "Devuelve un árbol de UI en JSON, con las barras de bar_glyphs() y los umbrales de level_color() importados de telltales.py. Codex lo dibuja y lo ajusta al ancho disponible.",
        },
      ],
    },
    rust: {
      label: "El ejecutable Rust",
      desc: "La implementación nativa: un archivo para los dos anfitriones.",
      steps: [
        { edge: ["RBIN", "RMAN"], text: "La persona corre `telltales install` con el backend que quiera." },
        { edge: ["RMAN", "SETTINGS"], text: "Para Claude Code registra `telltales render` en settings.json." },
        { edge: ["RMAN", "CXTOML"], text: "Para Codex registra el servidor MCP en config.toml." },
        { edge: ["CC", "RBIN"], text: "En cada turno, Claude Code ejecuta el binario con el payload." },
        { edge: ["RREN", "CC"], text: "render devuelve la línea y el proceso termina." },
        { edge: ["CODEX", "RPROV"], text: "Codex, en cambio, mantiene vivo el proveedor y le manda el snapshot del hilo." },
        { edge: ["RPROV", "CXDB"], text: "El objetivo del hilo sale de la base local: sólo estado y contadores." },
        { edge: ["RPROV", "RCACHE"], text: "Skills, servidores y subagentes salen de la caché, sin esperar." },
        { edge: ["RPROV", "RINV"], text: "Si a alguna sección le toca refrescarse y el modo automático está activado, lanza un proceso de fondo." },
        { edge: ["RINV", "CODEX"], text: "Ese proceso consulta un app-server efímero." },
        { edge: ["RINV", "RCACHE"], text: "Guarda el resultado para la próxima lectura del pie." },
        { edge: ["RPROV", "CODEX"], text: "El proveedor devuelve el árbol de UI y Codex lo dibuja." },
      ],
    },
    resiliencia: {
      label: "Cuando algo falla",
      desc: "Las dos redes, y por qué son dos y no una.",
      steps: [
        {
          edge: ["CC", "MAIN"],
          text: "Llega un payload hostil: vacío, truncado, o con un workspace que no es objeto.",
        },
        {
          edge: ["MAIN", "GUARD"],
          text: "La red externa garantiza exit 0 y cero stack traces, pase lo que pase.",
        },
        {
          edge: ["BUILD", "GUARD"],
          text: "El guard por sección es más fino: aísla cada renderer, así una sección rota cuesta su propio texto y no las otras quince.",
        },
      ],
    },
  },
};
