---
title: Use with AI (MCP)
description: Let an AI such as Claude review your destinations and key assignments
---

Lumiwake supports the [Model Context Protocol (MCP)](https://modelcontextprotocol.io/). AI apps such as Claude Desktop and Claude Code can read and change Lumiwake's settings, so you can ask an AI to register and reorder destinations, or to give your most-used destinations the easiest keys.

## What the AI can and cannot do

It can:

- Read the current settings (destinations with their order, keys, names and folders; action keys)
- Read **how many images you sorted** into each destination (for a period you choose)
- Add destinations, remove them from the settings, reorder them, change their keys and names, and change action keys

It cannot:

- Move or delete image files, or load a source folder (the AI never handles images)
- Change general settings (delete folder, behaviour on exit, etc.)

## Connecting

Register "`<Lumiwake executable> --mcp`" once in your AI app. The AI app then starts it whenever it needs it. Lumiwake itself does not have to be running.

### Where the executable is

- **Windows**: right-click Lumiwake in the Start menu → "Open file location" → right-click the shortcut → "Properties" → "Target". By default it is inside `C:\Program Files\Lumiwake\`
- **Linux (.deb)**: run `dpkg -L lumiwake | grep /bin/`
- **Linux (AppImage)**: the AppImage file itself (e.g. `/home/me/Apps/Lumiwake_x.y.z_amd64.AppImage`)

### Claude Code

```sh
claude mcp add lumiwake -- "<path to the executable>" --mcp
```

### Claude Desktop

Add it to `mcpServers` in `claude_desktop_config.json` (open it from Claude Desktop's Settings → Developer → Edit Config), then restart Claude Desktop.

```json
{
  "mcpServers": {
    "lumiwake": {
      "command": "C:\\Program Files\\Lumiwake\\Lumiwake.exe",
      "args": ["--mcp"]
    }
  }
}
```

Replace `command` with the actual path (on Windows, write each `\` in the path as `\\`).

## Example requests

- "List my Lumiwake destinations"
- "Reassign keys so that the folders I used most in the last 30 days get the easiest keys (1, 2, 3, …)"
- "Add `D:\Pictures\Sorted\Travel` as a destination with key 6"
- "Reorder the destinations by how often I use them"

## Safety

- A change is written only if it passes the same checks as saving from the settings screen (duplicate keys, etc.). Otherwise nothing is written and the reason is returned to the AI
- Before writing, the previous settings are kept as `config.toml.bak` in the same folder. To go back, close Lumiwake and copy `config.toml.bak` over `config.toml` (the settings screen's "Settings file" section shows where it is)
- If Lumiwake is running, it reloads the change within a few seconds. If you are editing in the settings screen, it tells you instead; use "Reload from file" (saving would overwrite the AI's change, so it is refused)

## Sorting counts

To help with key assignments, Lumiwake records how many images you sorted into each destination per day.

- Images moved with a sorting key (or a click) are counted, including "Overwrite" and "Keep both" in the same-name dialog. Deletes and skips are not counted. Undo takes the count back
- Destinations are told apart by the folder path written in the settings, so changing a key or name keeps the history
- The record is stored in `~/.local/share/io.github.laplusdestiny.lumiwake/usage.json` on Linux and `%APPDATA%\io.github.laplusdestiny.lumiwake\usage.json` on Windows. It never leaves your PC. It is safe to delete (counting just starts over). Records older than two years are removed automatically
