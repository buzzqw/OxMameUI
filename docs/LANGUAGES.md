# Languages

OxMameUI keeps every text of its interface and messages in a YAML file, one
per language. English is the template: the keys are the English sentences and
the values are the translation.

Built-in languages:

| Code | Language   |
| ---- | ---------- |
| `en` | English    |
| `de` | Deutsch    |
| `es` | Español    |
| `it` | Italiano   |
| `zh` | 中文       |

## Choosing a language

Open **Settings → Appearance → Language** and choose one of the available
languages. The choice is saved in `preferences.language` and is applied at the
next start, as well as immediately.

## Adding or improving a language

1. Copy `assets/locales/en.yaml` to a new file named with the language code,
   for example `fr.yaml`.
2. Change the two lines at the top:

   ```yaml
   language: fr
   name: Français
   ```

3. Translate the values in the `strings:` section. Leave the keys exactly as
   they are and keep every `{}` placeholder in the same number and order.
4. Start OxMameUI. The new language appears in **Settings → Appearance →
   Language** without any code change or rebuild.

Where the YAML files are read from, from lowest to highest priority:

- The built-in files embedded in the program.
- `assets/locales` and `locales` in the current working directory.
- A `locales` folder beside the OxMameUI executable.
- `<data directory>/oxmameui/locales` (on Linux, usually
  `~/.local/share/oxmameui/locales`).
- `<config directory>/oxmameui/locales` (on Linux, usually
  `~/.config/oxmameui/locales`).
- `$OXMAMEUI_LOCALE_DIR` (if set).

A file found in those folders overrides the built-in file with the same
language code, so a translation can be tested or fixed without rebuilding.
Files ending in `.yaml` or `.yml` are read in alphabetical order.

### YAML format

Only a small, line-based YAML subset is needed:

```yaml
language: fr
name: Français
strings:
  "Home": "Accueil"
  "Settings": "Paramètres"
  "Playing {}": "Lecture de {}"
```

Keys and values may be double-quoted (with `\"`, `\\`, `\n`, `\t`, `\uXXXX`
escapes) or plain. Lines whose first non-space character is `#` are comments;
a `#` inside a quoted value is kept as text. Every entry must stay on one
line.

The English file is the reference list: a missing translation simply shows the
English text, so a partial translation is always usable. If a translation has
a different number of `{}` placeholders than the English sentence, OxMameUI
shows the English sentence with the values filled in instead of dropping
information.

## Chinese text and fonts

Aileron and the fonts bundled with egui have no Chinese characters. OxMameUI
looks for a CJK font on the system (Noto Sans CJK, WenQuanYi, PingFang, YaHei,
SimHei and others) and uses it as a fallback. If no such font is installed, or
to choose a specific one, set `OXMAMEUI_CJK_FONT` to the path of a `.ttf`,
`.otf` or `.ttc` font file.
