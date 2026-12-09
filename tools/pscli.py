"""PowerShell-style command-line parsing helpers for converted tooling.

The scripts in this repository historically accepted case-insensitive
`-Name value`, `-Name:value`, `-Name=value` and switch arguments.  This
small stdlib-only parser keeps that command-line surface for the Python
entry points.
"""
from __future__ import annotations

import sys


def parse_ps_args(argv, spec, mandatory=(), usage=None):
    """Parse argv against spec={lower-case-name: default}.

    Defaults select conversion: bool means switch, int means integer, list
    values accumulate repeated arguments, everything else stays a string.
    Raises ValueError for unknown or malformed arguments. `-h`, `-?` and
    `--help` raise SystemExit(0) after printing usage when supplied.
    """
    values = {key: (list(value) if isinstance(value, list) else value) for key, value in spec.items()}
    canonical = {key.lower(): key for key in spec}
    i = 0
    while i < len(argv):
        arg = argv[i]
        low = arg.lower()
        if low in ("-h", "-?", "--help"):
            if usage:
                print(usage)
            raise SystemExit(0)
        if not low.startswith("-") or low == "-":
            raise ValueError(f"Unknown argument: {arg}")
        stripped = low.lstrip("-")
        if "=" in stripped:
            name, inline = stripped.split("=", 1)
        elif ":" in stripped:
            name, inline = stripped.split(":", 1)
        else:
            name, inline = stripped, None
        if name not in canonical:
            raise ValueError(f"Unknown argument: {arg}")
        key = canonical[name]
        default = spec[key]
        if isinstance(default, bool):
            if inline is None:
                values[key] = True
            else:
                if inline.lower() in ("true", "1", "$true"):
                    values[key] = True
                elif inline.lower() in ("false", "0", "$false"):
                    values[key] = False
                else:
                    raise ValueError(f"Invalid boolean value for -{key}: {inline}")
        else:
            if inline is None:
                i += 1
                if i >= len(argv):
                    raise ValueError(f"Missing value for {arg}")
                inline = argv[i]
            if isinstance(default, int) and not isinstance(default, bool):
                try:
                    converted = int(inline)
                except ValueError:
                    raise ValueError(f"-{key} must be an integer") from None
            elif isinstance(default, list):
                converted = inline
            else:
                converted = inline
            if isinstance(default, list):
                if default and isinstance(default[0], int):
                    try:
                        converted = int(converted)
                    except ValueError:
                        raise ValueError(f"-{key} entries must be integers") from None
                values[key].append(converted)
            else:
                values[key] = converted
        i += 1
    for key in mandatory:
        if values.get(key) in (None, ""):
            raise ValueError(f"Missing mandatory argument: -{key}")
    return values


def exit_with_error(exc):
    print(str(exc), file=sys.stderr)
    return 1
