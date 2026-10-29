// Mapa de arquitectura de telltales.
//

export default {
  out: "output/mapas/arquitectura-mapa.html",
  navLabel: "Arquitectura",

  title: "Cómo telltales arma la línea",
  eyebrow: "telltales · documentación de arquitectura",
  lead: `telltales es un <b>lector del estado ajeno</b>. Claude Code lo invoca en cada turno con un
    payload JSON por stdin; el script responde una sola línea. Lo interesante no es el render: es de
    dónde sale cada dato. Cuatro de las nueve secciones se responden con el payload, y las otras cinco
    salen a leer archivos que escribieron otras herramientas — la config de Claude Code, los jobs de
    los plugins de delegación, el estado de sesión del handoff kit, las skills instaladas y el transcript de la
    sesión. Este mapa muestra ese cableado.`,
  chips: [
    "<b>9</b> secciones",
    "<b>7</b> fuentes en disco",
    "<b>2</b> binarios, un solo paquete",
    "<b>0</b> tracebacks tolerados",
  ],
  svgLabel:
    "Diagrama de flujo: Claude Code invoca la statusline, que resuelve su configuración en capas, " +
    "recorre nueve renderers y lee siete fuentes distintas en disco; en paralelo, el CLI de gestión " +
    "escribe el registro que hace que Claude Code la invoque.",
  minWidth: 900,

  legend: [
    { cls: "client", name: "Anfitrión", desc: "Claude Code: invoca, entrega el payload y dibuja" },
    { cls: "control", name: "Statusline", desc: "telltales.py — el camino de render" },
    { cls: "policy", name: "CLI de gestión", desc: "telltales_cli — configura, nunca dibuja" },
    { cls: "data", name: "Fuentes", desc: "lo que se lee del disco, escrito por otros" },
    { cls: "proto", name: "Resiliencia", desc: "las redes que impiden que la línea se rompa" },
  ],
  hint: "Línea punteada = protegido por, no flujo de datos",

  origin:
    "escrito a partir de <code>telltales.py</code>, <code>telltales_cli/</code> y " +
    "<code>CHANGELOG.md</code> en 0.2.0.",
  homeTitle: "Empezá por cualquier caja",
  homeIntro: `<p>Cada componente tiene su ficha: qué es, qué rol cumple, dónde verificarlo en el
    código y qué mirar con cuidado.</p>
    <p>Si venís sin contexto, el recorrido <b>Un turno</b> cuenta la historia principal de punta a
    punta. <b>El lazo del registro</b> explica la parte menos obvia: quién hace que Claude Code
    invoque este script.</p>`,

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
      title: "Dos binarios, dependencias asimétricas",
      body: `<code>telltales.py</code> depende sólo de <code>rich</code> y se puede tirar en cualquier
        carpeta. El CLI suma typer, questionary y ruamel — y el script <b>nunca</b> los importa. Es lo
        que permite instalar el paquete con <code>uv tool</code> y que la statusline igual corra bajo
        el intérprete que Claude Code tenga a mano.`,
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
        RDEL["codex · kimi · kilo · api · jev"]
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
    end

    CC -->|payload| MAIN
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

    classDef client fill:#241b0e,stroke:#f59e0b,color:#fde68a;
    classDef control fill:#0e1b28,stroke:#1d9bf0,color:#cfe8fb;
    classDef policy fill:#1a1430,stroke:#a78bfa,color:#ddd6fe;
    classDef proto fill:#2a1215,stroke:#ef4444,color:#fecaca;
    classDef data fill:#0f1c12,stroke:#22c55e,color:#bbf7d0;
    class CC client;
    class MAIN,CFG,BUILD,EMIT,RPAY,RDEL,RHAN,RSKI,RDUR control;
    class TELL,CCFG,CSET policy;
    class PAYLOAD,YAML,SETTINGS,JOBS,HANDOFF,SKILLS,TRANS data;
    class GUARD proto;
`,

  nodes: {
    CC: {
      layer: "client",
      kicker: "Anfitrión",
      title: "Claude Code",
      role: `Invoca la statusline <b>en cada turno</b> como <code>python3 /ruta/telltales.py</code>,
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
      refs: ["telltales.py:1164 main()", "telltales.py:318 session_paths()"],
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
        preferencias globales para las otras ocho.`,
      impl: "merge profundo sobre DEFAULTS",
      status: "estable",
      refs: [
        "telltales.py:162 load_config()",
        "telltales.py:116 _config_candidates()",
        "telltales.py:128 _deep_merge()",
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
      role: `Recorre las nueve secciones en orden fijo, saltea las apagadas, y une con
        <code>" | "</code> las que devolvieron algo. Cada renderer va dentro de su propio
        <code>try</code>.`,
      impl: "bucle sobre SECTIONS",
      status: "estable",
      refs: ["telltales.py:1066 build_line()", "telltales.py:963 SECTIONS"],
    },
    EMIT: {
      layer: "control",
      kicker: "Statusline",
      title: "emit()",
      role: "Escribe la línea armada por stdout. Es el único punto de salida del script.",
      status: "estable",
      refs: ["telltales.py:163"],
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
        "telltales.py:339 render_prompt()",
        "telltales.py:357 render_model()",
        "telltales.py:378 render_context()",
        "telltales.py:414 render_rate_limits()",
      ],
    },
    RDEL: {
      layer: "control",
      kicker: "Renderers",
      title: "codex · kimi · kilo · api · jev",
      role: `Las secciones de los plugins de la flota. Miran dos cosas distintas: si el plugin está
        habilitado para este proyecto, y qué dejó en este workspace. Para codex, kimi, kilo y api es el
        estado del último job; para jev, si su credencial está en el entorno y si la última decisión
        tiene el desenlace registrado. El color es todo el vocabulario — el tipo de job (rescue,
        review) se omite a propósito.`,
      impl: "reimplementa resolveStateDir de los plugins",
      status: "estable, con un límite conocido",
      refs: [
        "telltales.py:602 render_codex() / :606 render_kimi() / :610 render_kilo() / :614 render_api()",
        "telltales.py:716 render_jev()",
        "telltales.py:518 state_dir_name()",
        "telltales.py:570 latest_job_status()",
        "telltales.py:685 jev_decision_state()",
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
        "telltales.py:864 render_handoff()",
        "telltales.py:822 handoff_state()",
        "telltales.py:798 handoff_state_path()",
        "telltales.py:771 _handoff_hooks_registered()",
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
        "telltales.py:905 render_skills()",
        "telltales.py:873 plugin_skill_dirs()",
        "telltales.py:898 count_skills()",
      ],
    },
    RDUR: {
      layer: "control",
      kicker: "Renderers",
      title: "duration",
      role: `Cuánto lleva abierta la sesión. Sale del primer timestamp del transcript, no de un
        reloj propio: telltales no guarda estado entre invocaciones.`,
      status: "estable",
      refs: ["telltales.py:945 render_duration()", "telltales.py:928 session_start()"],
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
        <code>$TELLTALES_CONFIG</code>. Nueve booleanos.`,
      impl: "YAML; sin pyyaml quedan los defaults",
      status: "estable",
      refs: ["telltales.yaml", "telltales.py:44 DEFAULTS"],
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
      refs: ["telltales.py:440 SETTINGS_CHAIN", "telltales.py:461 enabled_plugins()"],
    },
    JOBS: {
      layer: "data",
      kicker: "Fuente",
      title: "Jobs y decisiones",
      role: `Lo que dejan los plugins en su directorio de datos, por workspace: codex, kimi, kilo y api un
        <code>state.json</code> con sus jobs, del que telltales toma el más reciente; jev un
        <code>decisions.jsonl</code> append-only, que se lee desde el final hasta la última decisión.`,
      status: "escrito por otro proyecto",
      refs: [
        "telltales.py:554 DELEGATION_PLUGINS",
        "telltales.py:562 _job_sort_key()",
        "telltales.py:628 JEV_LOG_NAME",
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
      refs: ["telltales.py:873 plugin_skill_dirs()"],
    },
    TRANS: {
      layer: "data",
      kicker: "Fuente",
      title: "Transcript de la sesión",
      role: `El <code>.jsonl</code> de la conversación. Sólo se lee su primer registro, para saber
        cuándo arrancó la sesión.`,
      status: "escrito por Claude Code",
      refs: ["telltales.py:928 session_start()"],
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
      refs: ["telltales_cli/config.py:96 provenance()", "telltales_cli/config.py:122 set_section()"],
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
      refs: ["telltales_cli/settings.py:78 write_atomic()", "telltales_cli/settings.py:102 plan_install()"],
      warn: `Se niega a pisar un <code>statusLine</code> ajeno sin <code>--force</code>, y
        <code>uninstall</code> deja en paz uno que no es nuestro. Ambos son dry-run salvo
        <code>--write</code>.`,
    },
    GUARD: {
      layer: "proto",
      kicker: "Resiliencia",
      title: "Las dos redes",
      role: `Dos <code>try</code> independientes con responsabilidades distintas. El de
        <code>render_sections</code> aísla cada sección: una que falle cuesta su propio texto, no la línea.
        El de <code>main</code> es la red externa: pase lo que pase, exit 0 y sin stack trace.`,
      status: "verificado en CI",
      refs: ["telltales.py:1044 guard por sección", "telltales.py:1178 red externa"],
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
      desc: "Cómo se resuelve el estado de codex, kimi, kilo y api, y dónde está el límite conocido.",
      steps: [
        { edge: ["BUILD", "RDEL"], text: "Le toca el turno a las secciones de delegación." },
        {
          edge: ["RDEL", "SETTINGS"],
          text: "Primero: ¿está el plugin habilitado para este proyecto? Si no, se dibuja apagado.",
        },
        {
          edge: ["RDEL", "JOBS"],
          text: "Después se busca el job más reciente del workspace y se muestra sólo su estado. Si el hook del plugin no exportó su variable de entorno, este directorio no existe y la sección queda idle.",
        },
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
          text: "El guard por sección es más fino: aísla cada renderer, así una sección rota cuesta su propio texto y no las otras ocho.",
        },
      ],
    },
  },
};
