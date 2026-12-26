# ASCII logo

Generated with [logolith](https://github.com/alejandro-meza/logolith). This directory contains:

- `logo.txt`: the versioned ASCII art.
- `__init__.py`: reads the art and colors it with the selected style.

## Integration

Import the function from your CLI entry point and call it once:

```python
from telltales_cli.logo import render_logo

render_logo()
```

The module embeds a fallback copy of the art for partial installations, but
`logo.txt` must ship as package data in your distribution.
