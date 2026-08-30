"""Logo ASCII de arranque del CLI.

El arte se genera con una herramienta y se versiona en
``telltales_cli/resources/telltales-logo.txt``. Acá solo se lee y se colorea con un gradiente multicolor por
posición de carácter (izquierda -> centro -> derecha) usando Rich.
"""

from __future__ import annotations

from importlib.resources import files

# Paleta del proyecto (derivada de su identidad; NO la de la skill).
PRIMARY = "bold #3cff3c"  # izquierda
SEPARATOR = "bold #008000"  # centro
ACCENT = "bold #004d00"  # derecha

# Fallback inline: salida EXACTA de la herramienta, pegada una vez (Principio 1).
# Se usa solo si falta el recurso versionado. Raw string: el arte lleva barras
# invertidas, y una al final de linea seria una continuacion que fusiona filas.
_FALLBACK = r"""
 _       _ _ _        _           
| |_ ___| | | |_ __ _| | ___  ___ 
| __/ _ \ | | __/ _` | |/ _ \/ __|
| ||  __/ | | || (_| | |  __/\__ \
 \__\___|_|_|\__\__,_|_|\___||___/
                                  
""".lstrip("\n")


def display_logo() -> str:
    try:
        return (files("telltales_cli") / "resources/telltales-logo.txt").read_text(encoding="utf-8")
    except Exception:
        return _FALLBACK


def build_logo_text(logo: str):
    """Colorea segmento a segmento (nunca el bloque entero) para multicolor estable."""
    from rich.text import Text

    text = Text(no_wrap=True, overflow="ignore")
    lines = logo.splitlines()
    for i, line in enumerate(lines):
        center = len(line) // 2
        half = 4
        left_end = max(0, center - half)
        right_start = min(len(line), center + half)
        for pos, char in enumerate(line):
            if left_end <= pos < right_start:
                style = SEPARATOR
            elif pos < left_end:
                style = PRIMARY
            else:
                style = ACCENT
            text.append(char, style=style)
        if i < len(lines) - 1:
            text.append("\n")
    return text


def render_logo() -> None:
    """Imprime el logo coloreado (llamar UNA sola vez, al arrancar)."""
    from rich.console import Console

    Console().print(build_logo_text(display_logo()), highlight=False, soft_wrap=False)
