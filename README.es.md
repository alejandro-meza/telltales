<div align="center">

# telltales

**Una statusline para Claude Code y Codex CLI.**

Contexto, cuotas y skills de un vistazo, y si las herramientas de este proyecto están bien configuradas y funcionando.

[![CI](https://github.com/alejandro-meza/telltales/actions/workflows/ci.yml/badge.svg)](https://github.com/alejandro-meza/telltales/actions/workflows/ci.yml)
[![Python 3.10+](https://img.shields.io/badge/python-3.10%2B-blue)](https://www.python.org/)
[![Rust 1.97+](https://img.shields.io/badge/Rust-1.97%2B-orange)](rust/README.md)
[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-green)](LICENSE)

[English](README.md) · [Instalación](#instalación) · [Configuración](docs/configuration.md) · [Codex CLI](docs/integrations/codex-native.md) · [Colores](docs/colors.md)

Las guías enlazadas están en inglés.

</div>

---

<p align="center">
  <img src="docs/img/menu.png" width="800" alt="El menú de tell: una vista previa a color de la línea y, debajo, las opciones para instalarla, personalizarla y configurarla">
</p>

`tell` abre este menú, con una vista previa de la línea. La imagen tiene todas
las herramientas instaladas; en el tuyo aparecen solo las que tengas. En Claude
Code la línea se ve así:

```
dev@laptop:~/work/api | Opus 5 | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1% | codex | skills:G0 L2 +6 | ⏱ 8m
```

## Por qué otra más

La mayoría de las statuslines te dicen cómo va la sesión. `telltales` también, y
suma una segunda pregunta: **¿está bien configurado este proyecto?**

- ¿Tu plugin de delegación está habilitado *acá*, y cómo terminó su último job?
- ¿Cuántas skills hay disponibles acá, sin contar plugins deshabilitados ni
  versiones viejas del cache de plugins?
- ¿El contexto guardado de esta sesión sigue al día o está por quedar viejo?

Nada de eso viene en los datos que Claude Code le pasa a una statusline.
`telltales` lo deduce de tu configuración, los datos de los plugins y el árbol
del proyecto.

**Lo que le sirve a cualquiera:** la ruta, el modelo, el contexto, las cuotas,
las skills, el reloj de la sesión, el menú y `codex`, que lee el plugin público
[codex-plugin-cc](https://github.com/openai/codex-plugin-cc). Las demás
herramientas que conoce (`kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`, `agy`,
`jev` y el kit que está detrás de `handoff`) no están disponibles públicamente.
Una herramienta que no está instalada no aparece nunca, ni en la línea ni en el
menú.

## Instalación

Necesitás Python 3.10 o posterior y [uv](https://docs.astral.sh/uv/). El paquete
todavía no está en PyPI, así que esto lo instala desde GitHub:

```bash
uv tool install git+https://github.com/alejandro-meza/telltales
tell install            # muestra qué cambiaría
tell install --write    # registra la línea en ~/.claude/settings.json
```

Nunca reemplaza la statusline de otra herramienta, salvo que pases `--force`.
Agregá `--project-path <dir>` para registrarla en un solo proyecto.

Para quitarla:

```bash
tell uninstall --write
uv tool uninstall telltales
```

Desde una copia local, usá `uv tool install .` o `pipx install .`.

Los tests pasan en Linux, macOS y Windows. En el día a día solo se usó en Linux,
así que sirve saber cómo anda en los otros dos.

### Python o Rust

Hay dos implementaciones con el mismo comando `tell` y el mismo menú:

| | Python | Rust |
|---|---|---|
| Instalación | Un comando, el de arriba | [Se compila](rust/README.md) con Rust 1.97 o posterior |
| Statusline de Claude Code | Sí | Sí |
| Pie incorporado de Codex | Sí | Sí |
| Pie propio en Codex, con barras | Sí, [se registra a mano](docs/integrations/codex-native.md#python-provider) | Sí |
| Objetivos, agentes, skills y servidores MCP de Codex | No | Sí |

Empezá con Python. Elegí Rust si querés el pie completo de Codex.

### Codex CLI

La opción más rápida elige ítems del pie que ya trae Codex: host, directorio,
modelo, contexto y cuotas.

```bash
tell install --backend codex-native --write
```

El pie propio dibuja las mismas barras que la línea de Claude Code. La versión
en Rust también muestra el objetivo y los agentes que están trabajando:

```text
ctx:━━━━━╌╌╌╌╌╌╌ 42% · 112k  🎯 active 18k/100k tokens
agents: Sol×3/1.2M Luna×2/240k · ●2 ✓3
```

La [guía de Codex](docs/integrations/codex-native.md) explica los dos.

## Cómo leer la línea

| Sección | Muestra |
|---|---|
| `user@host:ruta` | La raíz del proyecto, con `$HOME` abreviado a `~` |
| `Opus 5` | Modelo activo |
| `ctx:━━╌ N% · Nk` | Contexto usado, con la cantidad de tokens si Claude Code la informa |
| `5h:━━╌ N% 7d:━━╌ N%` | Cuotas consumidas, en suscripciones Pro y Max |
| `codex` y los demás plugins | Si está habilitado acá y cómo terminó su último job |
| `handoff` | Si el contexto guardado de esta sesión está al día |
| `skills:G0 L2 +6` | Skills disponibles: **G**lobales, **L**ocales y de **+**plugins |
| `⏱ 8m` | Duración de la sesión |

Una sección apagada, o que no tiene nada que decir, no deja huecos.

### Qué significan los colores

Un *tell-tale* es un testigo del tablero de un auto. Los nombres de las
herramientas funcionan igual: solo se imprime el nombre, y su color es el estado.

| Color | Un plugin, como `codex` | `handoff` |
|---|---|---|
| Gris | Instalado, pero no habilitado acá (oculto por defecto) | — |
| Blanco | Habilitado, sin jobs todavía | Instalado, pero sin sus hooks registrados |
| Cian | El último job terminó bien | Al día |
| **Ámbar** | Hay un job en cola o corriendo | Está quedando viejo: conviene actualizarlo |
| **Rojo** | El último job falló | Falta o no se puede leer |
| Magenta | El último job se canceló; en negrita, un estado que esta versión no conoce | — |

Las barras son verdes por debajo del 40 %, amarillas desde el 40 % y rojas desde
el 60 %. Las celdas llenas y vacías usan caracteres distintos, así que se leen
bien sin color.

`jev` tiene sus propios estados. [docs/colors.md](docs/colors.md) define todos
los colores, y los tests comprueban contra ese archivo.

## Configuración

Ejecutá `tell` y usá el menú: muestra una vista previa mientras prendés y apagás
secciones, y guarda en este proyecto o en tu archivo global. Habla inglés y
español; se cambia con `L`.

Lo mismo desde la línea de comandos:

| Comando | Hace |
|---|---|
| `tell status` | Cada sección, su estado y qué archivo lo decidió |
| `tell enable <sección>` / `tell disable <sección>` | Prende o apaga una sección |
| `tell set layout auto\|single` | Reparte la línea en filas según la terminal, o deja una sola |
| `tell set path project\|cwd` | Muestra la raíz del proyecto o el directorio actual |
| `tell set disabled hide\|grey` | Oculta los plugins instalados que no están habilitados acá, o los muestra en gris |
| `tell config path` / `tell config show` | Los archivos que aplican, y el resultado de combinarlos |
| `tell language [en\|es]` | Muestra o cambia el idioma del menú |

`enable`, `disable` y `set` escriben en el proyecto actual. Agregá `--global`
para tus valores generales. `--plain` da un menú numerado y sin color. Lo que
imprimen los subcomandos está en inglés.

La configuración vive en `~/.claude/telltales.yaml` y
`<proyecto>/.claude/telltales.yaml`, y solo hace falta escribir lo que querés
cambiar:

```yaml
sections:
  duration: false
layout: single
```

[docs/configuration.md](docs/configuration.md) tiene todas las opciones, cómo se
adaptan las filas y las barras al ancho, y cómo usar `telltales.py` como archivo
suelto.

## Con qué podés contar

- **Nunca imprime un traceback** en tu terminal, ni con datos corruptos.
- **Moverte a un subdirectorio no cambia el proyecto**: siempre es la raíz de la
  sesión.
- **Los estados desconocidos se ven**: tienen su propio color en vez de pasar
  por inactivos.
- **Tus archivos están a salvo**: `install` y `uninstall` muestran el cambio
  antes de escribirlo, los comentarios en YAML y TOML sobreviven, y la statusline
  de otra herramienta no se toca.

Los motivos están en las [notas de diseño](docs/design.md).

## Límite conocido

Un job de un plugin que corre sin el entorno que exporta su hook `SessionStart`
(`CODEX_PLUGIN_DATA`, por ejemplo) guarda su estado donde `telltales` no lo ve,
y la sección parece inactiva. Ver
[las notas de los plugins](docs/integrations/delegation-plugins.md).

## Desarrollo

```bash
pip install -e ".[dev]"
pytest
ruff check .
python3 examples/render.py examples/payloads/full.json   # renderiza sin una sesión
```

Leé [CONTRIBUTING.md](CONTRIBUTING.md) antes de mandar un cambio.

## Licencia

MIT © Alejandro Meza
