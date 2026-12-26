<div align="center">

# telltales

**Una statusline para Claude Code y Codex CLI.**

Plugins de delegación, frescura del handoff y qué skills aportan los plugins habilitados.
El estado vive en el color, no en el ancho.

[English](README.md) · [Contrato de colores](docs/colors.md) · [Notas de diseño](docs/design.md) · [Backend Codex](docs/integrations/codex-native.md)

[Compilar el ejecutable Rust](#binario-rust-desde-el-repositorio) · [Configurar el proveedor MCP de Codex](docs/integrations/codex-native.md#rust-provider)

</div>

---

<p align="center">
  <img src="docs/img/menu.png" width="800" alt="El menú de tell: una vista previa a color de la línea y, debajo, las opciones para instalarla, personalizarla y configurarla">
</p>

El menú, `tell`, con la vista previa de la línea. En Claude Code se ve así:

```
dev@laptop:~/work/api | Opus 5 | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1% | codex | kimi | handoff | skills:G0 L2 +6 | ⏱ 8m
```

## Por qué otra más

Hay unas 70 statuslines para Claude Code. Todas responden la misma pregunta:
**¿cómo va esta sesión?** — tokens, costo, rate limits, rama de git, modelo,
duración.

`telltales` responde otra: **¿está bien armado el andamiaje de este proyecto?**

- ¿Están habilitados *acá* los plugins de delegación, y qué hizo su último job?
- ¿El kit de persistencia de contexto está emplazado, registrado y todavía
  fresco — o está por entregarle a esta sesión un estado viejo?
- ¿Cuántas skills hay disponibles acá, sin contar plugins deshabilitados ni
  versiones viejas del cache de plugins?

Nada de eso viene en el JSON de la sesión. Se infiere de la cadena de settings,
de los directorios de datos de los plugins y del árbol del proyecto — de la misma
forma en que los resuelve el propio Claude Code.

## Qué es un *tell-tale*

> *Un indicador de mal funcionamiento o de operación de un sistema, señalado
> mediante una luz, símbolo o leyenda binaria (encendido/apagado).* — FMVSS 101

Es el diseño en una oración. Las secciones `codex`, `kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`, `agy`, `jev` y `handoff` imprimen
**solo su nombre**. Sin íconos, sin tipo de job, sin contadores. Todo el estado
es el color, siguiendo la convención del tablero: rojo es pará, ámbar es
atendelo, gris es que el sistema no está instalado.

El ancho de terminal es el recurso más escaso de la línea. Un tell-tale cuesta
seis caracteres y transporta seis estados.

## Instalación

### Paquete de Python

Es la forma más rápida de empezar. El paquete todavía no está en PyPI, así que
esto lo instala desde GitHub. Incluye la statusline de Claude Code, el preset
nativo de Codex y el comando `tell`.

```bash
uv tool install git+https://github.com/alejandro-meza/telltales
tell install --write     # registra la statusline en Claude Code
tell install --backend codex-native --write  # configura Codex CLI
```

`tell install` escribe por vos la entrada `statusLine` en
`~/.claude/settings.json`, apuntando al `telltales.py` que vino en el wheel y al Python que lo
instaló, que ya tiene `rich` y `pyyaml`. Sin `--write` imprime el plan y no toca nada. Pasale `--project-path <dir>`
para registrarla en un proyecto en lugar de globalmente, o `--force` para
reemplazar una `statusLine` que es de otra herramienta.

El backend de Codex escribe un preset nativo en `~/.codex/config.toml`:

```toml
[tui]
status_line = ["hostname", "current-dir", "model-with-reasoning", "context-used", "five-hour-limit", "weekly-limit"]
```

El backend `codex-native` configura los ítems incorporados del pie de Codex.
Agregá `--project-path /ruta/al/proyecto` para escribir `.codex/config.toml`
dentro de ese proyecto confiable. Una lista nativa existente queda intacta salvo
que pases `--force`.
El contrato completo de implementación está en
[docs/integrations/codex-native.md](docs/integrations/codex-native.md).

Desde una copia local, usá `uv tool install .` o `pipx install .`.
`pip install .` también funciona, pero PEP 668 hace que falle contra el
Python del sistema. `uv tool` y `pipx` le dan a la herramienta un entorno
propio y esquivan el problema.

### Binario Rust desde el repositorio

Es la opción completa. Suma el pie de Codex con barras, objetivos y actividad
de los agentes, y el inventario de skills y servidores MCP.

Con Rust 1.97 o posterior, compilá un solo ejecutable para Claude Code,
Codex y el menú de gestión. Podés probarlo junto a la versión de Python
sin cambiar la configuración de ninguno de los dos arneses.

```bash
cargo build --release --locked --manifest-path rust/app/Cargo.toml
T=./rust/app/target/release/telltales
"$T" render < examples/payloads/full.json
"$T" install --backend codex-mcp
"$T" inventory --json
```

Para llamar al ejecutable como `tell`, copialo a un lugar permanente y
enlazalo desde un directorio del PATH:

```bash
mkdir -p ~/.local/share/telltales/bin ~/.local/bin
install -m 0755 "$T" ~/.local/share/telltales/bin/telltales
ln -s ~/.local/share/telltales/bin/telltales ~/.local/bin/tell
```

`"$T" inventory --json` consulta el app-server local de Codex. Para ver las
skills, los servidores MCP y los subagentes en todos los proyectos de
confianza, ejecutá `"$T" inventory --global --auto` una vez. El inventario
se actualiza cuando Codex consulta el pie y se guarda en tu perfil.

En el proveedor MCP de Rust, el modo automático empieza con
`usuario@host:ruta`, el modelo y el nivel de razonamiento, seguidos de las
barras de contexto y de cuotas. Después van el objetivo del hilo y los
agentes. Codex distribuye los bloques según el ancho disponible. Este
ejemplo parcial muestra dos agentes activos y tres que terminaron su
último turno.

```text
ctx:━━━━━╌╌╌╌╌╌╌ 42% · 112k  🎯 active 18k/100k tokens
agents: Sol×3/1.2M Luna×2/240k · ●2 ✓3
```

La cifra del objetivo indica consumo de tokens. El texto del objetivo
queda privado. Para sumar el consumo acumulado del hilo al pie, ejecutá
`"$T" enable tokens --backend codex-mcp --global`. Podés ocultar el
objetivo con `"$T" disable goal --backend codex-mcp --global`.

Desde la raíz de un proyecto, usá `"$T" inventory --no-auto` para
excluirlo o `"$T" inventory --inherit` para volver al ajuste global.
Si preferís activar solo un proyecto, usá `"$T" inventory --auto`.
Con `"$T" inventory --write` guardás una muestra de cinco minutos.
Para desactivar el ajuste global ejecutá `"$T" inventory --global --no-auto`.
Las activaciones explícitas por proyecto siguen vigentes.

En Linux, el proveedor Rust detecta el reemplazo atómico del ejecutable
en la misma ruta. La primera actualización desde un proveedor anterior
a esta función requiere que Codex vuelva a cargarlo.

Para editar el pie desde el menú ejecutá `"$T" --backend codex-mcp`.
El [estado del port](rust/README.md) detalla las verificaciones y los
límites actuales. La [guía de Codex](docs/integrations/codex-native.md#rust-provider)
explica cómo registrar el binario y elegir el proveedor.

### Pie personalizado para Codex CLI

El proveedor MCP muestra usuario, host, ruta, modelo, esfuerzo de razonamiento,
barras de contexto y cuota, el estado de HANDOFF para el hilo actual y la
edad del hilo. El preset nativo sigue disponible por separado.
La barra de 5 horas aparece cuando Codex informa esa ventana. Si solo
entrega la cuota semanal, vas a ver únicamente `7d`.

```text
dev@host:~/api | GPT high | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 40k | handoff | ⏱ 8m
```

Seguí la [configuración del proveedor](docs/integrations/codex-native.md#custom-status-line-over-mcp)
y elegí **Telltales** en `/statusline`. Podés personalizar el pie en
`~/.codex/telltales.yaml` o en `.codex/telltales.yaml` del proyecto. Por ejemplo,
para seguir el directorio actual y ocultar el reloj, usá este archivo.

```yaml
path: cwd
sections:
  duration: false
```

El reloj incluye el tiempo entre sesiones del mismo hilo. El color de
`handoff` refleja los archivos de Codex y la marca de actualización del hilo.
Para comprobar si Codex permite ejecutar los hooks, revisá `/hooks`.
En Python, `enable`, `disable` y `set` editan la configuración de Claude.
El binario Rust también admite `--backend codex-mcp` en esos comandos.

### O bien: el archivo suelto

`telltales.py` se basta solo. Importa `rich` y nada más nuestro — el CLI de
gestión nunca se carga en el camino de render.

```bash
pip install rich
```

Poné el archivo donde quieras y apuntá Claude Code al script en
`~/.claude/settings.json`:

```json
{
  "statusLine": {
    "type": "command",
    "command": "python3 /ruta/a/telltales.py"
  }
}
```

En este carril `pyyaml` es opcional: sin él se omite toda capa de configuración
y se renderizan todas las secciones. El wheel, en cambio, lo trae como
dependencia dura — una statusline que no puede importar `yaml` ignora tu
configuración por completo.

La configuración se lee en capas, de menor a mayor prioridad. Cada capa pisa
solo las claves que declara, así un proyecto que apaga una sección conserva tus
preferencias globales para las demás:

1. `telltales.yaml` al lado del script
2. `~/.claude/telltales.yaml` — tus preferencias globales
3. `<proyecto>/.claude/telltales.yaml` — solo este proyecto
4. `$TELLTALES_CONFIG` — override explícito, por encima de todo

La capa de proyecto se ancla en `project_dir`, como toda sección con alcance de
proyecto: bajar a un subdirectorio no cambia qué archivo aplica. Una capa
ausente, malformada o de más de 64 KB se omite en lugar de ser fatal.

## Secciones

| Sección | Muestra |
|---|---|
| `user@host:ruta` | Estilo PS1, `$HOME` abreviado a `~`. La raíz del proyecto por defecto |
| `Opus 5` | Modelo activo, sin el prefijo `Claude` |
| `ctx:━━╌ N% · Nk` | Contexto usado. El `· Nk` solo si el payload trae `current_usage` |
| `5h:━━╌ N% 7d:━━╌ N%` | Rate limits — solo en suscripciones Pro/Max |
| `codex` | Plugin de delegación: si está habilitado acá, y su último job — todo por color |
| `kimi` | Ídem |
| `kilo` | Ídem |
| `api` | Ídem |
| `cline` | Ídem |
| `lumo` | Ídem |
| `pi` | Ídem |
| `agy` | Ídem |
| `jev` | Plugin de juicio: si está habilitado acá, si se lo puede consultar y si su última decisión quedó cerrada — por color |
| `handoff` | Estado del kit de persistencia de contexto en este proyecto, por color |
| `skills:G0 L2 +6` | Contador de skills: **G**lobales, **L**ocales, **+**Plugins |
| `⏱ 8m` | Duración de la sesión, desde el primer timestamp del transcript |

Una sección desactivada, o que no tenga nada que decir, no deja separadores
sobrantes.

`codex` lee el plugin público [codex-plugin-cc](https://github.com/openai/codex-plugin-cc).
Los demás plugins de delegación, `jev` y el kit HANDOFF que está detrás de
`handoff` no están disponibles públicamente. Un plugin que no está habilitado
queda oculto. `handoff` aparece en gris si falta el kit; se apaga con
`tell disable handoff`.

Los colores están documentados completos en **[docs/colors.md](docs/colors.md)**
— ese archivo es el contrato, y es contra lo que asertan los tests.

## Configuración

```yaml
sections:
  prompt: true
  model: true
  context: true
  rate_limits: true
  codex: true
  kimi: true
  kilo: true
  api: true
  cline: true
  lumo: true
  pi: true
  agy: true
  jev: true
  handoff: true
  skills: true
  duration: true

layout: auto
disabled: hide
path: project
```

Solo se leen `sections:` y las opciones que la acompañan; cualquier otra se
ignora. Las secciones de andamiaje filtran siempre por el proyecto actual
— no hay modo global.

Las opciones se editan desde el CLI: `tell set layout single`,
`tell set path cwd`, `tell set disabled grey`. Las secciones conservan sus propios verbos, `enable` y `disable`.

### Distribución

Las secciones se agrupan en bloques:

| Bloque | Secciones |
|---|---|
| identidad | `prompt`, `model` |
| sesión | `context`, `rate_limits` |
| andamiaje | `codex`, `kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`, `agy`, `jev`, `handoff`, `skills` |
| duración | `duration` |

El reloj es un bloque aparte porque es la única sección que una fila puede
soltar. El bloque de andamiaje no dibuja barras, así que cuando desborda no
hay nada que comprimir; solo, `duration` viaja con el andamiaje siempre que
entre y baja a su propia fila cuando no.

`layout: auto`, el default, le da a la línea tantas filas como necesite la
terminal, y corta solo entre bloques:

```
# 220 columnas
dev@laptop:~/work/api | Opus 5 | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1% | codex | kimi | handoff | skills:G0 L0 +40

# 120 — el andamiaje baja a su propia fila
dev@laptop:~/work/api | Opus 5 | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1%
codex | kimi | handoff | skills:G0 L0 +40

# 90 — un bloque por fila
dev@laptop:~/work/api | Opus 5
ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1%
codex | kimi | handoff | skills:G0 L0 +40
```

El acomodado es greedy: cada fila se lleva todos los bloques que todavía
entren. Un bloque nunca se parte, así que uno más ancho que la terminal se
queda con su fila y la envuelve — cortar por el medio de los tell-tales
del andamiaje cuesta más que la fila que ahorraría. Con `layout: single` todo
vuelve a una sola fila, sea cual sea el ancho.

Si después de eso un bloque sigue sin entrar, la diferencia la ponen las
barras. `ctx:`, `5h:` y `7d:` dibujan 12 celdas a tamaño completo y se achican
hasta 4 — todas en la misma medida, porque se leen unas contra otras, y nunca
más de lo que el desborde necesita:

```
# 100 columnas — tamaño completo
ctx:━╌╌╌╌╌╌╌╌╌╌╌ 12% · 119k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 14% 7d:━━━━━╌╌╌╌╌╌╌ 45%

# 60
ctx:━╌╌╌╌╌╌╌ 12% · 119k | 5h:━╌╌╌╌╌╌╌ 14% 7d:━━━━╌╌╌╌ 45%

# 53
ctx:━╌╌╌╌╌ 12% · 119k | 5h:━╌╌╌╌╌ 14% 7d:━━━╌╌╌ 45%
```

Nada más se achica: cada otro carácter de la línea es un valor o una etiqueta.
Un bloque que no tiene barras para ceder — identidad, andamiaje — desborda y
deja que la terminal lo envuelva.

El ancho sale de `$COLUMNS`, que Claude Code exporta antes de ejecutar el
comando. Nada dentro del script puede medir la terminal por su cuenta: su
stdout es un pipe, no la terminal, así que `tput cols` y todos sus equivalentes
a nivel lenguaje quedan ciegos. Sin `$COLUMNS`, la línea vuelve a una sola fila.

### Ruta

`path: project`, el default, dibuja la raíz de la sesión — el mismo ancla que
usan las secciones de andamiaje. No se mueve cuando el cwd baja a un
subdirectorio ni cuando sale del árbol:

```
# path: project (default)
cd examples/payloads  →  dev@laptop:/work/api

# path: cwd
cd examples/payloads  →  dev@laptop:/work/api/examples/payloads
```

El cwd se mueve por razones que no tienen que ver con dónde estás trabajando —
un comando corrido contra otro árbol, una herramienta que te deja en otro lado
— y cada movimiento reescribe el bloque más ancho de la línea, que se lleva
consigo el corte de filas y el tamaño de las barras. Con `path: cwd` vuelve el
comportamiento de 0.2.x, para quien quiera que la línea siga al directorio
actual.

## El comando `tell`

Instalar el paquete te da un CLI de gestión, `tell`. El nombre completo,
`telltales`, ejecuta el mismo comando. Es un módulo aparte: la statusline
nunca lo importa, así que el camino de render sigue igual de barato.

```bash
pip install -e .        # trae typer, prompt_toolkit y ruamel.yaml
tell                    # sin subcomando: el menú interactivo
```

El menú muestra una vista previa de la línea, con datos de ejemplo, mientras
la editás. Marcá todas las secciones que quieras y guardalas juntas, en el
proyecto o en tu archivo global. También instala y desinstala, después de
mostrar qué va a cambiar, y nunca reemplaza una línea de otra herramienta.

Habla inglés y español. Apretá `L` en el menú o ejecutá `tell language es`.
`TELLTALES_LANG=es` lo cambia por una sola vez. Lo que imprimen los
subcomandos queda en inglés.


| Comando | Hace |
|---|---|
| `tell status` | Cada sección, su estado, y **qué capa lo decidió** |
| `tell status --backend codex-native` | Inspecciona el preset nativo de Codex |
| `tell enable <sección>` | Enciende una sección — capa de proyecto, o `--global` |
| `tell disable <sección>` | Lo mismo, apagando |
| `tell set <opción> <valor>` | Fija `layout`, `path` o `disabled` — capa de proyecto, o `--global` |
| `tell config path` | Las cuatro capas por prioridad, y cuáles existen |
| `tell config show` | La configuración efectiva, ya mergeada |
| `tell install` | Registra la statusline de Claude en `settings.json` |
| `tell install --backend codex-native` | Registra el preset nativo de Codex |
| `tell language [en\|es]` | Muestra o cambia el idioma del menú |
| `tell uninstall [--backend ...]` | Quita el registro de ese backend, si es nuestro |

`status` responde lo que la línea no puede: una sección puede estar apagada por
un archivo de proyecto que olvidaste, y nada en la salida lo dice. Además
reporta por código de salida — `0` registrada, `3` sin registrar, `4` sin
pyyaml — para que un script pueda ramificar sin parsear nada.

Apagar una sección que una capa superior pisa te lo avisa, en vez de no hacer
nada en silencio:

```
$ tell disable codex
✓ codex → off  (project: /work/api/.claude/telltales.yaml)
! but codex still renders on: the $TELLTALES_CONFIG layer overrides this one.
```

Las escrituras son conservadoras por diseño:

- **Los comentarios sobreviven.** La config se edita con ruamel.yaml en modo
  round-trip; un ciclo `safe_load`/`dump` de PyYAML borraría todos los
  comentarios inline con los que el archivo explica sus propias secciones.
- **`install` y `uninstall` son simulaciones** hasta que pasás `--write`, en
  ambos backends.
- **Un `statusLine` ajeno no se toca nunca.** `install` se niega y muestra lo que
  ya hay; `--force` es la única salida. `uninstall` deja en paz una entrada ajena.
- **`settings.json` se escribe de forma atómica** — archivo temporal, `fsync`,
  `os.replace` — y solo cambia la clave `statusLine`. Todo lo demás del
  documento se preserva, junto con los permisos del archivo.
- **El backend de Codex sigue la misma regla de propiedad.** Conserva los
  comentarios y el formato TOML, toca solamente `tui.status_line` y quita solo
  el preset exacto de Telltales. Una lista ajena requiere `--force` para ser
  reemplazada y nunca se elimina.

`--plain` quita el color y cambia el menú de pantalla completa por uno
numerado, para agentes y para terminales que rompen alguno de los dos.
`NO_COLOR` solo quita el color. `status` y `config show` aceptan `--json`.


## Compromisos de diseño

Son los invariantes que la suite de tests existe para proteger:

1. **Nunca tirar traceback.** Stdin mal formado, un `state.json` corrupto, un
   `$HOME` ausente — la línea se renderiza o queda vacía. Jamás vuelca un stack
   trace en la terminal.
2. **El proyecto es `project_dir`, no el cwd.** Bajar a un subdirectorio no
   puede hacer que las skills, los plugins o el handoff parezcan desaparecer.
3. **La barra es legible sin color.** Lleno y vacío usan glifos distintos, así
   que `NO_COLOR`, los temas de alto contraste y el copiar/pegar sobreviven.
4. **Lo declarado le gana a lo inferido.** La antigüedad del handoff sale de la
   marca escrita en el cuerpo, nunca del mtime — un `touch` no puede volver
   fresco a un handoff viejo.
5. **Lo desconocido se ve.** Un estado de job que esta versión no reconoce tiene
   su propio color en vez de degradarse en silencio a idle.

## Desarrollo

```bash
pip install -e ".[dev]"
pytest
ruff check .
```

Renderizar un fixture sin sesión viva:

```bash
python3 examples/render.py examples/payloads/full.json
```

## Límite conocido

Los plugins de delegación resuelven su raíz de estado desde `CODEX_PLUGIN_DATA` /
`KIMI_PLUGIN_DATA`, que exportan sus hooks `SessionStart`. Un job que corre sin
esas variables cae en un fallback de directorio temporal que `telltales` no ve:
la sección queda en idle aunque el job haya terminado bien. Ver
[docs/integrations/delegation-plugins.md](docs/integrations/delegation-plugins.md).

## Licencia

MIT © Alejandro Meza
