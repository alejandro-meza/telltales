// Architecture map of telltales.
//
// The HTML in docs/output/mapas is generated from this file with a tool that is
// not distributed here. Open an issue to have it regenerated.

export default {
  out: "output/mapas/arquitectura-mapa.html",
  lang: "en",
  navLabel: "Architecture",

  title: "How telltales builds the line",
  eyebrow: "telltales · architecture documentation",
  lead: `telltales is a <b>reader of other tools' state</b>. Claude Code invokes it on every turn with a
    JSON payload on stdin and gets the finished line back. The interesting part is not the rendering: it is
    where each piece of data comes from. Four of the sixteen sections are answered from the payload, and the other twelve
    go and read files written by other tools — Claude Code's config, the delegation plugins'
    jobs, the handoff kit's session state, the installed skills and the session
    transcript. On the other side, Codex CLI does not run external commands: the package offers it a preset
    of its native items and, experimentally, an MCP provider that draws the same bars in
    its footer. There are <b>two implementations</b>: the Python one, which is the reference, and a Rust
    executable that combines the line, the provider and the management commands. This map shows that wiring.`,
  chips: [
    "<b>16</b> sections",
    "<b>7</b> sources on disk",
    "<b>2</b> hosts: Claude Code and Codex",
    "<b>2</b> implementations: Python and Rust",
    "<b>0</b> tracebacks tolerated",
  ],
  svgLabel:
    "Flowchart: Claude Code invokes the statusline, which resolves its layered configuration, " +
    "walks sixteen renderers and reads seven different sources on disk; in parallel, the management CLI " +
    "writes the registration that makes Claude Code invoke it. Below, Codex reads its config.toml and " +
    "queries the experimental provider over MCP, which reuses the statusline's bars and colours " +
    "by importing them from telltales.py. Beside it, the Rust executable serves both hosts and " +
    "maintains a background inventory of skills, MCP servers and subagents.",
  minWidth: 1000,

  legend: [
    { cls: "client", name: "Hosts", desc: "Claude Code and Codex: they invoke, supply the state and draw" },
    { cls: "control", name: "Render", desc: "telltales.py, the MCP providers and the Rust executable — they draw" },
    { cls: "policy", name: "Management CLI", desc: "telltales_cli and manage.rs — they configure, never draw" },
    { cls: "data", name: "Sources", desc: "what is read from disk" },
    { cls: "proto", name: "Resilience", desc: "the safety nets that keep the line from breaking" },
  ],
  hint: "Dotted line = protected by, not data flow",

  origin:
    "written from <code>telltales.py</code>, <code>telltales_cli/</code> and " +
    "<code>CHANGELOG.md</code> at 0.2.0; updated on 2026-12-26 to 0.5.0 with " +
    "<code>rust/app/src/</code>.",
  homeTitle: "Start with any box",
  homeIntro: `<p>Each component has its own card: what it is, what role it plays, where to verify it in the
    code and what to watch out for.</p>
    <p>If you are new to the project, the <b>One turn</b> flow tells the main story from end to
    end. <b>The registration loop</b> explains the least obvious part: what makes Claude Code
    invoke this script. <b>The Codex footer</b> shows the other host's parallel path, and <b>The Rust executable</b>
    the native implementation.</p>`,

  notes: [
    {
      cls: "control",
      title: "Scope of this map",
      body: `It shows the data flow at run time. It deliberately leaves out the details
        of formatting (bars, colours, path abbreviation) and the test suite: they are orthogonal to the
        wiring and would obscure it.`,
    },
    {
      cls: "proto",
      title: "The constraint that rules the whole design",
      body: `This runs on <b>every turn</b> of Claude Code. A statusline that tracebacks is worse
        than a blank one, so there are two independent safety nets and a CI job that throws
        hostile stdin at it. Every odd decision in the design comes from here.`,
    },
    {
      cls: "data",
      title: "Known limit, documented",
      body: `The delegation plugins resolve their state root from <code>CODEX_PLUGIN_DATA</code>
        / <code>KIMI_PLUGIN_DATA</code>, exported by their <code>SessionStart</code> hooks. A job without
        those variables lands in a temp-directory fallback that telltales cannot see: the section stays idle even though the
        job finished.`,
    },
    {
      cls: "policy",
      title: "In Python, asymmetric dependencies",
      body: `<code>telltales.py</code> depends only on <code>rich</code> and can be dropped into any
        folder. The CLI adds typer, prompt_toolkit and ruamel — and the script <b>never</b> imports them. That is
        what lets you install the package with <code>uv tool</code> and still have the statusline run under
        whatever interpreter Claude Code has at hand. The Codex MCP provider is a third entry
        point, <code>python -m telltales_cli.codex_statusline</code>: it lives in the package and takes
        its bars and colours from <code>telltales.py</code>.`,
    },
    {
      cls: "control",
      title: "Two implementations, one contract",
      body: `The Rust executable reads the same files and follows the same colours as Python.
        <code>rust/compare.py</code> runs both and compares output, exit code and files.
        The thread goal, the tokens and the inventory exist <b>only in Rust</b>. To keep the
        drawing readable, the arrows from its <code>render</code> to each source are omitted: they are the same ones
        that leave the Python renderers.`,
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
        BUILD["build_lines()"]
        EMIT["emit_lines()"]
        GUARD["Traceback guards"]
    end

    subgraph RENDER["Renderers"]
        RPAY["prompt · model<br/>context · rate_limits"]
        RDEL["codex · kimi · kilo<br/>api · cline<br/>lumo · pi · agy · jev"]
        RHAN["handoff"]
        RSKI["skills"]
        RDUR["duration"]
    end

    subgraph FUENTES["Sources on disk"]
        PAYLOAD[("stdin payload")]
        YAML[("telltales.yaml<br/>4 layers")]
        SETTINGS[("settings.json")]
        JOBS[("jobs, decisions")]
        HANDOFF[(".handoff/claude-id.md")]
        SKILLS[("installed skills")]
        TRANS[("transcript jsonl")]
    end

    subgraph GESTION["Management CLI"]
        TELL["tell"]
        CCFG["config.py"]
        CSET["settings.py"]
        CXSET["codex_settings.py"]
    end

    subgraph CODEXH["Codex"]
        CODEX(("Codex CLI"))
        CXTOML[("config.toml")]
        CXMCP["codex_statusline<br/>MCP provider"]
        CXDB[("Codex local<br/>databases")]
    end

    subgraph RUST["Rust executable"]
        RBIN["telltales<br/>main.rs"]
        RREN["render"]
        RPROV["codex-mcp"]
        RINV["inventory"]
        RMAN["manage, menu"]
        RCACHE[("inventory cache")]
    end

    CC -->|payload| MAIN
    CC -->|payload| RBIN
    RBIN --> RREN
    RBIN --> RPROV
    RBIN --> RINV
    RBIN --> RMAN
    RPROV -->|UI tree| CODEX
    CODEX -->|snapshot| RPROV
    CXMCP -->|UI tree| CODEX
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
    EMIT -->|the line| CC
    TELL --> CCFG
    TELL --> CSET
    CCFG --> YAML
    CSET --> SETTINGS
    SETTINGS -->|registers| CC
    MAIN -.-> GUARD
    BUILD -.-> GUARD
    TELL --> CXSET
    CXSET -->|tui.status_line| CXTOML
    CXTOML -->|preset, MCP entry| CODEX
    CODEX -->|snapshot| CXMCP
    RREN -->|the line| CC
    RPROV -->|goal| CXDB
    RPROV --> RCACHE
    RPROV -->|refresh| RINV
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
      kicker: "Host",
      title: "Claude Code",
      role: `Invokes the statusline <b>on every turn</b>, as <code>python3 /path/to/telltales.py</code> or
        <code>/path/to/telltales render</code> depending on which one is registered,
        passes it JSON on stdin and draws whatever comes out on stdout. It is outside the system: telltales
        does not control it, only responds.`,
      status: "system boundary",
      warn: `Running on every turn is the constraint that explains the rest of the design: low latency,
        zero exceptions, and never writing on the render path.`,
    },
    MAIN: {
      layer: "control",
      kicker: "Statusline",
      title: "main()",
      role: `Entry point. Parses the JSON from stdin, resolves the session paths and delegates.
        A payload that is not an object is treated as empty instead of failing.`,
      impl: "Python, only stdlib + rich",
      status: "stable",
      refs: ["telltales.py:1365 main()", "telltales.py:410 session_paths()"],
      change: `In 0.2.0 <code>session_paths</code> moved here from the per-section guard, because a
        malformed <code>workspace</code> cost the whole line instead of only the fields that
        need it.`,
    },
    CFG: {
      layer: "control",
      kicker: "Statusline",
      title: "load_config()",
      role: `Resolves the configuration <b>in layers</b>, from lowest to highest priority. Each layer overrides
        only the keys it declares, so a project that turns one section off keeps the
        global preferences for the other fifteen.`,
      impl: "deep merge over DEFAULTS",
      status: "stable",
      refs: [
        "telltales.py:248 load_config()",
        "telltales.py:206 _config_candidates()",
        "telltales.py:218 _deep_merge()",
      ],
      change: `Before 0.2.0 the first readable file won and replaced everything. A project that
        turned one section off lost all nine global preferences.`,
      warn: `64 KB cap per layer: the project layer is read from a tree that is not trustworthy just
        because it is open in the editor. A layer that is missing, malformed or larger is skipped.`,
    },
    BUILD: {
      layer: "control",
      kicker: "Statusline",
      title: "build_lines()",
      role: `Asks <code>render_sections()</code> for the sixteen sections in a fixed order, minus the
        ones turned off or with nothing to say, joins them with <code>" | "</code> and splits them into
        rows when the terminal is too narrow. Each renderer runs inside its own <code>try</code>.`,
      impl: "loop over SECTIONS",
      status: "stable",
      refs: ["telltales.py:1349 build_lines()", "telltales.py:1239 render_sections()", "telltales.py:1143 SECTIONS"],
    },
    EMIT: {
      layer: "control",
      kicker: "Statusline",
      title: "emit_lines()",
      role: "Writes the finished line to stdout, in one row or several.",
      status: "stable",
      refs: ["telltales.py:362 emit_lines()"],
    },
    RPAY: {
      layer: "control",
      kicker: "Renderers",
      title: "The four from the payload",
      role: `<code>prompt</code>, <code>model</code>, <code>context</code> and
        <code>rate_limits</code>. They are answered entirely from what came in on stdin: they do not touch the disk and
        cannot go stale.`,
      status: "stable",
      refs: [
        "telltales.py:431 render_prompt()",
        "telltales.py:449 render_model()",
        "telltales.py:470 render_context()",
        "telltales.py:506 render_rate_limits()",
      ],
    },
    RDEL: {
      layer: "control",
      kicker: "Renderers",
      title: "codex · kimi · kilo · api · cline · lumo · pi · agy · jev",
      role: `The sections for the plugin fleet. They look at two different things: whether the plugin is
        enabled for this project, and what it left in this workspace. For codex, kimi, kilo, api, cline, lumo, pi and agy that is the
        state of the last job; if the plugin is not installed, the section is not drawn, and if it is installed but not enabled, it is hidden or drawn grey with <code>disabled: grey</code>; for jev, whether its credential is in the environment and whether the last decision
        has its outcome recorded. The colour is the entire vocabulary — the job type (rescue,
        review) is omitted on purpose.`,
      impl: "reimplements the plugins' resolveStateDir",
      status: "stable, with one known limit",
      refs: [
        "telltales.py:742 render_codex() / :746 render_kimi() / :750 render_kilo() / :754 render_api() / :758 render_cline() / :762 render_lumo() / :766 render_pi() / :770 render_agy()",
        "telltales.py:872 render_jev()",
        "telltales.py:637 state_dir_name()",
        "telltales.py:701 latest_job_status()",
        "telltales.py:841 jev_decision_state()",
      ],
      doc: ["integrations/delegation-plugins.md", "Integrations · Delegation plugins"],
      warn: `As in most of the fleet (<code>pi</code> is the exception), the state directory's slug comes from the path <b>exactly as received</b>
        and only the hash from the canonical one. Canonicalizing both halves would look under the target's name
        while the plugin writes under the symlink's.`,
    },
    RHAN: {
      layer: "control",
      kicker: "Renderers",
      title: "handoff",
      role: `Reports how fresh <em>this</em> session's state is,
        <code>.handoff/claude-&lt;session_id&gt;.md</code>. It combines the mark declared in the body
        (never the mtime), the threshold in <code>.claude/handoff.json</code> and whether the kit's hooks
        are actually registered in the <code>settings.json</code> chain. Without the kit there is no section.`,
      status: "stable",
      refs: [
        "telltales.py:1034 render_handoff()",
        "telltales.py:990 handoff_state()",
        "telltales.py:964 handoff_state_path()",
        "telltales.py:943 _handoff_hooks_registered()",
      ],
    },
    RSKI: {
      layer: "control",
      kicker: "Renderers",
      title: "skills",
      role: `Counts the skills on disk that this session can use: global, local and from enabled plugins.
        <code>~/.claude/plugins/cache/</code> keeps every version ever installed, and not
        every installed plugin is enabled: only the <code>installPath</code> of the active version
        of an enabled plugin counts.`,
      status: "stable",
      refs: [
        "telltales.py:1085 render_skills()",
        "telltales.py:1059 plugin_skill_dirs()",
        "telltales.py:1078 count_skills()",
      ],
    },
    RDUR: {
      layer: "control",
      kicker: "Renderers",
      title: "duration",
      role: `How long the session has been open. It comes from the first timestamp in the transcript, not from a
        clock of its own: telltales keeps no state between invocations.`,
      status: "stable",
      refs: ["telltales.py:1125 render_duration()", "telltales.py:1108 session_start()"],
    },
    PAYLOAD: {
      layer: "data",
      kicker: "Source",
      title: "The stdin payload",
      role: `JSON supplied by Claude Code: cwd, model, context window, rate limits, workspace
        and transcript paths. It is the only source that is pushed in; telltales has to go and
        fetch the rest.`,
      status: "external contract, may change",
      refs: ["examples/payloads/full.json", "examples/payloads/minimal.json"],
      warn: `It is untrusted input. The <code>never-tracebacks</code> CI job throws at it empty input,
        <code>not json</code>, <code>[]</code>, <code>null</code>, truncated JSON and a
        <code>workspace</code> that is not an object: everything has to finish with exit 0 and no stack trace.`,
    },
    YAML: {
      layer: "data",
      kicker: "Source",
      title: "telltales.yaml · 4 layers",
      role: `Its own configuration, from lowest to highest priority: the file next to the script,
        <code>~/.claude/telltales.yaml</code>, <code>&lt;project&gt;/.claude/telltales.yaml</code> and
        <code>$TELLTALES_CONFIG</code>. One boolean per section and the options <code>layout</code>,
        <code>path</code> and <code>disabled</code>.`,
      impl: "YAML; without pyyaml the defaults apply",
      status: "stable",
      refs: ["telltales.yaml", "telltales.py:48 DEFAULTS"],
      change: `The project layer arrived in 0.2.0. It keys off <code>project_dir</code>, like
        every project-scoped section: descending into a subdirectory does not change which file applies.`,
    },
    SETTINGS: {
      layer: "data",
      kicker: "Source",
      title: "Claude Code's settings.json",
      role: `The host's settings chain. telltales reads it for two things: which plugins are
        enabled and whether the handoff hooks are registered. It is also where the CLI writes the
        statusline registration — which is why this node closes the loop with the host.`,
      impl: "layered merge, same shape as its own config",
      status: "stable",
      refs: ["telltales.py:532 SETTINGS_CHAIN", "telltales.py:553 enabled_plugins()"],
    },
    JOBS: {
      layer: "data",
      kicker: "Source",
      title: "Jobs and decisions",
      role: `What the plugins leave in their data directory, per workspace: for codex, kimi, kilo, api, cline, lumo, pi and agy, a
        <code>state.json</code> with their jobs, from which telltales takes the most recent; for jev, an
        append-only <code>decisions.jsonl</code>, read backwards from the end to the last decision.`,
      status: "written by another project",
      refs: [
        "telltales.py:681 DELEGATION_PLUGINS",
        "telltales.py:693 _job_sort_key()",
        "telltales.py:784 JEV_LOG_NAME",
      ],
      warn: `If the plugin's <code>SessionStart</code> hook did not export its environment variable, the job
        lands in a temp-directory fallback that telltales cannot see and the section stays idle.`,
    },
    HANDOFF: {
      layer: "data",
      kicker: "Source",
      title: ".handoff/claude-{id}.md",
      role: `The session state maintained by the handoff kit, one per session since its v0.33.0.
        telltales only checks its freshness; it does not write it. Neither another session's state nor
        <code>.handoff/legacy.md</code> counts.`,
      status: "written by another project",
      refs: [".handoff/", ".claude/handoff.json"],
      warn: `It is in <code>.gitignore</code>: it is working material, not part of the project. The statusline
        tolerates its absence.`,
    },
    SKILLS: {
      layer: "data",
      kicker: "Source",
      title: "Installed skills",
      role: `<code>~/.claude/plugins/installed_plugins.json</code> plus the
        <code>skills/</code> directories of each active plugin. One <code>SKILL.md</code> is counted per skill.`,
      status: "written by Claude Code",
      refs: ["telltales.py:1059 plugin_skill_dirs()"],
    },
    TRANS: {
      layer: "data",
      kicker: "Source",
      title: "Session transcript",
      role: `The conversation's <code>.jsonl</code>. It is read only up to the first entry with a
        timestamp, to find out when the session started.`,
      status: "written by Claude Code",
      refs: ["telltales.py:1108 session_start()"],
    },
    TELL: {
      layer: "policy",
      kicker: "Management CLI",
      title: "The tell command",
      role: `The other half of the package. <code>status</code> (which names <b>which layer decided</b> each
        section), <code>enable</code>/<code>disable</code>, <code>config</code>,
        <code>install</code>/<code>uninstall</code>, and an interactive menu when run with no subcommand.
        <code>--plain</code> drops colour and interactivity for agents.`,
      impl: "Typer + Rich + prompt_toolkit",
      status: "stable since 0.2.0",
      refs: ["telltales_cli/cli.py", "telltales_cli/menu/state.py", "telltales_cli/interactive.py"],
      change: `<b>Breaking in 0.2.0.</b> The <code>telltales</code> entry point became this CLI, not
        the statusline. Claude Code invokes the script by path, which is what the README always
        documented.`,
      warn: `The full-screen menu writes <code>settings.json</code> only after showing the plan and
        asking. It never replaces a foreign entry: it shows the <code>--force</code> command instead. The
        numbered one only prints the command.`,
    },
    CCFG: {
      layer: "policy",
      kicker: "Management CLI",
      title: "config.py",
      role: `Reads the same four layers as the statusline, but also reports <b>provenance</b>:
        which layer decided each section. It is the one question the rendered line cannot
        answer.`,
      impl: "ruamel.yaml in round-trip mode",
      status: "stable",
      refs: ["telltales_cli/config.py:126 provenance()", "telltales_cli/config.py:237 set_section()"],
      warn: `ruamel and not PyYAML: every section in the file carries a comment documenting it, and a
        <code>safe_load</code>/<code>dump</code> cycle deletes them all.`,
    },
    CSET: {
      layer: "policy",
      kicker: "Management CLI",
      title: "settings.py",
      role: `The only thing the CLI writes outside its own config. It touches the
        <code>statusLine</code> key and nothing else, writes atomically (temp, <code>fsync</code>,
        <code>os.replace</code>), preserves the file's mode and is idempotent.`,
      status: "stable",
      refs: ["telltales_cli/settings.py:135 write_atomic()", "telltales_cli/settings.py:173 plan_install()"],
      warn: `It refuses to overwrite a foreign <code>statusLine</code> without <code>--force</code>, and
        <code>uninstall</code> leaves one that is not ours alone. Both are dry runs unless given
        <code>--write</code>.`,
    },
    CODEX: {
      layer: "client",
      kicker: "Host",
      title: "Codex CLI",
      role: `The second host. Unlike Claude Code, it <b>does not run an external command</b>
        for its footer: it reads from <code>tui.status_line</code> a list of items that it draws itself. Since
        0.172.0 it also offers, as an experiment, a custom footer served by an MCP server.`,
      status: "system boundary",
      doc: ["integrations/codex-native.md", "Integrations · Codex"],
      warn: `The custom footer requires turning on <b>Custom status line</b> in <code>/experimental</code>,
        restarting the TUI and choosing <b>Telltales</b> in <code>/statusline</code>. Those are the user's
        decisions: telltales does not make them on their behalf.`,
    },
    CXTOML: {
      layer: "data",
      kicker: "Source",
      title: "Codex's config.toml",
      role: `<code>~/.codex/config.toml</code>, or the <code>.codex/config.toml</code> of a trusted
        project. It holds the native preset in <code>tui.status_line</code>, the MCP server
        registration and the chosen provider in <code>tui.status_line_provider</code>.`,
      status: "written by Codex and by the user",
      refs: ["telltales_cli/codex_settings.py:24 PROJECT_CONFIG_REL"],
      warn: `The Python CLI only writes <code>tui.status_line</code>. The Rust one also registers
        the server with <code>install --backend codex-mcp --write</code>. Choosing the provider is
        always left to the user.`,
    },
    CXSET: {
      layer: "policy",
      kicker: "Management CLI",
      title: "codex_settings.py",
      role: `The <code>codex-native</code> backend of <code>install</code>, <code>uninstall</code> and
        <code>status</code>. It writes the preset of native items closest to the Claude line:
        host, directory, model and reasoning, context and the two quota windows.`,
      impl: "tomlkit in round-trip mode",
      status: "stable since 0.4.0",
      refs: [
        "telltales_cli/codex_settings.py:32 NATIVE_ITEMS",
        "telltales_cli/codex_settings.py:43 MANAGED_PRESETS",
        "telltales_cli/codex_settings.py:94 plan_install()",
        "telltales_cli/codex_settings.py:131 write_atomic()",
        "telltales_cli/cli.py:39 _backend()",
      ],
      doc: ["integrations/codex-native.md", "Integrations · Codex"],
      warn: `Same rules as <code>settings.py</code>: nothing without <code>--write</code>, a foreign
        list is not overwritten without <code>--force</code> and is never removed. <code>MANAGED_PRESETS</code>
        lists the presets recognised as ours; today it holds only the current one.`,
    },
    CXMCP: {
      layer: "control",
      kicker: "Render · experimental",
      title: "codex_statusline",
      role: `MCP server over stdio that Codex queries once per second. Each
        <code>resources/read</code> carries the chat snapshot in its <code>_meta</code>, and the response
        is a UI tree in JSON: user, host and path, model and effort, bars for context and for
        the 5-hour and 7-day windows, HANDOFF freshness and thread age.`,
      impl: "Python stdlib, line-by-line JSON-RPC",
      status: "experimental; the Rust provider adds goal, tokens and inventory",
      refs: [
        "telltales_cli/codex_statusline.py:219 render()",
        "telltales_cli/codex_statusline.py:261 _respond()",
        "telltales_cli/codex_statusline.py:327 main()",
        "telltales.py:304 bar_glyphs()",
        "tests/test_codex_statusline.py",
      ],
      doc: ["integrations/codex-native.md", "Integrations · Codex"],
      change: `Arrived in 0.5.0. The bar glyphs moved to
        <code>bar_glyphs()</code> so that both lines draw exactly the same bar.`,
      warn: `It renders only the snapshot in the current request: it keeps no state between reads, so
        switching chats does not mix data. An error or a timeout stops Codex's polling until
        the user chooses the provider again.`,
    },
    CXDB: {
      layer: "data",
      kicker: "Source",
      title: "Codex local databases",
      role: `SQLite under <code>$CODEX_HOME</code>. <code>goals_1.sqlite</code> supplies the status and
        counters of the thread goal; <code>state_5.sqlite</code> and
        <code>thread_history_1.sqlite</code>, the direct subagents and their latest turn.`,
      status: "written by Codex, schema not a contract",
      refs: [
        "rust/app/src/provider/goal.rs:13 section()",
        "rust/app/src/storage.rs:27 read_codex_db()",
      ],
      doc: ["integrations/codex-native.md", "Integrations · Codex"],
      warn: `The schemas can change. If they are not compatible, the goal is omitted and the subagents
        are queried through the app-server. The goal text and the messages are never read.`,
    },
    RBIN: {
      layer: "control",
      kicker: "Rust executable",
      title: "telltales · main.rs",
      role: `A single file with no Python. Based on the first argument it dispatches to
        <code>render</code>, <code>codex-mcp</code>, <code>inventory</code> or the management commands.`,
      impl: "Rust 1.97 or newer, SQLite bundled",
      status: "in use since 0.5.0; formal close of the port pending",
      refs: ["rust/app/src/main.rs:52 native()", "rust/compare.py"],
      doc: ["../rust/README.md", "Rust · verification and limitations"],
      warn: `It shares its command name with the Python CLI: whichever comes first on
        <code>PATH</code> wins.`,
    },
    RREN: {
      layer: "control",
      kicker: "Rust executable",
      title: "render",
      role: `The Claude Code statusline in Rust. It reads the payload from stdin and the same sources as
        the Python renderers, and returns the same sections and colours.`,
      status: "compared with Python in CI",
      refs: ["rust/app/src/claude.rs:603 render()", "rust/app/src/claude/rig.rs"],
    },
    RPROV: {
      layer: "control",
      kicker: "Rust executable · experimental",
      title: "codex-mcp",
      role: `The native MCP provider. Besides what the Python one shows, it draws the thread
        goal, the cumulative tokens (off by default) and the inventory. With
        <code>layout: auto</code> it starts with <code>user@host:path</code> and the model.`,
      impl: "JSON-RPC over stdio",
      status: "experimental",
      refs: [
        "rust/app/src/provider.rs:545 run()",
        "rust/app/src/provider/layout.rs:14 render()",
        "rust/app/src/provider/reload.rs",
      ],
      doc: ["integrations/codex-native.md", "Integrations · Codex"],
      change: `On Linux it detects an atomic replacement of the executable at the same path and reloads without
        dropping the connection to Codex.`,
      warn: `It always draws from the cache: it never waits for the app-server.`,
    },
    RINV: {
      layer: "control",
      kicker: "Rust executable",
      title: "inventory",
      role: `Gathers the enabled skills, the MCP servers and the subagents. You can request it by hand
        or let a background process refresh it when Codex reads the footer.`,
      impl: "ephemeral app-server over stdio and SQLite reads",
      status: "automatic refresh off by default",
      refs: [
        "rust/app/src/inventory.rs:95 run()",
        "rust/app/src/inventory/auto.rs:121 schedule()",
        "rust/app/src/inventory/delegations.rs",
      ],
      doc: ["integrations/codex-native.md", "Integrations · Codex"],
      warn: `The query can start the configured MCP servers. The global setting only applies in
        projects marked as trusted.`,
    },
    RCACHE: {
      layer: "data",
      kicker: "Source",
      title: "Inventory cache",
      role: `Counts, server names and statuses, with no messages. It lives in
        <code>$CODEX_HOME/telltales-inventory-auto/</code> or, if the project was enabled on its own,
        in <code>.codex/telltales-inventory.json</code>.`,
      status: "written by telltales itself; expires after 5 minutes",
      refs: ["rust/app/src/inventory.rs:24 FRESH_SECS", "rust/app/src/inventory.rs:411 cached()"],
    },
    RMAN: {
      layer: "policy",
      kicker: "Rust executable",
      title: "Management and menu",
      role: `The Python CLI's commands in a native version, plus the
        <code>codex-mcp</code> backend: it registers the provider and configures its sections.`,
      status: "compared with Python in CI",
      refs: [
        "rust/app/src/manage.rs:117 run()",
        "rust/app/src/storage.rs:589 registration()",
        "rust/app/src/menu.rs",
        "rust/app/src/menu/state.rs",
      ],
      warn: `Same rules: without <code>--write</code> it only shows the plan, and a foreign entry is not
        overwritten without <code>--force</code>.`,
    },
    GUARD: {
      layer: "proto",
      kicker: "Resilience",
      title: "The two safety nets",
      role: `Two independent <code>try</code> blocks with different responsibilities. The one in
        <code>render_sections</code> isolates each section: one that fails costs its own text, not the line.
        The one in <code>main</code> is the outer net: whatever happens, exit 0 and no stack trace.`,
      status: "verified in CI",
      refs: ["telltales.py:1248 per-section guard", "telltales.py:1382 outer net"],
      doc: ["../.github/workflows/ci.yml", "CI · the never-tracebacks job"],
      change: `In 0.2.0 it turned out that YAML parse errors are not <code>ValueError</code>,
        so they escaped the per-file guard and only the outer net caught them — which blanked
        the whole line instead of skipping one layer.`,
      warn: `Swallowing everything has a price: a real bug in a section looks like a missing section,
        with no warning at all. It is a deliberate trade-off.`,
    },
  },

  flows: {
    turno: {
      label: "One turn",
      desc: "The main story, end to end: from the payload to the drawn line.",
      steps: [
        {
          edge: ["CC", "MAIN"],
          text: "Claude Code invokes the script and hands it the JSON payload on stdin.",
        },
        { edge: ["MAIN", "CFG"], text: "First of all, it needs to know which sections are on." },
        {
          edge: ["CFG", "YAML"],
          text: "The four layers are read and merged: each one overrides only what it declares.",
        },
        { edge: ["MAIN", "BUILD"], text: "With the config resolved, the walk through the sections begins." },
        { edge: ["BUILD", "RPAY"], text: "The four cheap ones first: they are answered from the payload." },
        { edge: ["RPAY", "PAYLOAD"], text: "Without touching the disk. Nothing here can go stale." },
        { edge: ["BUILD", "EMIT"], text: "The sections that returned something are joined with separators." },
        { edge: ["EMIT", "CC"], text: "A single line on stdout. The process ends and leaves no state behind." },
      ],
    },
    registro: {
      label: "The registration loop",
      desc: "What makes Claude Code invoke this script. It is the least obvious part of the design.",
      steps: [
        { edge: ["TELL", "CSET"], text: "The user runs `tell install --write`." },
        {
          edge: ["CSET", "SETTINGS"],
          text: "Only the statusLine key is written, atomically, without touching the rest of the document.",
        },
        {
          edge: ["SETTINGS", "CC"],
          text: "Claude Code reads that settings.json at startup and now knows which command to run.",
        },
        {
          edge: ["CC", "MAIN"],
          text: "From the next turn on, it invokes the statusline. The loop is closed.",
        },
      ],
    },
    delegacion: {
      label: "A delegation job",
      desc: "How the state of codex, kimi, kilo, api, cline, lumo, pi and agy is resolved, and where the known limit is.",
      steps: [
        { edge: ["BUILD", "RDEL"], text: "It is the delegation sections' turn." },
        {
          edge: ["RDEL", "SETTINGS"],
          text: "First: is the plugin installed, and enabled for this project? If it is not installed there is no section. If it is only disabled, the section is hidden, or comes out grey with disabled: grey.",
        },
        {
          edge: ["RDEL", "JOBS"],
          text: "Then it looks for the workspace's most recent job and shows only its status. If the plugin's hook did not export its environment variable, this directory does not exist and the section stays idle.",
        },
      ],
    },
    codex: {
      label: "The Codex footer",
      desc: "The other host: a stable native preset and an experimental MCP provider.",
      steps: [
        {
          edge: ["TELL", "CXSET"],
          text: "`tell install --backend codex-native --write` selects the Codex backend.",
        },
        {
          edge: ["CXSET", "CXTOML"],
          text: "Only tui.status_line is written, atomically and without touching comments or anyone else's settings.",
        },
        {
          edge: ["CXTOML", "CODEX"],
          text: "Codex reads the preset and draws its own items. If the MCP server is registered and the user chose Telltales in /statusline, it uses the provider.",
        },
        {
          edge: ["CODEX", "CXMCP"],
          text: "Every second, Codex requests the footer resource and attaches the current chat's snapshot.",
        },
        {
          edge: ["CXMCP", "CODEX"],
          text: "It returns a UI tree in JSON, with the bars from bar_glyphs() and the thresholds from level_color() imported from telltales.py. Codex draws it and fits it to the available width.",
        },
      ],
    },
    rust: {
      label: "The Rust executable",
      desc: "The native implementation: one file for both hosts.",
      steps: [
        { edge: ["RBIN", "RMAN"], text: "The user runs `tell install` with the backend of their choice." },
        { edge: ["RMAN", "SETTINGS"], text: "For Claude Code it registers `telltales render` in settings.json." },
        { edge: ["RMAN", "CXTOML"], text: "For Codex it registers the MCP server in config.toml." },
        { edge: ["CC", "RBIN"], text: "On every turn, Claude Code runs the binary with the payload." },
        { edge: ["RREN", "CC"], text: "render returns the line and the process ends." },
        { edge: ["CODEX", "RPROV"], text: "Codex, by contrast, keeps the provider alive and sends it the thread snapshot." },
        { edge: ["RPROV", "CXDB"], text: "The thread goal comes from the local database: only status and counters." },
        { edge: ["RPROV", "RCACHE"], text: "Skills, servers and subagents come from the cache, without waiting." },
        { edge: ["RPROV", "RINV"], text: "If a section is due for a refresh and automatic mode is on, it launches a background process." },
        { edge: ["RINV", "CODEX"], text: "That process queries an ephemeral app-server." },
        { edge: ["RINV", "RCACHE"], text: "It saves the result for the next footer read." },
        { edge: ["RPROV", "CODEX"], text: "The provider returns the UI tree and Codex draws it." },
      ],
    },
    resiliencia: {
      label: "When something fails",
      desc: "The two safety nets, and why there are two and not one.",
      steps: [
        {
          edge: ["CC", "MAIN"],
          text: "A hostile payload arrives: empty, truncated, or with a workspace that is not an object.",
        },
        {
          edge: ["MAIN", "GUARD"],
          text: "The outer net guarantees exit 0 and zero stack traces, whatever happens.",
        },
        {
          edge: ["BUILD", "GUARD"],
          text: "The per-section guard is finer: it isolates each renderer, so a broken section costs its own text and not the other fifteen.",
        },
      ],
    },
  },
};
